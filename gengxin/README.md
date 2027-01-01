# gengxin

自用的 OpenWrt 更新工具（本仓库第一个工具）。两套并行：

- `gengxin`：Rust 静态二进制，单文件分发
- `gengxin-sh`：POSIX shell 版，约 2 KB

两者行为一致：

- `gengxin build`（默认）：`cd ~/buddycompile` → `git pull` → `sh scripts/build.sh --update ../openwrt 8` → 检查 `~/openwrt/bin/targets/x86/64/` 是否存在
- `gengxin sync`：只执行 `scripts/sync.sh ../openwrt`，同步源码树、注入包、刷新菜单，不编译
- `gengxin update`：升级整套工具（`gengxin`、`gengxin-sh`、`anzhuang`），见 [自升级](../README.md#自升级)

任一步失败立即退出。请用普通用户运行，不要 `sudo gengxin`。

## 安装（与 anzhuang 共用一套脚本）

默认一次安装/更新两个应用：`gengxin`（含 `gengxin-sh`）和 [`anzhuang`](../anzhuang/README.md)：

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/gengxin/install.sh | sh
```

只装某个应用或变体：

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/gengxin/install.sh -o /tmp/gengxin-install.sh
sh /tmp/gengxin-install.sh --gengxin-only   # 只装 gengxin（含 gengxin-sh）
sh /tmp/gengxin-install.sh --anzhuang-only  # 只装 anzhuang
sh /tmp/gengxin-install.sh --shell-only     # 只装 shell 版 gengxin-sh
sh /tmp/gengxin-install.sh --rust-only      # 只装 Rust 版 gengxin
```

Rust 版（`gengxin`、`anzhuang`）仅提供 Linux x86_64；shell 版任何有 `sh`/`git` 的系统都能用。可用 `--tag gengxin-vX.Y.Z` 指定版本、`--dir DIR` 指定安装目录、`--cosign-bin PATH` 指定 cosign 路径。

下载资产会先经 cosign 验签（GitHub OIDC 无密钥签名）再核对 SHA256。cosign 为必需依赖：使用 `--cosign-bin` / `COSIGN_BIN`、系统 PATH 中已有的 `cosign`，或由脚本自动下载固定版本 v3.1.7 并校验哈希后持久化缓存（后续升级直接复用，不再重复下载）；详见根 README 的[签名与验签](../README.md#签名与验签)。

每次执行都会对比本地版本：**首次执行即安装，再次执行即更新**，并打印当前版本、新版本号与本次操作（首次安装 / 更新 / 已是最新）；默认沿用已有安装位置，不会装出两份。

## 使用

```sh
gengxin
gengxin sync
gengxin-sh
gengxin-sh sync
gengxin update                  # 升级整套工具（等价于 anzhuang update）
gengxin -u                      # 等价写法
gengxin --check-update          # 只检查是否有新版本
gengxin --version
```

`update` 会先按语义化版本取最新 `gengxin-v*` Release，下载并验签该版本的 `install.sh`，再以当前程序所在目录为 `--dir` 执行它；整套工具共用同一版本线，因此 `gengxin update` 与 `anzhuang update` 效果相同，不会造成版本错配。

## 自动发版

`release-gengxin.yml` 独立运行，在 `gengxin/**`、`anzhuang/**` 改动或推送 `gengxin-v*` tag 时触发。版本规则：

1. commit message 带 `version: 0.2.0` 或 `version=v0.2.0`，用指定版本
2. 推送 `gengxin-vX.Y.Z` tag，用 tag 版本
3. 否则取最新 `gengxin-v*` release 补丁号 +1（`gengxin-v0.1.2` → `gengxin-v0.1.3`）

Release 包含（每项均附 `.sigstore.json` cosign 签名 bundle）：

- `gengxin-linux-x86_64` / `.sha256`
- `gengxin-sh` / `.sha256`
- `anzhuang-linux-x86_64` / `.sha256`
- `install.sh` / `.sigstore.json`

## 卸载

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/gengxin/uninstall.sh -o /tmp/gengxin-uninstall.sh
sudo sh /tmp/gengxin-uninstall.sh
```

会同时处理 `gengxin`、`gengxin-sh` 和 `anzhuang`，移到备份目录而不是直接删除。
