//! NSH installs the process JavaVM and application Context before mounting the app.
use super::StoragePermissionStatus::{self, *};
use jni::{
    JNIEnv, JavaVM,
    errors::Result,
    objects::{JObject, JString, JValue},
};
use nsh::permissions::{self, Permission};
use std::{mem::ManuallyDrop, path::PathBuf};

const LEGACY: [&str; 2] = [
    "android.permission.READ_EXTERNAL_STORAGE",
    "android.permission.WRITE_EXTERNAL_STORAGE",
];
const ENVIRONMENT: &str = "android/os/Environment";

fn with_env<T>(call: impl FnOnce(&mut JNIEnv<'_>) -> Result<T>) -> Result<T> {
    let ctx = ndk_context::android_context();
    // SAFETY: 使用原因：ndk-context 只提供原始 VM 指针，安全 API 无法从它附加线程。
    // 原因参照（如有）：nsh-platform-android/src/context.rs 的 init 和 jni 0.21 的 JavaVM::from_raw。
    // 约束与契约：NSH 在应用启动前注册当前进程唯一的有效 JavaVM，指针在进程内始终有效。
    // 此处只借用 VM，不销毁它，所有 JNI 操作都在当前线程的附加守卫内完成。
    let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }?;
    let mut env = vm.attach_current_thread()?;
    let result = env.with_local_frame(24, call);
    if result.is_err() {
        // An unresolved Settings activity must not poison the next JNI call.
        env.exception_clear()?;
    }
    result
}

fn sdk(env: &mut JNIEnv<'_>) -> Result<i32> {
    env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
        .i()
}

pub fn storage_permission_status() -> StoragePermissionStatus {
    with_env(|env| {
        if sdk(env)? < 30 {
            return Ok(
                if permissions::states(&LEGACY)
                    .is_ok_and(|states| states == [Permission::Granted, Permission::Granted])
                {
                    Granted
                } else {
                    NeedsLegacyStorage
                },
            );
        }
        let granted = env
            .call_static_method(ENVIRONMENT, "isExternalStorageManager", "()Z", &[])?
            .z()?;
        Ok(if granted {
            Granted
        } else {
            NeedsAllFilesAccess
        })
    })
    .unwrap_or_else(|err| {
        log::warn!("Cannot check shared storage access: {err}");
        NeedsAllFilesAccess
    })
}

pub(super) fn shared_storage_root() -> Option<PathBuf> {
    with_env(|env| {
        let dir = env
            .call_static_method(
                ENVIRONMENT,
                "getExternalStorageDirectory",
                "()Ljava/io/File;",
                &[],
            )?
            .l()?;
        let path = JString::from(
            env.call_method(dir, "getAbsolutePath", "()Ljava/lang/String;", &[])?
                .l()?,
        );
        Ok(PathBuf::from(String::from(env.get_string(&path)?)))
    })
    .ok()
}

fn launch_settings(env: &mut JNIEnv<'_>, app_only: bool) -> Result<()> {
    let ctx = ndk_context::android_context();
    // SAFETY: 使用原因：ndk-context 的原始 Context 引用必须先包装才能调用安全的 JNI 方法。
    // 原因参照（如有）：nsh-platform-android/src/context.rs 的 init 和 jni 0.21 objects/global_ref.rs。
    // 约束与契约：NSH 保留了应用 Context 的有效全局引用，覆盖当前线程的整个局部帧。
    // 在引擎线程串行调用，仅构造一个临时只读包装，不让引用逃逸，不接管或释放全局引用。
    let context = ManuallyDrop::new(unsafe { JObject::from_raw(ctx.context().cast()) });
    let action = env.new_string(if app_only {
        "android.settings.MANAGE_APP_ALL_FILES_ACCESS_PERMISSION"
    } else {
        "android.settings.MANAGE_ALL_FILES_ACCESS_PERMISSION"
    })?;
    let intent = env.new_object(
        "android/content/Intent",
        "(Ljava/lang/String;)V",
        &[JValue::Object(&action)],
    )?;
    if app_only {
        let name = JString::from(
            env.call_method(&*context, "getPackageName", "()Ljava/lang/String;", &[])?
                .l()?,
        );
        let package = String::from(env.get_string(&name)?);
        let uri = env.new_string(format!("package:{package}"))?;
        let parsed = env
            .call_static_method(
                "android/net/Uri",
                "parse",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&uri)],
            )?
            .l()?;
        env.call_method(
            &intent,
            "setData",
            "(Landroid/net/Uri;)Landroid/content/Intent;",
            &[JValue::Object(&parsed)],
        )?;
    }
    let flag = env
        .get_static_field("android/content/Intent", "FLAG_ACTIVITY_NEW_TASK", "I")?
        .i()?;
    env.call_method(
        &intent,
        "addFlags",
        "(I)Landroid/content/Intent;",
        &[JValue::Int(flag)],
    )?;
    env.call_method(
        &*context,
        "startActivity",
        "(Landroid/content/Intent;)V",
        &[JValue::Object(&intent)],
    )?;
    Ok(())
}

pub async fn request_storage_permission() {
    match storage_permission_status() {
        Granted => return,
        NeedsLegacyStorage => {
            if permissions::request(&LEGACY).await.is_ok() {
                return;
            }
        }
        NeedsAllFilesAccess => {
            for app_only in [true, false] {
                if with_env(|env| launch_settings(env, app_only)).is_ok() {
                    return;
                }
            }
        }
    }
    let _ = nsh_core::mobile::open_app_settings().await;
}
