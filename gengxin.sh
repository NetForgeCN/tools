#!/bin/sh
set -eu

VERSION="0.1.2"
BUILD_SCRIPT="scripts/build.sh"
SYNC_SCRIPT="scripts/sync.sh"
OUTPUT_DIR="openwrt/bin/targets/x86/64"

fail() {
    echo "gengxin: $*" >&2
    exit 1
}

usage() {
    echo "用法: gengxin-sh [命令]"
    echo
    echo "命令（省略时默认为 build）:"
    echo "  build        同步 + 编译，然后列出输出目录"
    echo "  sync         只同步源码树，不编译"
    echo
    echo "选项:"
    echo "  -h, --help     显示帮助"
    echo "  -V, --version  显示版本"
}

ensure_home() {
    home_dir=${HOME:-}
    [ -n "$home_dir" ] || fail "环境变量 HOME 未设置，无法定位 ~ 目录"

    build_dir="$home_dir/buddycompile"
    [ -d "$build_dir" ] || fail "目录不存在: $build_dir"
}

sync_tree() {
    ensure_home
    [ -f "$build_dir/$SYNC_SCRIPT" ] || fail "找不到同步脚本: $build_dir/$SYNC_SCRIPT"
    echo "gengxin: 执行: sh $SYNC_SCRIPT ../openwrt（拉取本库 + 注入包 + 刷新菜单）"
    cd "$build_dir"
    sh "$SYNC_SCRIPT" ../openwrt
}

build() {
    ensure_home
    echo "gengxin: 构建目录: $build_dir"
    echo "gengxin: 执行: git pull"
    cd "$build_dir"
    git pull

    [ -f "$BUILD_SCRIPT" ] || fail "找不到构建脚本: $build_dir/$BUILD_SCRIPT"

    echo "gengxin: 执行: sh $BUILD_SCRIPT --update ../openwrt 8"
    sh "$BUILD_SCRIPT" --update ../openwrt 8

    output_dir="$home_dir/$OUTPUT_DIR"
    [ -d "$output_dir" ] || fail "输出目录不存在: $output_dir"
    echo "gengxin: 输出目录: $output_dir"

    entries=$(ls -A "$output_dir" | sort)
    if [ -z "$entries" ]; then
        echo "gengxin: 输出目录为空"
    else
        echo "gengxin: 输出目录内容:"
        printf '%s\n' "$entries" | sed 's/^/  /'
    fi

    echo "gengxin: 完成"
}

case "${1:-build}" in
    build) build ;;
    sync)
        sync_tree
        echo "gengxin: 同步完成（未编译）"
        ;;
    --help | -h) usage ;;
    --version | -V) echo "gengxin $VERSION" ;;
    *) fail "未知参数: $1" ;;
esac
