#!/bin/sh
set -eu

ASSUME_YES=0
FORCE=0

usage() {
    echo "用法: uninstall.sh [选项]"
    echo
    echo "  -y, --yes    不逐个确认"
    echo "      --force  即使版本识别失败也移走"
    echo "  -h, --help   显示帮助"
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        -y | --yes) ASSUME_YES=1; shift ;;
        --force) FORCE=1; shift ;;
        -h | --help) usage; exit 0 ;;
        *) echo "uninstall.sh: 未知参数: $1" >&2; usage >&2; exit 1 ;;
    esac
done

read_answer() {
    answer=""
    if [ -r /dev/tty ] && [ -w /dev/tty ]; then
        IFS= read -r answer < /dev/tty || answer=""
    else
        IFS= read -r answer || answer=""
    fi
}

target=""
for candidate in /usr/local/bin/atom "$HOME/.local/bin/atom"; do
    if [ -e "$candidate" ] || [ -L "$candidate" ]; then
        target="$candidate"
        break
    fi
done

if [ -z "$target" ]; then
    echo "uninstall.sh: 未发现已安装的 atom"
    exit 0
fi

version=$("$target" --version 2>/dev/null | head -n 1 || true)
case "$version" in
    atom\ [0-9]*.[0-9]*.[0-9]*) echo "发现: $target ($version)" ;;
    *)
        echo "发现: $target"
        echo "警告: 无法确认这是 atom（版本输出: ${version:-无}）"
        if [ "$FORCE" -ne 1 ]; then
            echo "已跳过。如确需移走，请加 --force"
            exit 0
        fi
        ;;
esac

if [ "$ASSUME_YES" -ne 1 ]; then
    printf '确认先恢复网络配置并移走 atom? [y/N] '
    read_answer
    case "$answer" in
        y | Y) ;;
        *) echo "已跳过"; exit 0 ;;
    esac
fi

echo "atom: 先执行 restore 恢复网络配置 ..."
if ! "$target" restore; then
    echo "atom: restore 未成功（可能 DNS 已被外部修改），尝试 --force" >&2
    "$target" restore --force || {
        echo "atom: 恢复失败，已中止卸载，请人工检查" >&2
        exit 1
    }
fi

user_home="$HOME"
if [ -n "${SUDO_USER:-}" ] && [ "$SUDO_USER" != "root" ]; then
    resolved_home=$(dscl . -read "/Users/$SUDO_USER" NFSHomeDirectory 2>/dev/null | awk '{print $2}' || true)
    if [ -n "$resolved_home" ]; then
        user_home="$resolved_home"
    fi
fi

backup_dir="$user_home/.atom-uninstall-backup/$(date +%Y%m%d-%H%M%S)"
mkdir -p "$backup_dir"
name=$(basename "$target")
mv "$target" "$backup_dir/$name"
echo "atom: 已移到备份: $backup_dir/$name"
