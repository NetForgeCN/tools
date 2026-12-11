# tools

`gengxin` 是一个用于同步 buddycompile 源码树、触发 OpenWrt 更新构建并展示产物的 Rust 命令行工具。

## 功能

不带参数（或 `gengxin build`）时：

1. 进入 `~/buddycompile/`
2. 执行 `git pull`
3. 执行 `sh scripts/build.sh --update ../openwrt 8`
4. 将 `git pull` 和构建脚本的 stdout/stderr 原样输出到当前终端
5. 构建成功后检查并列出 `~/openwrt/bin/targets/x86/64/` 的内容

`git pull` 或构建脚本任一步失败，程序都会立即以非零状态退出。

## 同步源码树

buddycompile 的包是通过 `prepare.sh` 注入到 `~/openwrt` 源码树的。**只执行 `git pull` 更新 buddycompile，并不会更新 `~/openwrt` 里的包副本和菜单缓存**，因此 `make menuconfig` 里搜不到刚加入的包（例如 AirPlay2）。新增一个命令：

```sh
gengxin sync    # 只同步，不编译
```

等价于：

```sh
cd ~/buddycompile && sh scripts/sync.sh ../openwrt
```

`sync.sh` 会拉取 buddycompile 最新代码（`git pull --ff-only`）、重新注入 package/vendor、清理 kconfig 菜单缓存并按当前包集规范化 `.config`。`gengxin build` 已经包含同步步骤，不需要额外运行 `gengxin sync`。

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
gengxin              # 同步 + 编译
gengxin sync          # 只同步 ~/openwrt 源码树，不编译、不打开菜单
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

## 自动发版

每次推送到 `main`，GitHub Actions 都会自动构建静态链接的 `x86_64-unknown-linux-musl` 二进制并创建 release。版本规则：

1. 提交信息里指定版本，例如 `feat: xxx version: 0.2.0` 或 `version=v0.2.0`，就使用指定版本
2. 推送 `vX.Y.Z` 标签，就使用标签版本
3. 以上都没有，则取最新 release 的补丁号 +1：例如 `v0.1.1` → `v0.1.2`

版本号只在 CI 构建机里临时写入 `Cargo.toml`，不会回写仓库。并发提交会串行处理，避免版本冲突。

每个 release 上传：

- `gengxin-linux-x86_64`
- `gengxin-linux-x86_64.sha256`

## 本地构建

需要 Rust stable 工具链：

```sh
cargo build --release
./target/release/gengxin --version
```
