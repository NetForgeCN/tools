# anzhuang

Ubuntu 26 系列 x86_64 上的 OpenWrt 一键安装/首次编译工具，与 `gengxin` 共用安装脚本和 `gengxin-v*` 发版线。

- `anzhuang`：从零准备编译机并按 `buddycompile` 自带的 `configs/user.config` 编译完整固件
- `gengxin`：日常更新已有固件（`git pull` + `build.sh --update ../openwrt 8`），逻辑不变

## 前置条件（不满足直接报错退出）

1. **系统必须是 Ubuntu 26 系列**（如 Ubuntu 26.04 LTS x86_64）。宿主编译依赖清单（`bzip2 g++ gawk gcc git glibc-source libncurses-dev make unzip ccache`）与 apt 包名、glibc / ncurses / 内核头文件版本只在 Ubuntu 26 系列上验证过；其它发行版或版本可能出现依赖缺失、工具链不兼容或 OpenWrt 编译失败，因此程序主动拒绝执行。
2. **`~/openwrt` 必须不存在**。存在时视为非法状态，程序会打印详细信息及手工删除/备份命令后退出，需用户确认后手工处理再重新发起。原因：`anzhuang` 要从 `buddycompile/pins/openwrt.mk` 固定的 tag/commit 全新 clone，并与包注入、feeds 状态严格绑定；残留旧树、旧 `.config` 或漂移的 HEAD 会导致固定版本校验失败或产出不可预期的固件。

## 执行流程

```
git clone https://github.com/NetForgeCN/buddycompile.git ~/buddycompile   # 已存在则 git pull --ff-only
sh scripts/build.sh --stage env                                           # 安装宿主依赖（幂等，自行 sudo）
sh scripts/check-config.sh configs/user.config                            # 闸门：必须 has_config=true
sh scripts/build.sh --stage sources ../openwrt                            # 固定版本 OpenWrt 源码 + feeds + 注入包
sh scripts/build.sh --stage config ../openwrt from configs/user.config    # 应用 user.config + make defconfig
sh scripts/build.sh --stage build ../openwrt 8                            # 下载 + 编译整个固件
```

任一步失败立即退出。产物在 `~/openwrt/bin/targets/x86/64/`，主镜像为 `openwrt-x86-64-generic-squashfs-combined-efi.img.gz`。

## 使用

```sh
anzhuang                # 默认并行数 8
anzhuang --jobs 16      # 指定并行数（1-128）
anzhuang --dry-run      # 只做前置检查并打印计划，不改动系统
anzhuang update         # 升级整套工具（等价于 gengxin update）
anzhuang --check-update # 只检查是否有新版本
anzhuang --version
anzhuang --help
```

`update` 升级整套 `gengxin-v*` 工具（`anzhuang`、`gengxin`、`gengxin-sh`），与 `gengxin update` 效果相同；详见根 README 的[自升级](../README.md#自升级)。

请用普通用户运行，不要 `sudo anzhuang`；宿主依赖需要提权时由 `buddycompile/scripts/01-env.sh` 自行处理。

## 安装与卸载

与 `gengxin` 共用 [gengxin/install.sh](../gengxin/install.sh) 与 [gengxin/uninstall.sh](../gengxin/uninstall.sh)：

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/gengxin/install.sh | sh
```

脚本默认一次安装/更新 `gengxin`（含 `gengxin-sh`）与 `anzhuang`；`--anzhuang-only` 只装 `anzhuang`，`--gengxin-only` 只装 `gengxin`。
