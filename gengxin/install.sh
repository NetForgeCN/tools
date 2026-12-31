#!/bin/sh
set -eu

REPO="NetForgeCN/tools"
API="https://api.github.com/repos/${REPO}/releases?per_page=100"
GENGXIN_ASSET="gengxin-linux-x86_64"
SHELL_ASSET="gengxin-sh"
ANZHUANG_ASSET="anzhuang-linux-x86_64"
APP_MODE="all"
MODE="both"
PIN_TAG=""
INSTALL_DIR=""

usage() {
    echo "用法: install.sh [选项]"
    echo
    echo "  一次安装/更新两个应用：gengxin（含 gengxin-sh）与 anzhuang。"
    echo "  首次执行本脚本即安装，再次执行即更新到最新 Release。"
    echo
    echo "  --gengxin-only  只安装 gengxin 应用（含 gengxin-sh）"
    echo "  --anzhuang-only 只安装 anzhuang（仅 Linux x86_64）"
    echo "  --shell-only    只安装 shell 版 gengxin-sh"
    echo "  --rust-only     只安装 Rust 版 gengxin"
    echo "  --tag TAG       指定 release tag（默认取最新 gengxin-v*）"
    echo "  --dir DIR       安装目录（默认沿用已安装位置，否则 /usr/local/bin 或 ~/.local/bin）"
    echo "  -h, --help      显示帮助"
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --gengxin-only) APP_MODE="gengxin"; shift ;;
        --anzhuang-only) APP_MODE="anzhuang"; shift ;;
        --shell-only) APP_MODE="gengxin"; MODE="shell"; shift ;;
        --rust-only) APP_MODE="gengxin"; MODE="rust"; shift ;;
        --tag)
            if [ "$#" -lt 2 ]; then
                echo "gengxin: --tag 需要一个参数" >&2
                exit 1
            fi
            PIN_TAG="$2"
            shift 2
            ;;
        --dir)
            if [ "$#" -lt 2 ]; then
                echo "gengxin: --dir 需要一个参数" >&2
                exit 1
            fi
            INSTALL_DIR="$2"
            shift 2
            ;;
        -h | --help)
            usage
            exit 0
            ;;
        *)
            echo "gengxin: 未知参数: $1" >&2
            usage >&2
            exit 1
            ;;
    esac
done

for command in curl mktemp install awk sed; do
    if ! command -v "$command" >/dev/null 2>&1; then
        echo "gengxin: 缺少必要命令: $command" >&2
        exit 1
    fi
done

sha256_of() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | awk '{print $1}'
    else
        echo "gengxin: 缺少 sha256sum 或 shasum，无法校验下载文件" >&2
        exit 1
    fi
}

version_from_tag() {
    printf '%s\n' "$1" | sed 's/^gengxin-v//; s/^v//'
}

version_from_bin() {
    bin=$1
    name=$2
    [ -x "$bin" ] || return 0
    "$bin" --version 2>/dev/null | sed -n "s/.*${name} \([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\).*/\1/p" | head -n 1 || true
}

installed_dir() {
    name=$1
    label=$2
    path=$(command -v "$name" 2>/dev/null || true)
    if [ -z "$path" ] || [ ! -x "$path" ]; then
        return 0
    fi
    ver=$(version_from_bin "$path" "$label")
    if [ -z "$ver" ]; then
        return 0
    fi
    case "$path" in
        */*) printf '%s\n' "${path%/*}" ;;
    esac
}

resolve_latest_tag() {
    prefix=$1
    if [ -n "$PIN_TAG" ]; then
        printf '%s\n' "$PIN_TAG"
        return
    fi

    json=$(curl -fsSL --retry 3 --proto '=https' --tlsv1.2 "$API") || {
        echo "gengxin: 无法查询最新 release" >&2
        exit 1
    }
    # GitHub Releases 接口顺序不保证按时间，按语义化版本取最大值
    tag=$(printf '%s\n' "$json" | awk -v p="$prefix" '
        /"tag_name":/ {
            sub(/.*"tag_name"[[:space:]]*:[[:space:]]*"/, "")
            sub(/".*/, "")
            if (index($0, p) == 1) {
                ver = substr($0, length(p) + 1)
                if (ver ~ /^[0-9]+\.[0-9]+\.[0-9]+$/) {
                    split(ver, a, ".")
                    key = sprintf("%09d.%09d.%09d", a[1], a[2], a[3])
                    if (key > best) { best = key; best_tag = $0 }
                }
            }
        }
        END { if (best_tag != "") print best_tag }')
    if [ -z "$tag" ]; then
        tag=$(printf '%s\n' "$json" | awk '
            /"tag_name":/ {
                sub(/.*"tag_name"[[:space:]]*:[[:space:]]*"/, "")
                sub(/".*/, "")
                if ($0 ~ /^v[0-9]+\.[0-9]+\.[0-9]+$/) {
                    ver = substr($0, 2)
                    split(ver, a, ".")
                    key = sprintf("%09d.%09d.%09d", a[1], a[2], a[3])
                    if (key > best) { best = key; best_tag = $0 }
                }
            }
            END { if (best_tag != "") print best_tag }')
    fi
    if [ -z "$tag" ]; then
        echo "gengxin: 未找到 ${prefix}* 的 release" >&2
        exit 1
    fi
    printf '%s\n' "$tag"
}

TAG=$(resolve_latest_tag "gengxin-v")
TARGET_VERSION=$(version_from_tag "$TAG")
if [ -z "$TARGET_VERSION" ]; then
    echo "gengxin: 无法从 tag ${TAG} 解析版本号" >&2
    exit 1
fi
BASE="https://github.com/${REPO}/releases/download/${TAG}"

IS_X86_LINUX=0
case "$(uname -s):$(uname -m)" in
    Linux:x86_64 | Linux:amd64) IS_X86_LINUX=1 ;;
esac

if [ "$IS_X86_LINUX" -ne 1 ]; then
    if [ "$APP_MODE" = "anzhuang" ] || [ "$MODE" = "rust" ]; then
        echo "gengxin: Rust 版仅提供 Linux x86_64，当前系统不支持" >&2
        exit 1
    fi
    if [ "$APP_MODE" = "all" ]; then
        echo "gengxin: 当前系统不是 Linux x86_64，跳过 gengxin(Rust) 与 anzhuang，只安装 shell 版"
        APP_MODE="gengxin"
        MODE="shell"
    fi
fi

# 安装目录策略：显式 --dir > 沿用 PATH 中已安装的位置 > 默认可写目录
if [ -n "$INSTALL_DIR" ]; then
    install_dir=$INSTALL_DIR
else
    install_dir=""
    for entry in "gengxin:gengxin" "gengxin-sh:gengxin" "anzhuang:anzhuang"; do
        name=${entry%%:*}
        label=${entry##*:}
        candidate=$(installed_dir "$name" "$label")
        if [ -n "$candidate" ]; then
            install_dir=$candidate
            break
        fi
    done
    if [ -z "$install_dir" ]; then
        if [ "$(id -u)" -eq 0 ] || [ -w /usr/local/bin ]; then
            install_dir=/usr/local/bin
        else
            install_dir="$HOME/.local/bin"
        fi
    fi
fi

if ! mkdir -p "$install_dir" 2>/dev/null || [ ! -w "$install_dir" ]; then
    echo "gengxin: 安装目录 ${install_dir} 不可写（当前用户 $(id -un)）" >&2
    echo "gengxin: 可安装到用户目录：" >&2
    echo "gengxin:   curl -fsSL https://raw.githubusercontent.com/NetForgeCN/tools/main/gengxin/install.sh | sh -s -- --dir \"\$HOME/.local/bin\"" >&2
    exit 1
fi

# 显示当前版本、新版本号与本次操作类型
CURRENT_RUST=""
CURRENT_SHELL=""
CURRENT_ANZHUANG=""
if [ -x "$install_dir/gengxin" ]; then
    CURRENT_RUST=$(version_from_bin "$install_dir/gengxin" "gengxin")
fi
if [ -x "$install_dir/gengxin-sh" ]; then
    CURRENT_SHELL=$(version_from_bin "$install_dir/gengxin-sh" "gengxin")
fi
if [ -x "$install_dir/anzhuang" ]; then
    CURRENT_ANZHUANG=$(version_from_bin "$install_dir/anzhuang" "anzhuang")
fi

ACTIONS=""
add_action() {
    name=$1
    cur=$2
    if [ -z "$cur" ]; then
        item="首次安装 ${name}"
    elif [ "$cur" = "$TARGET_VERSION" ]; then
        item="${name} 已是最新 (${cur})"
    else
        item="更新 ${name} (${cur} -> ${TARGET_VERSION})"
    fi
    if [ -n "$ACTIONS" ]; then
        ACTIONS="${ACTIONS}；${item}"
    else
        ACTIONS="$item"
    fi
}

echo "gengxin: 当前版本: gengxin=${CURRENT_RUST:-未安装}, gengxin-sh=${CURRENT_SHELL:-未安装}, anzhuang=${CURRENT_ANZHUANG:-未安装}"
echo "gengxin: 新版本号: ${TARGET_VERSION} (${TAG})"

temp_dir=$(mktemp -d)
trap 'rm -rf "$temp_dir"' EXIT HUP INT TERM

asset_exists() {
    code=$(curl -sS -o /dev/null -w '%{http_code}' -L --retry 2 \
        --proto '=https' --tlsv1.2 "$BASE/$1" || true)
    [ "$code" = "200" ]
}

download_verify() {
    asset=$1
    dest=$2

    echo "gengxin: 下载 ${asset} ..."
    curl -fL --retry 3 --proto '=https' --tlsv1.2 \
        "$BASE/$asset" -o "$temp_dir/$asset"
    curl -fL --retry 3 --proto '=https' --tlsv1.2 \
        "$BASE/$asset.sha256" -o "$temp_dir/$asset.sha256"

    expected=$(awk '{print $1}' "$temp_dir/$asset.sha256")
    actual=$(sha256_of "$temp_dir/$asset")
    if [ "$expected" != "$actual" ]; then
        echo "gengxin: $asset SHA256 校验失败" >&2
        echo "  期望: $expected" >&2
        echo "  实际: $actual" >&2
        exit 1
    fi
    echo "gengxin: $asset SHA256 校验通过"
    install -m 0755 "$temp_dir/$asset" "$dest"
}

INSTALL_GENGXIN_SH=0
INSTALL_GENGXIN_RUST=0
INSTALL_ANZHUANG=0

if [ "$APP_MODE" = "gengxin" ] || [ "$APP_MODE" = "all" ]; then
    if [ "$MODE" = "shell" ] || [ "$MODE" = "both" ]; then INSTALL_GENGXIN_SH=1; fi
    if [ "$MODE" = "rust" ] || [ "$MODE" = "both" ]; then INSTALL_GENGXIN_RUST=1; fi
fi
if [ "$APP_MODE" = "all" ]; then
    if asset_exists "$ANZHUANG_ASSET"; then
        INSTALL_ANZHUANG=1
    elif [ -n "$PIN_TAG" ]; then
        echo "gengxin: 指定的 release ${TAG} 不含 ${ANZHUANG_ASSET}，跳过 anzhuang"
    else
        echo "gengxin: 未找到 ${ANZHUANG_ASSET}，跳过 anzhuang" >&2
    fi
elif [ "$APP_MODE" = "anzhuang" ]; then
    INSTALL_ANZHUANG=1
fi

[ "$INSTALL_GENGXIN_SH" -eq 1 ] && add_action "gengxin-sh" "$CURRENT_SHELL"
[ "$INSTALL_GENGXIN_RUST" -eq 1 ] && add_action "gengxin" "$CURRENT_RUST"
[ "$INSTALL_ANZHUANG" -eq 1 ] && add_action "anzhuang" "$CURRENT_ANZHUANG"
echo "gengxin: 操作: ${ACTIONS}"

if [ "$INSTALL_GENGXIN_SH" -eq 1 ]; then
    download_verify "$SHELL_ASSET" "$install_dir/gengxin-sh"
    echo "gengxin: shell 版已安装到 $install_dir/gengxin-sh（版本 ${TARGET_VERSION}）"
fi

if [ "$INSTALL_GENGXIN_RUST" -eq 1 ]; then
    download_verify "$GENGXIN_ASSET" "$install_dir/gengxin"
    echo "gengxin: Rust 版已安装到 $install_dir/gengxin（版本 ${TARGET_VERSION}）"
fi

if [ "$INSTALL_ANZHUANG" -eq 1 ]; then
    download_verify "$ANZHUANG_ASSET" "$install_dir/anzhuang"
    echo "gengxin: anzhuang 已安装到 $install_dir/anzhuang（版本 ${TARGET_VERSION}）"
fi

case ":$PATH:" in
    *":$install_dir:"*) ;;
    *)
        echo "gengxin: 请将 $install_dir 加入 PATH，例如："
        echo "  echo 'export PATH=\"$install_dir:\$PATH\"' >> ~/.bashrc && source ~/.bashrc"
        ;;
esac

echo "gengxin: 安装位置不决定运行权限；请用普通用户执行，不要使用 sudo"

[ -x "$install_dir/gengxin-sh" ] && "$install_dir/gengxin-sh" --version || true
[ -x "$install_dir/gengxin" ] && "$install_dir/gengxin" --version || true
[ -x "$install_dir/anzhuang" ] && "$install_dir/anzhuang" --version || true
