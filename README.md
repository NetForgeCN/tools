# NetForgeCN/tools

自用小工具集合。每个工具独立目录、独立安装脚本、独立发版流水线，互不干扰。

## 工具导航

- [gengxin — OpenWrt 编译与同步](#gengxin)
- [atom — macOS FakeIP 分流临时切换](#atom)

---

## gengxin

自用的 OpenWrt 更新工具，两套并行：Rust 静态二进制 `gengxin` 与 POSIX shell 版 `gengxin-sh`，行为一致。

- `gengxin build`（默认）：`cd ~/buddycompile` → `git pull` → `sh scripts/build.sh --update ../openwrt 8` → 检查 `~/openwrt/bin/targets/x86/64/` 是否存在
- `gengxin sync`：只执行 `scripts/sync.sh ../openwrt`，同步源码树、注入包、刷新菜单，不编译

任一步失败立即退出。请用普通用户运行，不要 `sudo gengxin`。

### 安装

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/gengxin/install.sh | sh
```

默认两套都装；`--shell-only` 只装 shell 版，`--rust-only` 只装 Rust 版，`--tag gengxin-vX.Y.Z` 指定版本，`--dir DIR` 指定安装目录。Rust 版仅提供 Linux x86_64，shell 版任何有 `sh`/`git` 的系统都能用。

脚本每次执行都会查询最新 `gengxin-v*` Release 并对比本地版本：**首次执行即安装，再次执行即更新**，并打印当前版本、新版本号与本次操作（首次安装 / 更新 / 已是最新）；默认沿用已有安装位置，不会装出两份。

### 使用

```sh
gengxin
gengxin sync
gengxin-sh
gengxin-sh sync
gengxin --version
```

### 卸载

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/gengxin/uninstall.sh -o /tmp/gengxin-uninstall.sh
sudo sh /tmp/gengxin-uninstall.sh
```

同时处理 `gengxin` 与 `gengxin-sh`，移到备份目录而不是直接删除。

### 发版

`.github/workflows/release-gengxin.yml` 独立运行，按 `gengxin-vX.Y.Z` 发版，资产为 `gengxin-linux-x86_64`、`gengxin-sh` 及对应 `.sha256`。详见 [gengxin/README.md](gengxin/README.md)。

---

## atom

macOS 上把本机临时接入 atom 旁路由的 FakeIP 分流：**自动找到当前联网的网络服务 → 把它的 DNS 改成 atom 的 IP → 探测实际返回的 FakeIP 网段 → 把该网段路由到 atom**。不改主路由，不动系统长期配置以外的东西（DNS 例外，见下方说明），不装后台常驻服务。

### 安装

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/atom/install.sh | sudo sh
```

注意 `sudo` 必须放在 `sh` 前面：`sudo curl ... | sh` 只提权 `curl`，`sh` 仍是普通用户，写 `/usr/local/bin` 会报 `Permission denied`。若不想用 root，可装到用户目录：

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/atom/install.sh | sh -s -- --dir "$HOME/.local/bin"
```

按 `atom-v*` 取最新 Release，下载 `atom-darwin-arm64` 或 `atom-darwin-x86_64` 并用 `.sha256` 校验，默认装到 `/usr/local/bin/atom`。支持 `--tag atom-vX.Y.Z` 指定版本、`--dir DIR` 指定安装目录。安装前会检查 PATH 中是否已有同名 `atom` 命令，避免覆盖其它程序。

脚本每次执行都会对比本地版本：**首次执行即安装，再次执行即更新**，并打印当前版本、新版本号与本次操作（首次安装 / 更新 / 已是最新）；未指定 `--dir` 时沿用已有安装位置，不会装出两份。

### 使用

```sh
atom 192.168.1.113                    # 快捷配置，等价于 atom apply 192.168.1.113
atom apply 192.168.1.113              # 完整流程
atom apply 192.168.1.113 --service "Ethernet"       # 手动指定网络服务
atom apply 192.168.1.113 --fakeip-cidr 198.18.0.0/15 # 手动指定 FakeIP 网段
atom --dry-run 192.168.1.113          # 只推演变更，不实际修改系统
atom status                           # 查看期望状态 vs 实际状态、漂移与连通性
atom restore                          # 只撤销网络改动，保留程序
atom uninstall                        # 先 restore，再移走二进制
atom --version
```

所有操作子命令（`apply` / `status` / `restore` / `uninstall`）统一以 root 执行，普通用户运行时自动 `exec sudo` 重跑自身（`--help` / `--version` 无需提权）。

`apply` 的执行顺序：

1. 通过 `route -n get default` + `networksetup -listnetworkserviceorder` + `networksetup -getinfo` 自动定位当前联网服务（能区分同一 `en0` 上的 PPPoE 与 Ethernet），并预检目标 IP 的 53/7890 端口与 DNS 响应。
2. 快照原 DNS 配置（DHCP 或手动服务器列表），写入状态文件 `/var/db/atom/state.json`（0600）。
3. 修改该服务的 DNS 为目标 IP 并刷新 DNS 缓存。
4. 向 atom DNS 采样 `www.google.com`、`www.youtube.com`、`dns.google`、`www.cloudflare.com` 的解析结果，从返回的 FakeIP 推导网段（优先匹配 `198.18.0.0/15` 等已知保留段，其次取公共前缀），并校验网段不会包含本机 IP、默认网关或 atom 自身。
5. 添加该网段的静态路由到目标 IP，完成。
6. 系统操作任一步失败自动回滚：**先恢复 DNS，再删除路由**，不会留下「DNS 返回 FakeIP 但路由已断」的黑洞。程序不做端到端连通性检测，实际可用性请用 `curl --noproxy '*' -I https://www.google.com` 自行验证。

### 恢复与「临时」说明

`atom restore` 会把 DNS 恢复为原值（原 DHCP 则 `setdnsservers <服务> empty`，原手动则恢复原服务器列表），再删除由本程序添加的路由，最后删除状态文件。如果检测到系统当前值已被外部改动，默认拒绝强恢复，需加 `--force`。

`atom uninstall` 会先执行 `restore`，再把二进制移到 `~/.atom-uninstall-backup/<时间戳>/atom`（`atom/uninstall.sh` 行为一致）。`--dry-run` 可只推演变更、不改动系统；测试时还可用 `ATOM_STATE_DIR` 指定独立的状态目录。

**注意**：`sudo route -n add` 是临时的（重启即失效），但 macOS 的 `networksetup -setdnsservers` 改的是网络服务的持久配置，重启后仍保留。因此纯手动模式下，电脑重启或网络切换后路由会消失而 DNS 还在，此时 `atom status` 会告警，人工执行 `atom restore` 或重新 `atom apply <IP>` 即可。本程序不安装 LaunchAgent、不常驻后台。

### 注意事项

浏览器开启「安全 DNS / DoH」、IPv6 RA 下发 DNS、VPN 下发 DNS，以及终端里的 `HTTP_PROXY` 等环境变量，都会绕过本机 DNS 或干扰验收；程序会提示但不强行接管。验收真实链路时请使用 `curl --noproxy '*'`。

### 发版

`.github/workflows/release-atom.yml` 独立运行，在 `macOS` 上构建 arm64/x86_64，按 `atom-vX.Y.Z` 发版，资产为 `atom-darwin-arm64`、`atom-darwin-x86_64` 及对应 `.sha256`。源码零第三方 crate，纯 Rust std；平台相关调用集中在 `src/sys/darwin.rs`，便于后续扩展其它平台。
