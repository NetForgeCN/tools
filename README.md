# tools

自用的 OpenWrt 更新工具。两套并行：

- `gengxin`：Rust 静态二进制，单文件分发
- `gengxin-sh`：POSIX shell 版，约 2 KB

两者行为一致：

- `gengxin build`（默认）：`cd ~/buddycompile` → `git pull` → `sh scripts/build.sh --update ../openwrt 8` → 列出 `~/openwrt/bin/targets/x86/64/`
- `gengxin sync`：只执行 `scripts/sync.sh ../openwrt`，同步源码树、注入包、刷新菜单，不编译

任一步失败立即退出。请用普通用户运行，不要 `sudo gengxin`。

## 安装

默认两套都装：

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/install.sh | sh
```

只装 shell 版：

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/install.sh -o /tmp/gengxin-install.sh
sh /tmp/gengxin-install.sh --shell-only
```

只装 Rust 版加 `--rust-only`。Rust 版仅支持 Linux x86_64；shell 版任何有 `sh`/`git` 的系统都能用。

## 使用

```sh
gengxin
gengxin sync
gengxin-sh
gengxin-sh sync
gengxin --version
```

## 自动发版

每次 push 到 `main` 自动构建并发布。版本规则：

1. commit message 带 `version: 0.2.0` 或 `version=v0.2.0`，用指定版本
2. 推送 `vX.Y.Z` tag，用 tag 版本
3. 否则取最新 release 补丁号 +1（`v0.1.2` → `v0.1.3`）

Release 包含：

- `gengxin-linux-x86_64` / `.sha256`
- `gengxin-sh` / `.sha256`

## 卸载

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/uninstall.sh -o /tmp/gengxin-uninstall.sh
sudo sh /tmp/gengxin-uninstall.sh
```

会同时处理 `gengxin` 和 `gengxin-sh`，移到备份目录而不是直接删除。
