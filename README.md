# tools

`gengxin` 是一个用于触发 OpenWrt 更新构建并展示产物的 Rust 命令行工具。

## 功能

运行 `gengxin` 时会：

1. 进入 `~/buddycompile/`
2. 执行 `sh scripts/build.sh --update ../openwrt 8`
3. 将构建脚本的 stdout/stderr 原样输出到当前终端
4. 构建成功后检查并列出 `~/openwrt/bin/targets/x86/64/` 的内容

> 说明：子进程无法改变父 shell 的当前工作目录，因此这里不会把你当前的终端真的 `cd` 到输出目录，而是校验并展示该目录。如果你希望结束后终端停留在输出目录，可以再告诉我，我可以改成输出可 `eval` 的 shell 命令。

## Ubuntu 一键安装

系统级安装（安装到 `/usr/local/bin/gengxin`）：

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/install.sh | sudo sh
```

用户级安装（安装到 `~/.local/bin/gengxin`）：

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/install.sh | sh
```

安装脚本会自动下载最新 release 的 Linux x86_64 二进制和 SHA256 校验文件，校验通过后才安装。

安装后运行：

```sh
gengxin
gengxin --version
gengxin --help
```

## Release

推送 `v*` 标签后，GitHub Actions 会自动构建静态链接的 `x86_64-unknown-linux-musl` 二进制，并上传：

- `gengxin-linux-x86_64`
- `gengxin-linux-x86_64.sha256`

## 本地构建

需要 Rust stable 工具链：

```sh
cargo build --release
./target/release/gengxin --version
```
