#!/bin/sh
set -eu

REPO="NetForgeCN/tools"
BASE="https://github.com/${REPO}/releases/latest/download"
RUST_ASSET="gengxin-linux-x86_64"
SHELL_ASSET="gengxin-sh"
MODE="both"

usage() {
    echo "用法: install.sh [选项]"
    echo
    echo "  --shell-only  只安装 shell 版 gengxin-sh"
    echo "  --rust-only   只安装 Rust 版 gengxin"
    echo "  -h, --help    显示帮助"
}

for arg in "$@"; do
    case "$arg" in
        --shell-only) MODE="shell" ;;
        --rust-only) MODE="rust" ;;
        -h | --help)
            usage
            exit 0
            ;;
        *)
            echo "gengxin: 未知参数: $arg" >&2
            usage >&2
            exit 1
            ;;
    esac
done

for command in curl mktemp install awk; do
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

IS_X86_LINUX=0
case "$(uname -s):$(uname -m)" in
    Linux:x86_64 | Linux:amd64) IS_X86_LINUX=1 ;;
esac

if [ "$MODE" = "rust" ] && [ "$IS_X86_LINUX" -ne 1 ]; then
    echo "gengxin: Rust 版仅提供 Linux x86_64，当前系统不支持" >&2
    exit 1
fi

if [ "$MODE" = "both" ] && [ "$IS_X86_LINUX" -ne 1 ]; then
    echo "gengxin: 当前系统不是 Linux x86_64，跳过 Rust 版，只安装 shell 版"
    MODE="shell"
fi

temp_dir=$(mktemp -d)
trap 'rm -rf "$temp_dir"' EXIT HUP INT TERM

if [ "$(id -u)" -eq 0 ] || [ -w /usr/local/bin ]; then
    install_dir=/usr/local/bin
else
    install_dir="$HOME/.local/bin"
    mkdir -p "$install_dir"
fi

if [ "$MODE" = "shell" ] || [ "$MODE" = "both" ]; then
    download_verify "$SHELL_ASSET" "$install_dir/gengxin-sh"
    echo "gengxin: shell 版已安装到 $install_dir/gengxin-sh"
fi

if [ "$MODE" = "rust" ] || [ "$MODE" = "both" ]; then
    download_verify "$RUST_ASSET" "$install_dir/gengxin"
    echo "gengxin: Rust 版已安装到 $install_dir/gengxin"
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
