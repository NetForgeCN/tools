#[path = "../../common/update.rs"]
mod update;

use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

const UPDATER: update::Updater = update::Updater {
    program: "gengxin",
    tag_prefix: "gengxin-v",
    current_version: env!("CARGO_PKG_VERSION"),
    suite: true,
};

const BUILD_SCRIPT: &str = "scripts/build.sh";
const SYNC_SCRIPT: &str = "scripts/sync.sh";
const OUTPUT_DIR: &str = "openwrt/bin/targets/x86/64";

fn fail(message: impl AsRef<str>) -> ExitCode {
    eprintln!("gengxin: {}", message.as_ref());
    ExitCode::FAILURE
}

fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME").map(PathBuf::from)
}

fn run_in_dir(program: &str, args: &[&str], dir: &Path) -> Result<(), String> {
    let status = Command::new(program)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|error| format!("无法启动 {program}: {error}"))?;

    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "{program} 执行失败，退出码: {}",
            status
                .code()
                .map(|code| code.to_string())
                .unwrap_or_else(|| "未知".to_string())
        ))
    }
}

fn kit_dir(home: &Path) -> Result<PathBuf, String> {
    let build_dir = home.join("buddycompile");
    if !build_dir.is_dir() {
        return Err(format!("目录不存在: {}", build_dir.display()));
    }

    Ok(build_dir)
}

fn sync_tree(build_dir: &Path) -> Result<(), String> {
    let script = build_dir.join(SYNC_SCRIPT);
    if !script.is_file() {
        return Err(format!("找不到同步脚本: {}", script.display()));
    }

    // sync.sh does its own git pull (--ff-only), re-injects package/vendor
    // files into the OpenWrt tree, clears the kconfig menu cache and
    // reconciles .config. No separate pull is needed here.
    println!(
        "gengxin: 执行: sh {} ../openwrt（拉取本库 + 注入包 + 刷新菜单）",
        SYNC_SCRIPT
    );
    run_in_dir("sh", &[SYNC_SCRIPT, "../openwrt"], build_dir)
}

fn print_usage() {
    println!("用法: gengxin [命令] [选项]");
    println!();
    println!("命令（省略时默认为 build）:");
    println!("  build        同步 + 编译：git pull、注入包、规范化 .config、编译，");
    println!("               然后检查 ~/openwrt/bin/targets/x86/64 是否存在");
    println!("  sync         只同步：git pull 本库，重新注入包到 ~/openwrt 并刷新菜单缓存，不编译");
    println!("  update       升级整套工具（gengxin / gengxin-sh / anzhuang）到最新 Release");
    println!();
    println!("选项:");
    println!("  -u, --update  等价于 update");
    println!("  --check-update 只检查是否有新版本，不下载不安装");
    println!("  -h, --help    显示帮助");
    println!("  -V, --version 显示版本");
    println!();
    println!("说明: buddycompile 的包是注入到 ~/openwrt 源码树的。只 git pull buddycompile");
    println!("      不会更新源码树，make menuconfig 仍看不到新包；请先运行 gengxin sync。");
    println!("      update 会验签官方 install.sh 后执行，与首次安装共用同一套签名与校验。");
}

fn build() -> ExitCode {
    let Some(home) = home_dir() else {
        return fail("环境变量 HOME 未设置，无法定位 ~ 目录");
    };

    let build_dir = home.join("buddycompile");
    if !build_dir.is_dir() {
        return fail(format!("目录不存在: {}", build_dir.display()));
    }

    println!("gengxin: 构建目录: {}", build_dir.display());
    println!("gengxin: 执行: git pull");
    if let Err(error) = run_in_dir("git", &["pull"], &build_dir) {
        return fail(error);
    }

    let script = build_dir.join(BUILD_SCRIPT);
    if !script.is_file() {
        return fail(format!("找不到构建脚本: {}", script.display()));
    }

    println!("gengxin: 执行: sh {} --update ../openwrt 8", BUILD_SCRIPT);
    if let Err(error) = run_in_dir(
        "sh",
        &[BUILD_SCRIPT, "--update", "../openwrt", "8"],
        &build_dir,
    ) {
        return fail(error);
    }

    let output_dir = home.join(OUTPUT_DIR);
    if !output_dir.is_dir() {
        return fail(format!("输出目录不存在: {}", output_dir.display()));
    }

    println!("gengxin: 输出目录: {}", output_dir.display());

    println!("gengxin: 完成");
    ExitCode::SUCCESS
}

fn sync_only() -> ExitCode {
    let Some(home) = home_dir() else {
        return fail("环境变量 HOME 未设置，无法定位 ~ 目录");
    };

    let build_dir = match kit_dir(&home) {
        Ok(dir) => dir,
        Err(error) => return fail(error),
    };

    if let Err(error) = sync_tree(&build_dir) {
        return fail(error);
    }

    println!("gengxin: 同步完成（未编译）");
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut action = "build";
    let mut check_only = false;

    for arg in &args {
        match arg.as_str() {
            "build" | "sync" | "update" | "-u" | "--update" | "--check-update" => {
                if arg == "update" || arg == "-u" || arg == "--update" {
                    action = "update";
                } else if arg == "--check-update" {
                    check_only = true;
                    if action == "build" {
                        action = "update";
                    }
                } else {
                    action = arg;
                }
            }
            "--help" | "-h" => {
                print_usage();
                return ExitCode::SUCCESS;
            }
            "--version" | "-V" => {
                println!("gengxin {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("gengxin: 未知参数: {other}");
                print_usage();
                return ExitCode::FAILURE;
            }
        }
    }

    match action {
        "build" => build(),
        "sync" => sync_only(),
        "update" => {
            if check_only {
                update::check(&UPDATER)
            } else {
                update::run(&UPDATER)
            }
        }
        _ => unreachable!(),
    }
}
