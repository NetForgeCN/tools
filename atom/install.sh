#!/bin/sh
set -eu

REPO="NetForgeCN/tools"
API="https://api.github.com/repos/${REPO}/releases?per_page=100"
INSTALL_DIR=""
PIN_TAG=""
FORCE=0
COSIGN_VERSION="v3.1.7"
COSIGN_BASE="https://github.com/sigstore/cosign/releases/download/${COSIGN_VERSION}"
COSIGN_IDENTITY_REGEXP='^https://github.com/NetForgeCN/tools/\.github/workflows/release-(atom|gengxin)\.yml@refs/(heads/main|tags/(atom|gengxin)-v[0-9]+\.[0-9]+\.[0-9]+)$'
COSIGN_OIDC_ISSUER="https://token.actions.githubusercontent.com"

usage() {
    echo "用法: install.sh [选项]"
    echo
    echo "  首次执行本脚本即安装，再次执行即更新到最新 Release。"
    echo "  所有下载资产均经 cosign 验签（GitHub OIDC 无密钥签名）后才会安装。"
    echo
    echo "  --tag TAG         指定 release tag（默认取最新 atom-v*）"
    echo "  --dir DIR         安装目录（默认沿用已安装位置，否则 /usr/local/bin）"
    echo "  --cosign-bin PATH 指定 cosign 路径（也可用 COSIGN_BIN 环境变量）"
    echo "  --force           允许覆盖 PATH 中已有的同名 atom 命令"
    echo "  -h, --help        显示帮助"
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --tag)
            [ "$#" -ge 2 ] || { echo "atom: --tag 缺少参数" >&2; exit 1; }
            PIN_TAG="$2"
            shift 2
            ;;
        --dir)
            [ "$#" -ge 2 ] || { echo "atom: --dir 缺少参数" >&2; exit 1; }
            INSTALL_DIR="$2"
            shift 2
            ;;
        --cosign-bin)
            [ "$#" -ge 2 ] || { echo "atom: --cosign-bin 缺少参数" >&2; exit 1; }
            COSIGN_BIN="$2"
            shift 2
            ;;
        --force) FORCE=1; shift ;;
        -h | --help) usage; exit 0 ;;
        *) echo "atom: 未知参数: $1" >&2; usage >&2; exit 1 ;;
    esac
done

if [ "$(uname -s)" != "Darwin" ]; then
    echo "atom: 当前仅支持 macOS（检测到 $(uname -s)）" >&2
    exit 1
fi

case "$(uname -m)" in
    arm64 | aarch64) ASSET="atom-darwin-arm64" ;;
    x86_64) ASSET="atom-darwin-x86_64" ;;
    *) echo "atom: 不支持的架构: $(uname -m)" >&2; exit 1 ;;
esac

for command in curl mktemp install awk sed shasum; do
    if ! command -v "$command" >/dev/null 2>&1; then
        echo "atom: 缺少必要命令: $command" >&2
        exit 1
    fi
done

# macOS 自带 curl 在 --retry 遇到 404 时可能返回 0，需同时确认文件非空
download() {
    dl_url=$1
    dl_dest=$2
    if ! curl -fL --retry 3 --proto '=https' --tlsv1.2 "$dl_url" -o "$dl_dest" || [ ! -s "$dl_dest" ]; then
        echo "atom: 下载失败: $dl_url" >&2
        return 1
    fi
}

sha256_of() {
    shasum -a 256 "$1" | awk '{print $1}'
}

# 仅当文件哈希与内置官方 SHA256 一致时才写入缓存，失败静默降级
cache_cosign_from() {
    [ -n "$cosign_cached" ] || return 0
    [ "$(sha256_of "$1")" = "$cosign_sha" ] || return 0
    mkdir -p "$cosign_cache_dir" 2>/dev/null || return 0
    cp "$1" "${cosign_cached}.tmp.$$" 2>/dev/null || return 0
    if chmod +x "${cosign_cached}.tmp.$$" 2>/dev/null \
        && mv -f "${cosign_cached}.tmp.$$" "$cosign_cached" 2>/dev/null; then
        echo "atom: cosign 已缓存到 ${cosign_cached}（后续升级直接复用）"
    else
        rm -f "${cosign_cached}.tmp.$$"
    fi
}

# cosign 为必需依赖：优先显式指定，其次 PATH，其次持久化缓存，否则自动下载并校验哈希
ensure_cosign() {
    case "$(uname -s):$(uname -m)" in
        Darwin:arm64)
            cosign_asset="cosign-darwin-arm64"
            cosign_sha="b631fe3891235e5359c0564b789b958862b36cb16ef476954caac7e57c150522" ;;
        Darwin:x86_64)
            cosign_asset="cosign-darwin-amd64"
            cosign_sha="95e7b4de8ede9874d7e3550e80ba792341490fa6ad33b8dd704dec9fa86943b6" ;;
        Linux:x86_64)
            cosign_asset="cosign-linux-amd64"
            cosign_sha="51c91de4d1a42872db0067b48518175e8cb08f6c1d53c21bdc8cb1c552f53afe" ;;
        Linux:arm64 | Linux:aarch64)
            cosign_asset="cosign-linux-arm64"
            cosign_sha="c84ae4e7cf6e53144927a255cc74f160d737d916332d2e78eec681ec33b90977" ;;
        *)
            cosign_asset=""
            cosign_sha="" ;;
    esac

    if [ -n "${COSIGN_CACHE_DIR:-}" ]; then
        cosign_cache_dir=$COSIGN_CACHE_DIR
    else
        cosign_cache_dir="${XDG_CACHE_HOME:-$HOME/.cache}/netforge-tools"
    fi
    if [ -n "$cosign_asset" ]; then
        cosign_cached="$cosign_cache_dir/cosign-${COSIGN_VERSION}-${cosign_asset}"
    else
        cosign_cached=""
    fi

    if [ -n "${COSIGN_BIN:-}" ]; then
        if [ ! -x "$COSIGN_BIN" ]; then
            echo "atom: COSIGN_BIN 不可执行: $COSIGN_BIN" >&2
            exit 1
        fi
        echo "atom: 使用指定 cosign: $COSIGN_BIN"
        cache_cosign_from "$COSIGN_BIN"
        return
    fi
    if command -v cosign >/dev/null 2>&1; then
        COSIGN_BIN=$(command -v cosign)
        echo "atom: 使用系统 cosign: $COSIGN_BIN"
        cache_cosign_from "$COSIGN_BIN"
        return
    fi
    if [ -n "$cosign_cached" ] && [ -x "$cosign_cached" ] \
        && [ "$(sha256_of "$cosign_cached")" = "$cosign_sha" ]; then
        echo "atom: 使用已缓存 cosign: $cosign_cached"
        COSIGN_BIN="$cosign_cached"
        return
    fi
    if [ -z "$cosign_asset" ]; then
        echo "atom: 未找到 cosign，且当前平台不支持自动下载；请安装 cosign 或设置 COSIGN_BIN" >&2
        exit 1
    fi

    echo "atom: 未找到 cosign，自动下载 ${COSIGN_VERSION} (${cosign_asset}) ..."
    download "$COSIGN_BASE/$cosign_asset" "$temp_dir/cosign" || {
        echo "atom: 下载 cosign 失败；请安装 cosign 或设置 COSIGN_BIN" >&2
        exit 1
    }
    got=$(sha256_of "$temp_dir/cosign")
    if [ "$got" != "$cosign_sha" ]; then
        echo "atom: cosign 二进制 SHA256 校验失败（期望 $cosign_sha，实际 $got）" >&2
        exit 1
    fi
    chmod +x "$temp_dir/cosign"
    cache_cosign_from "$temp_dir/cosign"
    COSIGN_BIN="$temp_dir/cosign"
}

verify_signature() {
    file=$1
    bundle="${file}.sigstore.json"
    asset_name=$(basename "$file")
    if ! download "$BASE/${asset_name}.sigstore.json" "$bundle"; then
        echo "atom: 未找到 ${asset_name}.sigstore.json 签名文件" >&2
        echo "atom: 该 Release 早于 cosign 签名启用，请升级到已签名版本" >&2
        exit 1
    fi
    if ! "$COSIGN_BIN" verify-blob \
        --bundle "$bundle" \
        --certificate-identity-regexp "$COSIGN_IDENTITY_REGEXP" \
        --certificate-oidc-issuer "$COSIGN_OIDC_ISSUER" \
        "$file"; then
        echo "atom: ${asset_name} cosign 签名校验失败，拒绝安装" >&2
        exit 1
    fi
    echo "atom: ${asset_name} cosign 签名校验通过"
}

version_from_tag() {
    printf '%s\n' "$1" | sed 's/^atom-v//; s/^v//'
}

version_from_bin() {
    bin=$1
    [ -x "$bin" ] || return 0
    "$bin" --version 2>/dev/null | sed -n 's/.*atom \([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\).*/\1/p' | head -n 1 || true
}

# 同名命令检测：允许覆盖本工具旧版，拒绝覆盖其它 atom 程序
EXISTING_PATH=""
EXISTING_VERSION=""
if command -v atom >/dev/null 2>&1; then
    EXISTING_PATH=$(command -v atom)
    EXISTING_VERSION=$(version_from_bin "$EXISTING_PATH")
    if [ -z "$EXISTING_VERSION" ]; then
        version=$(atom --version 2>/dev/null | head -n 1 || true)
        if [ "$FORCE" -ne 1 ]; then
            echo "atom: PATH 中已存在同名命令 ${EXISTING_PATH}（版本输出: ${version:-无}），拒绝覆盖" >&2
            echo "atom: 如确认替换，请加 --force" >&2
            exit 1
        fi
        echo "atom: --force 已启用，将覆盖 ${EXISTING_PATH}"
        EXISTING_VERSION=""
    fi
fi

# 安装目录策略：显式 --dir > 沿用已安装位置 > 默认 /usr/local/bin
if [ -z "$INSTALL_DIR" ] && [ -n "$EXISTING_PATH" ]; then
    case "$EXISTING_PATH" in
        */*) INSTALL_DIR="${EXISTING_PATH%/*}" ;;
    esac
fi
if [ -z "$INSTALL_DIR" ]; then
    INSTALL_DIR="/usr/local/bin"
fi

resolve_latest_tag() {
    if [ -n "$PIN_TAG" ]; then
        printf '%s\n' "$PIN_TAG"
        return
    fi
    json=$(curl -fsSL --retry 3 --proto '=https' --tlsv1.2 "$API") || {
        echo "atom: 无法查询最新 release" >&2
        exit 1
    }
    # GitHub Releases 接口顺序不保证按时间，按语义化版本取最大值
    tag=$(printf '%s\n' "$json" | awk '
        /"tag_name":/ {
            sub(/.*"tag_name"[[:space:]]*:[[:space:]]*"/, "")
            sub(/".*/, "")
            if (index($0, "atom-v") == 1) {
                ver = substr($0, 7)
                if (ver ~ /^[0-9]+\.[0-9]+\.[0-9]+$/) {
                    split(ver, a, ".")
                    key = sprintf("%09d.%09d.%09d", a[1], a[2], a[3])
                    if (key > best) { best = key; best_tag = $0 }
                }
            }
        }
        END { if (best_tag != "") print best_tag }')
    if [ -z "$tag" ]; then
        echo "atom: 未找到 atom-v* 的 release" >&2
        exit 1
    fi
    printf '%s\n' "$tag"
}

TAG=$(resolve_latest_tag)
TARGET_VERSION=$(version_from_tag "$TAG")
if [ -z "$TARGET_VERSION" ]; then
    echo "atom: 无法从 tag ${TAG} 解析版本号" >&2
    exit 1
fi
BASE="https://github.com/${REPO}/releases/download/${TAG}"

# 当前版本只看目标安装目录；未指定 --dir 时 INSTALL_DIR 已沿用了 PATH 中的已安装位置
CURRENT_VERSION=""
if [ -x "$INSTALL_DIR/atom" ]; then
    CURRENT_VERSION=$(version_from_bin "$INSTALL_DIR/atom")
fi

if [ -z "$CURRENT_VERSION" ]; then
    ACTION="首次安装"
elif [ "$CURRENT_VERSION" = "$TARGET_VERSION" ]; then
    ACTION="已是最新版本，重新校验安装 (${CURRENT_VERSION})"
else
    ACTION="更新已安装的工具 (${CURRENT_VERSION} -> ${TARGET_VERSION})"
fi

echo "atom: 当前版本: ${CURRENT_VERSION:-未安装}${CURRENT_VERSION:+ (${INSTALL_DIR}/atom)}"
echo "atom: 新版本号: ${TARGET_VERSION} (${TAG})"
echo "atom: 操作: ${ACTION}，资产 ${ASSET}"

temp_dir=$(mktemp -d)
trap 'rm -rf "$temp_dir"' EXIT HUP INT TERM

ensure_cosign

download "$BASE/$ASSET" "$temp_dir/$ASSET" || exit 1
download "$BASE/$ASSET.sha256" "$temp_dir/$ASSET.sha256" || exit 1
verify_signature "$temp_dir/$ASSET"

expected=$(awk '{print $1}' "$temp_dir/$ASSET.sha256")
actual=$(shasum -a 256 "$temp_dir/$ASSET" | awk '{print $1}')
if [ "$expected" != "$actual" ]; then
    echo "atom: SHA256 校验失败" >&2
    echo "  期望: $expected" >&2
    echo "  实际: $actual" >&2
    exit 1
fi
echo "atom: SHA256 校验通过"

if ! mkdir -p "$INSTALL_DIR" 2>/dev/null || [ ! -w "$INSTALL_DIR" ]; then
    echo "atom: 安装目录 ${INSTALL_DIR} 不可写（当前用户 $(id -un)）" >&2
    echo "atom: 请以 root 执行整个脚本：" >&2
    echo "atom:   curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/atom/install.sh | sudo sh" >&2
    echo "atom: 或安装到用户目录（无需 sudo）：" >&2
    echo "atom:   curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/atom/install.sh | sh -s -- --dir \"\$HOME/.local/bin\"" >&2
    exit 1
fi
# 同目录临时文件 + mv 原子替换：避免升级时覆盖正在运行的二进制触发 ETXTBSY
tmp_dest="$INSTALL_DIR/atom.new.$$"
if ! install -m 0755 "$temp_dir/$ASSET" "$tmp_dest"; then
    rm -f "$tmp_dest"
    echo "atom: 写入失败: $INSTALL_DIR/atom" >&2
    exit 1
fi
mv -f "$tmp_dest" "$INSTALL_DIR/atom"
echo "atom: 已安装到 $INSTALL_DIR/atom（版本 ${TARGET_VERSION}）"

case ":$PATH:" in
    *":$INSTALL_DIR:"*) ;;
    *) echo "atom: 请将 $INSTALL_DIR 加入 PATH" ;;
esac

"$INSTALL_DIR/atom" --version
