# tools

`gengxin` 是一个用于触发 OpenWrt 更新构建并展示产物的 Rust 命令行工具。

## 功能

运行 `gengxin` 时会：

1. 进入 `~/buddycompile/`
2. 执行 `git pull`
3. 执行 `sh scripts/build.sh --update ../openwrt 8`
4. 将 `git pull` 和构建脚本的 stdout/stderr 原样输出到当前终端
5. 构建成功后检查并列出 `~/openwrt/bin/targets/x86/64/` 的内容

`git pull` 或构建脚本任一步失败，程序都会立即以非零状态退出。

> 说明：子进程无法改变父 shell 的当前工作目录，因此这里不会把你当前的终端真的 `cd` 到输出目录，而是校验并展示该目录。如果你希望结束后终端停留在输出目录，可以再告诉我，我可以改成输出可 `eval` 的 shell 命令。

## Ubuntu 一键安装

推荐用户级安装（OpenWrt 构建请用普通用户执行）：

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/install.sh | sh
```

会安装到 `~/.local/bin/gengxin`。如果该目录不在 PATH，脚本会给出提示。

系统级安装（可选，安装到 `/usr/local/bin/gengxin`）：

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/install.sh | sudo sh
```

**注意**：系统级安装只是让所有用户都能找到 `gengxin`，运行时仍然继承调用者权限，不会自动变成 root。`sudo` 只在写入系统目录时需要。OpenWrt 构建请直接运行 `gengxin`，不要运行 `sudo gengxin`。

安装脚本会自动下载最新 release 的 Linux x86_64 二进制和 SHA256 校验文件，校验通过后才安装。

安装后运行：

```sh
gengxin
gengxin --version
gengxin --help
```

## 卸载 / 清理装错的版本

推荐先下载再执行，避免确认输入与脚本 stdin 冲突：

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/uninstall.sh -o /tmp/gengxin-uninstall.sh
sudo sh /tmp/gengxin-uninstall.sh
```

如果只想清理用户级安装：

```sh
sh /tmp/gengxin-uninstall.sh
```

脚本不会直接删除文件，而是把识别为 `gengxin` 的二进制移到 `~/.gengxin-uninstall-backup/<时间>/`，可随时恢复。它也会校验版本输出，避免误删其他程序；如需强制移走无法识别的文件，可加 `--force`。

免确认模式：

```sh
sudo sh /tmp/gengxin-uninstall.sh --yes
```

## Release

推送 `v*` 标签，或推送 `release/v*` 分支后，GitHub Actions 会自动构建静态链接的 `x86_64-unknown-linux-musl` 二进制，创建对应 tag 的 release，并上传：

- `gengxin-linux-x86_64`
- `gengxin-linux-x86_64.sha256`

## 本地构建

需要 Rust stable 工具链：

```sh
cargo build --release
./target/release/gengxin --version
```
