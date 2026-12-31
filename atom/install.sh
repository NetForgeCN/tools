#!/bin/sh
set -eu

REPO="NetForgeCN/tools"
API="https://api.github.com/repos/${REPO}/releases?per_page=100"
INSTALL_DIR=""
PIN_TAG=""
FORCE=0

usage() {
    echo "用法: install.sh [选项]"
    echo
    echo "  首次执行本脚本即安装，再次执行即更新到最新 Release。"
    echo
    echo "  --tag TAG       指定 release tag（默认取最新 atom-v*）"
    echo "  --dir DIR       安装目录（默认沿用已安装位置，否则 /usr/local/bin）"
    echo "  --force         允许覆盖 PATH 中已有的同名 atom 命令"
    echo "  -h, --help      显示帮助"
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

curl -fL --retry 3 --proto '=https' --tlsv1.2 "$BASE/$ASSET" -o "$temp_dir/$ASSET"
curl -fL --retry 3 --proto '=https' --tlsv1.2 "$BASE/$ASSET.sha256" -o "$temp_dir/$ASSET.sha256"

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
install -m 0755 "$temp_dir/$ASSET" "$INSTALL_DIR/atom"
echo "atom: 已安装到 $INSTALL_DIR/atom（版本 ${TARGET_VERSION}）"

case ":$PATH:" in
    *":$INSTALL_DIR:"*) ;;
    *) echo "atom: 请将 $INSTALL_DIR 加入 PATH" ;;
esac

"$INSTALL_DIR/atom" --version
