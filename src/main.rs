use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

const BUILD_SCRIPT: &str = "scripts/build.sh";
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

fn print_usage() {
    println!("用法: gengxin [选项]");
    println!();
    println!("无参数时执行 OpenWrt 更新构建：");
    println!("  cd ~/buddycompile && git pull");
    println!("  sh scripts/build.sh --update ../openwrt 8");
    println!("然后检查并列出 ~/openwrt/bin/targets/x86/64 的内容。");
    println!();
    println!("选项:");
    println!("  -h, --help     显示帮助");
    println!("  -V, --version  显示版本");
}

fn run() -> ExitCode {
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
    match fs::read_dir(&output_dir) {
        Ok(entries) => {
            let mut names: Vec<String> = entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();

            if names.is_empty() {
                println!("gengxin: 输出目录为空");
            } else {
                println!("gengxin: 输出目录内容:");
                for name in names {
                    println!("  {name}");
                }
            }
        }
        Err(error) => return fail(format!("无法读取输出目录: {error}")),
    }

    println!("gengxin: 完成");
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let first = args.next();

    match first.as_ref().and_then(|arg| arg.to_str()) {
        None => run(),
        Some("--help") | Some("-h") => {
            print_usage();
            ExitCode::SUCCESS
        }
        Some("--version") | Some("-V") => {
            println!("gengxin {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("gengxin: 未知参数: {other}");
            print_usage();
            ExitCode::FAILURE
        }
    }
}
