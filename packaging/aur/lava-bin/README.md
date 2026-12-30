# lava-bin

从 GitHub Release 下载预编译 Linux x86_64 二进制并生成 Arch Linux 包。

## 构建与安装

在此目录运行：

```sh
makepkg -si
```

需要 `base-devel`。安装后可通过应用菜单或 `lava`（以及 `.desktop` 使用的 `Lava`）命令启动。
程序本体与运行时资源安装于 `/usr/lib/io.github.ttsdzb.lava/`，并在 `/usr/bin/` 建立符号链接，桌面入口、图标、AppStream 元数据与许可证均遵循 FHS 安装至 `/usr/share/`。

## 更新版本与校验和

1. 将 `PKGBUILD` 的 `pkgver` 改为已发布版本，`pkgrel` 重置为 `1`。
2. Release 发布后，使用 `SHA256SUMS.txt` 中 `lava-v<pkgver>-linux-x86_64.tar.gz` 对应的 SHA-256 更新 `sha256sums`（也可安装 `pacman-contrib` 后执行 `updpkgsums`）。
3. 重新生成 `.SRCINFO` 并验证构建：

   ```sh
   makepkg --printsrcinfo > .SRCINFO
   makepkg --cleanbuild
   ```

打包依据：[Arch package guidelines](https://wiki.archlinux.org/title/Arch_package_guidelines)。
