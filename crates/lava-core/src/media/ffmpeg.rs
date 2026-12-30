use super::MediaError;
use crate::config::{AudioFormat, MediaConfig};
use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub fn resolve_ffmpeg_path(custom: Option<&Path>) -> Option<PathBuf> {
    custom
        .filter(|p| p.is_file())
        .map(Path::to_owned)
        .or_else(|| which::which("ffmpeg").ok())
}

fn command(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.stdin(Stdio::null());
    cmd
}

pub fn is_ffmpeg_executable(path: &Path) -> bool {
    command(path).arg("-version").output().is_ok_and(|output| {
        output.status.success() && output.stdout.starts_with(b"ffmpeg version ")
    })
}

pub fn probe_duration_secs(ffmpeg_path: &Path, input: &Path) -> Option<f64> {
    let sibling = ffmpeg_path.with_file_name(format!("ffprobe{}", std::env::consts::EXE_SUFFIX));
    let probe = if sibling.is_file() {
        sibling
    } else {
        which::which("ffprobe").ok()?
    };
    let output = command(&probe)
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            "-i",
        ])
        .arg(input)
        .output()
        .ok()?;
    let duration = std::str::from_utf8(&output.stdout)
        .ok()?
        .trim()
        .parse::<f64>()
        .ok()?;
    (output.status.success() && duration.is_finite() && duration > 0.).then_some(duration)
}

pub fn transcode_video(
    ffmpeg_path: &Path,
    input: &Path,
    _cfg: &MediaConfig,
    progress: impl FnMut(f32),
) -> Result<(Vec<u8>, &'static str), MediaError> {
    run(
        ffmpeg_path,
        input,
        "mp4",
        &[
            "-c:v",
            "libx264",
            "-preset",
            "medium",
            "-crf",
            "23",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
            "-c:a",
            "aac",
            "-b:a",
            "128k",
        ],
        progress,
    )
}
pub fn transcode_audio(
    ffmpeg_path: &Path,
    input: &Path,
    cfg: &MediaConfig,
    progress: impl FnMut(f32),
) -> Result<(Vec<u8>, &'static str), MediaError> {
    match cfg.audio_format {
        AudioFormat::M4a => run(
            ffmpeg_path,
            input,
            "m4a",
            &[
                "-vn",
                "-c:a",
                "aac",
                "-b:a",
                "128k",
                "-movflags",
                "+faststart",
            ],
            progress,
        ),
        AudioFormat::Opus => run(
            ffmpeg_path,
            input,
            "opus",
            &["-vn", "-c:a", "libopus", "-b:a", "96k"],
            progress,
        ),
    }
}

fn run(
    exe: &Path,
    input: &Path,
    ext: &'static str,
    args: &[&str],
    mut progress: impl FnMut(f32),
) -> Result<(Vec<u8>, &'static str), MediaError> {
    let duration = probe_duration_secs(exe, input);
    let tmp = tempfile::tempdir()?;
    let out = tmp.path().join(format!("out.{ext}"));
    let log = tmp.path().join("error.log");
    let mut child = command(exe)
        .args(["-v", "error", "-y", "-i"])
        .arg(input)
        .args(args)
        .args(["-progress", "pipe:1", "-nostats"])
        .arg(&out)
        .stdout(Stdio::piped())
        .stderr(fs::File::create(&log)?)
        .spawn()?;
    progress(0.);
    if let Some(pipe) = child.stdout.take() {
        for line in BufReader::new(pipe).lines().map_while(Result::ok) {
            // Both keys are in microseconds, including the legacy out_time_ms.
            if let Some(total) = duration
                && let Some(("out_time_us" | "out_time_ms", value)) = line.split_once('=')
                && let Ok(us) = value.parse::<i64>()
            {
                progress((us as f64 / 1e6 / total).clamp(0., 1.) as f32);
            }
        }
    }
    let status = child.wait()?;
    if !status.success() {
        let details = fs::read_to_string(log).unwrap_or_default();
        return Err(MediaError::codec(format!(
            "ffmpeg {status} {}",
            details.trim().chars().take(300).collect::<String>()
        )));
    }
    let bytes = fs::read(out)?;
    if bytes.is_empty() {
        return Err(MediaError::codec("ffmpeg 输出为空"));
    }
    progress(1.);
    Ok((bytes, ext))
}
