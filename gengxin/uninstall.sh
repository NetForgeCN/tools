#!/bin/sh
set -eu

ASSUME_YES=0
FORCE=0

print_usage() {
    echo "用法: uninstall.sh [选项]"
    echo
    echo "选项:"
    echo "  -y, --yes    不逐个确认"
    echo "      --force  即使版本识别失败也移走"
    echo "  -h, --help   显示帮助"
}

read_answer() {
    answer=""
    if [ -r /dev/tty ] && [ -w /dev/tty ]; then
        IFS= read -r answer < /dev/tty || answer=""
    else
        IFS= read -r answer || answer=""
    fi
}

for arg in "$@"; do
    case "$arg" in
        -y | --yes) ASSUME_YES=1 ;;
        --force) FORCE=1 ;;
        -h | --help)
            print_usage
            exit 0
            ;;
        *)
            echo "uninstall.sh: 未知参数: $arg" >&2
            print_usage >&2
            exit 1
            ;;
    esac
done

check_target() {
    [ -e "$1" ] || [ -L "$1" ] || return 0
    printf '%s\n' "$1"
}

find_targets() {
    for name in gengxin gengxin-sh anzhuang; do
        check_target "/usr/local/bin/$name"
        check_target "$HOME/.local/bin/$name"
    done

    if [ -n "${SUDO_USER:-}" ] && [ "$SUDO_USER" != "root" ]; then
        user_home=$(getent passwd "$SUDO_USER" 2>/dev/null | cut -d: -f6 || true)
        if [ -n "$user_home" ] && [ "$user_home" != "$HOME" ]; then
            for name in gengxin gengxin-sh anzhuang; do
                check_target "$user_home/.local/bin/$name"
            done
        fi
    fi
}

targets=$(find_targets | sort -u)

if [ -z "$targets" ]; then
    echo "uninstall.sh: 未发现已安装的 gengxin 或 anzhuang"
    exit 0
fi

backup_root="${BACKUP_DIR:-$HOME/.gengxin-uninstall-backup}"
stamp=$(date +%Y%m%d-%H%M%S)
backup_dir="$backup_root/$stamp"
created_backup_dir=0

while IFS= read -r target; do
    echo "发现: $target"

    version=$("$target" --version 2>/dev/null | head -n 1 || true)
    case "$version" in
        gengxin\ * | anzhuang\ *)
            echo "  版本: $version"
            ;;
        *)
            echo "  警告: 无法确认这是 gengxin/anzhuang（版本输出: ${version:-无}）"
            if [ "$FORCE" -ne 1 ]; then
                echo "  已跳过。如确需移走，请加 --force"
                continue
            fi
            ;;
    esac

    case "$target" in
        /usr/local/bin/*)
            if [ ! -w /usr/local/bin ]; then
                echo "  需要 sudo 权限才能移走，请用 sudo 运行本脚本"
                continue
            fi
            ;;
    esac

    if [ "$ASSUME_YES" -ne 1 ]; then
        printf '  确认移走? [y/N] '
        read_answer
        case "$answer" in
            y | Y) ;;
            *)
                echo "  已跳过"
                continue
                ;;
        esac
    fi

    if [ "$created_backup_dir" -eq 0 ]; then
        mkdir -p "$backup_dir"
        created_backup_dir=1
    fi

    name=$(basename "$target")
    mv "$target" "$backup_dir/$name"
    echo "  已移到备份: $backup_dir/$name"
done <<EOF
$targets
EOF

if [ "$created_backup_dir" -eq 1 ]; then
    echo
    echo "清理完成。备份目录: $backup_dir"
    echo "如需恢复:"
    echo "  cp '$backup_dir/gengxin' /usr/local/bin/gengxin"
    echo "  cp '$backup_dir/gengxin-sh' /usr/local/bin/gengxin-sh"
    echo "  cp '$backup_dir/anzhuang' /usr/local/bin/anzhuang"
    echo
    echo "如果你之前手动加过 PATH，请检查 ~/.bashrc / ~/.zshrc / ~/.profile 中的 \$HOME/.local/bin 行。"
else
    echo
    echo "没有文件被移走。"
fi
