# NetForgeCN/tools

自用小工具集合。`gengxin` 与 `anzhuang` 共用一套安装脚本和 `gengxin-v*` 发版流水线；`atom` 独立目录、独立安装脚本与 `atom-v*` 发版流水线，互不干扰。

## 工具导航

- [gengxin — OpenWrt 编译与同步](#gengxin)
- [anzhuang — Ubuntu 26 一键安装并编译 OpenWrt 固件](#anzhuang)
- [atom — macOS FakeIP 分流临时切换](#atom)
- [自升级](#自升级)
- [签名与验签](#签名与验签)

---

## gengxin

自用的 OpenWrt 更新工具，两套并行：Rust 静态二进制 `gengxin` 与 POSIX shell 版 `gengxin-sh`，行为一致。

- `gengxin build`（默认）：`cd ~/buddycompile` → `git pull` → `sh scripts/build.sh --update ../openwrt 8` → 检查 `~/openwrt/bin/targets/x86/64/` 是否存在
- `gengxin sync`：只执行 `scripts/sync.sh ../openwrt`，同步源码树、注入包、刷新菜单，不编译
- `gengxin update`（或 `gengxin -u` / `gengxin --update`）：升级整套工具，见 [自升级](#自升级)

任一步失败立即退出。请用普通用户运行，不要 `sudo gengxin`。

### 安装

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/gengxin/install.sh | sh
```

这一套安装脚本默认同时安装/更新两个应用：`gengxin`（含 `gengxin-sh`）与 [anzhuang](#anzhuang)。`--gengxin-only` / `--anzhuang-only` 只装其中一个，`--shell-only` / `--rust-only` 只装 gengxin 的对应变体，`--tag gengxin-vX.Y.Z` 指定版本，`--dir DIR` 指定安装目录。Rust 版仅提供 Linux x86_64，shell 版任何有 `sh`/`git` 的系统都能用。

脚本每次执行都会查询最新 `gengxin-v*` Release 并对比本地版本：**首次执行即安装，再次执行即更新**，并打印当前版本、新版本号与本次操作（首次安装 / 更新 / 已是最新）；默认沿用已有安装位置，不会装出两份。

### 使用

```sh
gengxin
gengxin sync
gengxin-sh
gengxin-sh sync
gengxin update                 # 升级整套工具（gengxin / gengxin-sh / anzhuang）
gengxin --check-update         # 只检查是否有新版本
gengxin --version
```

### 卸载

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/gengxin/uninstall.sh -o /tmp/gengxin-uninstall.sh
sudo sh /tmp/gengxin-uninstall.sh
```

同时处理 `gengxin`、`gengxin-sh` 与 `anzhuang`，移到备份目录而不是直接删除。

### 发版

`.github/workflows/release-gengxin.yml` 独立运行，按 `gengxin-vX.Y.Z` 发版，资产为 `gengxin-linux-x86_64`、`gengxin-sh`、`anzhuang-linux-x86_64` 及对应 `.sha256`。详见 [gengxin/README.md](gengxin/README.md)。

---

## anzhuang

Ubuntu 26 系列 x86_64 上的**一键安装/首次编译**工具，对应 `openwrt` 库日更流水线的本地版本：自动安装宿主编译依赖 → 自动拉 `buddycompile` → 校验并使用 `buddycompile/configs/user.config` → 拉固定版本 OpenWrt 源码并注入包 → 编译出完整固件。日常更新已有固件仍用 `gengxin`，两者程序逻辑互不干扰。

### 前置条件（不满足即报错退出）

1. **必须是 Ubuntu 26 系列**（如 26.04 LTS x86_64）：宿主依赖包清单与 apt 包名、glibc / ncurses / 内核头文件版本只在 Ubuntu 26 系列上验证过，其它系统会出现依赖缺失或工具链不兼容，因此主动拒绝执行。
2. **`~/openwrt` 必须不存在**：`anzhuang` 需要从 `buddycompile/pins/openwrt.mk` 固定的 tag/commit 全新 clone；已有旧树、旧 `.config` 或漂移 HEAD 会导致固定版本校验失败或产出不可预期固件。若已存在，程序会打印详细原因与手工备份/删除命令后退出，需用户手工处理后再执行。

### 安装

与 `gengxin` 共用同一套脚本（默认两个应用都装）：

```sh
curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/gengxin/install.sh | sh
```

只装 `anzhuang` 加 `--anzhuang-only`；详见 [gengxin 安装](#安装)。

### 使用

```sh
anzhuang                # 默认并行数 8
anzhuang --jobs 16      # 指定并行数（1-128）
anzhuang --dry-run      # 只做前置检查并打印计划，不改动系统
anzhuang update         # 升级整套工具（等价于 gengxin update）
anzhuang --check-update # 只检查是否有新版本
anzhuang --version
```

请用普通用户运行，不要 `sudo anzhuang`；宿主依赖需要提权时由 `buddycompile/scripts/01-env.sh` 自行处理。产物在 `~/openwrt/bin/targets/x86/64/`，主镜像为 `openwrt-x86-64-generic-squashfs-combined-efi.img.gz`。详见 [anzhuang/README.md](anzhuang/README.md)。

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
atom 192.0.2.10                    # 快捷配置，等价于 atom apply 192.0.2.10
atom apply 192.0.2.10              # 完整流程
atom apply 192.0.2.10 --service "Ethernet"       # 手动指定网络服务
atom apply 192.0.2.10 --fakeip-cidr 198.18.0.0/15 # 手动指定 FakeIP 网段
atom --dry-run 192.0.2.10          # 只推演变更，不实际修改系统
atom status                           # 查看期望状态 vs 实际状态、漂移与连通性
atom restore                          # 只撤销网络改动，保留程序
atom uninstall                        # 先 restore，再移走二进制
atom update                           # 升级 atom 到最新 Release
atom --check-update                   # 只检查是否有新版本
atom --version
```

所有操作子命令（`apply` / `status` / `restore` / `uninstall`）统一以 root 执行，普通用户运行时自动 `exec sudo` 重跑自身（`--help` / `--version` 无需提权）。

`apply` 的执行顺序：

1. 通过 `route -n get default` + `networksetup -listnetworkserviceorder` + `networksetup -getinfo` 自动定位当前联网服务（能区分同一网卡上的 PPPoE 与 Ethernet），并预检目标 IP 的 53/7890 端口与 DNS 响应。
2. 快照原 DNS 配置（DHCP 或手动服务器列表），写入状态文件 `/var/db/atom/state.json`（0600）。
3. 修改该服务的 DNS 为目标 IP 并刷新 DNS 缓存。
4. 向 atom DNS 采样 `www.google.com`、`www.youtube.com`、`dns.google`、`www.cloudflare.com` 的解析结果，从返回的 FakeIP 推导网段（优先匹配 `198.18.0.0/15` 等已知保留段，其次取公共前缀），并校验网段不会包含本机 IP、默认网关或 atom 自身。
5. 添加该网段的静态路由到目标 IP，完成。
6. 系统操作任一步失败自动回滚：**先恢复 DNS，再删除路由**，不会留下「DNS 返回 FakeIP 但路由已断」的黑洞。程序不做端到端连通性检测，实际可用性请用 `curl --noproxy '*' -I https://www.google.com` 自行验证。

### 恢复与「临时」说明

`atom restore` 会把 DNS 恢复为原值（原 DHCP 则 `setdnsservers <服务> empty`，原手动则恢复原服务器列表），再删除由本程序添加的路由，最后删除状态文件。如果检测到系统当前值已被外部改动，默认拒绝强恢复，需加 `--force`。

**切换网络服务后再次 `apply`**：程序会先检查状态文件记录的服务与当前服务是否不同。若不同，会先按旧状态还原旧服务 DNS、删除旧 FakeIP 路由并清理旧状态，再配置新服务；新服务的 `original_dns` 只取新服务自身的当前 DNS，不会误用旧服务的原值。若旧服务 DNS 已被外部改动或无法读取，为避免覆盖外部配置或丢失原 DNS，程序会中止并保留状态文件，提示先运行 `atom restore --force` 恢复旧服务后再重新 `apply`。

`atom uninstall` 会先执行 `restore`，再把二进制移到 `~/.atom-uninstall-backup/<时间戳>/atom`（`atom/uninstall.sh` 行为一致）。`--dry-run` 可只推演变更、不改动系统；测试时还可用 `ATOM_STATE_DIR` 指定独立的状态目录。

**注意**：`sudo route -n add` 是临时的（重启即失效），但 macOS 的 `networksetup -setdnsservers` 改的是网络服务的持久配置，重启后仍保留。因此纯手动模式下，电脑重启或网络切换后路由会消失而 DNS 还在，此时 `atom status` 会告警，人工执行 `atom restore` 或重新 `atom apply <IP>` 即可。本程序不安装 LaunchAgent、不常驻后台。

### 注意事项

浏览器开启「安全 DNS / DoH」、IPv6 RA 下发 DNS、VPN 下发 DNS，以及终端里的 `HTTP_PROXY` 等环境变量，都会绕过本机 DNS 或干扰验收；程序会提示但不强行接管。验收真实链路时请使用 `curl --noproxy '*'`。

### 发版

`.github/workflows/release-atom.yml` 独立运行，在 `macOS` 上构建 arm64/x86_64，按 `atom-vX.Y.Z` 发版，资产为 `atom-darwin-arm64`、`atom-darwin-x86_64`、对应 `.sha256` 与 `.sigstore.json`，以及 `install.sh` 与其签名。源码零第三方 crate，纯 Rust std；平台相关调用集中在 `src/sys/darwin.rs`，便于后续扩展其它平台。

---

## 自升级

三个程序都内置 `update` 命令（也接受 `-u` / `--update`），`--check-update` 只查看最新版本、不下载不安装，不必再回 README 找升级命令：

| 命令 | 升级范围 |
|---|---|
| `gengxin update` / `anzhuang update` | 整套 `gengxin-v*`：`gengxin`、`gengxin-sh`、`anzhuang` |
| `atom update` | `atom-v*`：`atom` |

`gengxin` 与 `anzhuang` 共用同一条 `gengxin-v*` 版本线、同一套 `install.sh` 与同一份 Release 签名，因此**执行其中任何一个的 `update` 都会把三个二进制一起升级**，避免同一台机器上出现版本错配；`atom` 是独立版本线，单独升级自己。

自升级链路（不重复实现下载逻辑，也不放宽签名校验）：

1. 查询 GitHub Releases，按语义化版本取该版本线最新 tag；
2. 下载该 tag 的 `install.sh` 与 `install.sh.sigstore.json`，先用 cosign 验签 `install.sh`（身份与 issuer 约束见 [签名与验签](#签名与验签)）；
3. 以当前程序所在目录为 `--dir`，执行验过签的 `install.sh`；由它验签每个二进制、核对 SHA256 后原子替换安装（同目录临时文件 + `mv -f`，避免覆盖正在运行的程序触发 `ETXTBSY`）。

cosign 依赖解析与安装脚本一致（`COSIGN_BIN` → PATH → 自动下载 v3.1.7 并校验哈希后缓存复用）。`atom update` 仅在目标目录不可写时自动提权；`gengxin` / `anzhuang` 保持普通用户执行。若本地是尚未内置 `update` 的旧版，请先用上方的 `curl | sh` 命令升级一次，之后即可直接 `update`。

---

## 签名与验签

所有 Release 资产（含 `install.sh`）在发版 CI 中用 [sigstore/cosign](https://github.com/sigstore/cosign) v3.1.7 无密钥签名（GitHub OIDC，无需长期私钥），产出 `<asset>.sigstore.json` bundle，内含签名、Fulcio 短期证书与 Rekor 透明日志证明。SHA256 只防传输损坏；签名额外证明资产确实由本仓库的指定 workflow 构建，提供独立于 Release 内容的信任锚。

**安装脚本强制验签**：下载资产后先用 cosign 校验 bundle，再核对 SHA256，任一失败即拒绝安装。cosign 是必需依赖，解析顺序为：

1. `--cosign-bin PATH` 或 `COSIGN_BIN` 环境变量
2. 系统 PATH 中的 `cosign`
3. 自动下载 `sigstore/cosign` v3.1.7 对应平台二进制（macOS arm64/amd64、Linux x86_64/arm64），用脚本内置的官方 SHA256 校验后**持久化缓存**，后续安装/升级直接复用，不再重复下载

自动下载的 cosign 默认缓存在 `${XDG_CACHE_HOME:-$HOME/.cache}/netforge-tools/cosign-v3.1.7-cosign-<平台>`，可用 `COSIGN_CACHE_DIR` 指定其它目录；每次命中缓存前都会重算 SHA256，不匹配则重新下载。缓存目录不可写时自动降级为临时目录（当次仍会下载，但安装不受影响）。如需清理：`rm -rf "${XDG_CACHE_HOME:-$HOME/.cache}/netforge-tools"`。

验签约束：`--certificate-oidc-issuer https://token.actions.githubusercontent.com`，身份正则为 `^https://github.com/NetForgeCN/tools/\.github/workflows/release-(atom|gengxin)\.yml@refs/(heads/main|tags/(atom|gengxin)-v[0-9]+\.[0-9]+\.[0-9]+)$`。启用签名之前的旧 Release 无 bundle，安装脚本会拒绝并提示升级。

如需对安装脚本本身先验签再执行，可固定到某个已签名 tag：

```sh
TAG="atom-v0.1.11"   # 或任意已签名的 release tag
BASE="https://github.com/NetForgeCN/tools/releases/download/${TAG}"
curl -fsSL "$BASE/install.sh" -o /tmp/install.sh
curl -fsSL "$BASE/install.sh.sigstore.json" -o /tmp/install.sh.sigstore.json
cosign verify-blob \
  --bundle /tmp/install.sh.sigstore.json \
  --certificate-identity-regexp '^https://github.com/NetForgeCN/tools/\.github/workflows/release-(atom|gengxin)\.yml@refs/(heads/main|tags/(atom|gengxin)-v[0-9]+\.[0-9]+\.[0-9]+)$' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  /tmp/install.sh && sh /tmp/install.sh
```
