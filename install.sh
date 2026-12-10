#!/bin/sh
set -eu

REPO="NetForgeCN/tools"
ASSET="gengxin-linux-x86_64"
BASE="https://github.com/${REPO}/releases/latest/download"

case "$(uname -s):$(uname -m)" in
    Linux:x86_64 | Linux:amd64) ;;
    *)
        echo "gengxin: 仅支持 Linux x86_64，当前系统为 $(uname -s) $(uname -m)" >&2
        exit 1
        ;;
esac

for command in curl mktemp install; do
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

temp_dir=$(mktemp -d)
trap 'rm -rf "$temp_dir"' EXIT HUP INT TERM

echo "gengxin: 下载 ${ASSET} ..."
curl -fL --retry 3 --proto '=https' --tlsv1.2 \
    "$BASE/$ASSET" -o "$temp_dir/$ASSET"

echo "gengxin: 下载 SHA256 校验文件 ..."
curl -fL --retry 3 --proto '=https' --tlsv1.2 \
    "$BASE/$ASSET.sha256" -o "$temp_dir/$ASSET.sha256"

expected=$(awk '{print $1}' "$temp_dir/$ASSET.sha256")
actual=$(sha256_of "$temp_dir/$ASSET")
if [ "$expected" != "$actual" ]; then
    echo "gengxin: SHA256 校验失败" >&2
    echo "  期望: $expected" >&2
    echo "  实际: $actual" >&2
    exit 1
fi
echo "gengxin: SHA256 校验通过"

if [ "$(id -u)" -eq 0 ] || [ -w /usr/local/bin ]; then
    install_dir=/usr/local/bin
else
    install_dir="$HOME/.local/bin"
    mkdir -p "$install_dir"
fi

install -m 0755 "$temp_dir/$ASSET" "$install_dir/gengxin"
echo "gengxin: 已安装到 $install_dir/gengxin"

case ":$PATH:" in
    *":$install_dir:"*) ;;
    *)
        echo "gengxin: 请将 $install_dir 加入 PATH，例如："
        echo "  echo 'export PATH=\"$install_dir:\$PATH\"' >> ~/.bashrc && source ~/.bashrc"
        ;;
esac

echo "gengxin: 安装位置不决定运行权限；请用普通用户执行 gengxin，不要使用 sudo gengxin"

"$install_dir/gengxin" --version
