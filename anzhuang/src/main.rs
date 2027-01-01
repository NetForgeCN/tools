#[path = "../../common/update.rs"]
mod update;

use std::collections::HashMap;
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

const UPDATER: update::Updater = update::Updater {
    program: "anzhuang",
    tag_prefix: "gengxin-v",
    current_version: env!("CARGO_PKG_VERSION"),
    suite: true,
};

const KIT_NAME: &str = "buddycompile";
const KIT_URL: &str = "https://github.com/NetForgeCN/buddycompile.git";
const USER_CONFIG: &str = "configs/user.config";
const BUILD_SCRIPT: &str = "scripts/build.sh";
const CHECK_CONFIG_SCRIPT: &str = "scripts/check-config.sh";
const OPENWRT_DIR: &str = "openwrt";
const OUTPUT_DIR: &str = "openwrt/bin/targets/x86/64";
const MAIN_IMAGE: &str = "openwrt-x86-64-generic-squashfs-combined-efi.img.gz";

fn fail(message: impl AsRef<str>) -> ExitCode {
    eprintln!("anzhuang: {}", message.as_ref());
    ExitCode::FAILURE
}

fn parse_os_release(content: &str) -> HashMap<&str, &str> {
    content
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let (key, value) = line.split_once('=')?;
            Some((
                key.trim(),
                value
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'')
                    .trim(),
            ))
        })
        .collect()
}

fn is_ubuntu_26(os: &HashMap<&str, &str>) -> bool {
    let ubuntu = os
        .get("ID")
        .map(|v| v.eq_ignore_ascii_case("ubuntu"))
        .unwrap_or(false);
    let series_26 = os
        .get("VERSION_ID")
        .map(|v| *v == "26" || v.starts_with("26."))
        .unwrap_or(false);
    ubuntu && series_26
}

fn os_check_error(pretty: &str, id: &str, version: &str) -> String {
    format!(
        "系统检查未通过：当前系统为 \"{pretty}\" (ID={id}, VERSION_ID={version})\n\
         anzhuang: 本程序只支持 Ubuntu 26 系列（例如 Ubuntu 26.04 LTS x86_64）。\n\
         anzhuang: 原因：宿主编译依赖清单（bzip2 g++ gawk gcc git glibc-source\n\
         anzhuang:       libncurses-dev make unzip ccache）与 apt 包名、glibc /\n\
         anzhuang:       ncurses / 内核头文件版本只在 Ubuntu 26 系列上验证过；\n\
         anzhuang:       在其它发行版或版本上可能出现依赖缺失、工具链不兼容或\n\
         anzhuang:       OpenWrt 编译失败，因此本程序主动拒绝执行。\n\
         anzhuang: 请在 Ubuntu 26.x x86_64 编译机上运行；其它系统请按\n\
         anzhuang:       buddycompile/scripts/01-env.sh 手工准备依赖。"
    )
}

fn check_os() -> Result<(), String> {
    let content = match fs::read_to_string("/etc/os-release") {
        Ok(content) => content,
        Err(_) => return Err(os_check_error("无法识别（无 /etc/os-release）", "未知", "未知")),
    };
    let os = parse_os_release(&content);
    if is_ubuntu_26(&os) {
        println!(
            "anzhuang: 系统检查通过: {} (VERSION_ID={})",
            os.get("PRETTY_NAME").copied().unwrap_or("Ubuntu 26"),
            os.get("VERSION_ID").copied().unwrap_or("26")
        );
        return Ok(());
    }

    Err(os_check_error(
        os.get("PRETTY_NAME").copied().unwrap_or("未知系统"),
        os.get("ID").copied().unwrap_or("未知"),
        os.get("VERSION_ID").copied().unwrap_or("未知"),
    ))
}

fn check_openwrt_absent(home: &Path) -> Result<(), String> {
    let owrt = home.join(OPENWRT_DIR);
    match fs::symlink_metadata(&owrt) {
        Ok(meta) => {
            let kind = if meta.is_dir() {
                "目录"
            } else if meta.file_type().is_symlink() {
                "符号链接"
            } else {
                "文件"
            };
            let path = owrt.display();
            Err(format!(
                "前置检查未通过：OpenWrt 源码树已存在（{kind}）: {path}\n\
                 anzhuang: anzhuang 要求 {path} 不存在：它会按 buddycompile/pins/openwrt.mk\n\
                 anzhuang: 固定的 OpenWrt tag/commit 全新 clone，并与包注入、feeds 状态\n\
                 anzhuang: 严格绑定；残留的旧树、旧 .config 或漂移的 HEAD 会导致固定\n\
                 anzhuang: 版本校验失败，或产出与预期不一致的固件。\n\
                 anzhuang: 请手工确认该目录可丢弃后，先删除（或移走备份）再重新执行：\n\
                 anzhuang:   mv \"{path}\" \"{path}.bak\"    # 如需保留原配置\n\
                 anzhuang:   rm -rf \"{path}\""
            ))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            println!("anzhuang: 前置检查通过: {} 不存在", owrt.display());
            Ok(())
        }
        Err(error) => Err(format!("无法检查 {}: {error}", owrt.display())),
    }
}

fn find_in_path(program: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(program);
        if let Ok(meta) = fs::metadata(&candidate) {
            if meta.is_file() && meta.permissions().mode() & 0o111 != 0 {
                return Some(candidate);
            }
        }
    }
    None
}

fn check_commands() -> Result<(), String> {
    for program in ["git", "sh"] {
        if find_in_path(program).is_none() {
            return Err(format!("缺少必要命令: {program}"));
        }
    }
    println!("anzhuang: 前置检查通过: git、sh 均可用");
    Ok(())
}

fn check_resources(home: &Path) {
    if let Ok(content) = fs::read_to_string("/proc/meminfo") {
        if let Some(line) = content.lines().find(|l| l.starts_with("MemTotal:")) {
            let kb: u64 = line
                .split_whitespace()
                .nth(1)
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            let gb = kb / 1024 / 1024;
            if kb > 0 && gb < 16 {
                eprintln!("anzhuang: 提示: 当前内存约 {gb} GB，OpenWrt 全量编译建议至少 16 GB");
            }
        }
    }
    let _ = Command::new("df")
        .arg("-Ph")
        .arg(home)
        .status();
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

fn run_capture_in_dir(program: &str, args: &[&str], dir: &Path) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("无法启动 {program}: {error}"))?;

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(format!(
            "{program} 执行失败，退出码: {}",
            output
                .status
                .code()
                .map(|code| code.to_string())
                .unwrap_or_else(|| "未知".to_string())
        ))
    }
}

fn print_usage() {
    println!("用法: anzhuang [命令/选项]");
    println!();
    println!("在 Ubuntu 26 系列 x86_64 上从零一键安装 OpenWrt 编译环境并编译固件：");
    println!("  安装宿主依赖 → 拉取 buddycompile → 校验并使用 configs/user.config");
    println!("  → 拉取固定版本 OpenWrt 源码 → 注入包 → 编译整个固件");
    println!();
    println!("命令:");
    println!("  update         升级整套工具（anzhuang / gengxin / gengxin-sh）到最新 Release");
    println!();
    println!("选项:");
    println!("  -u, --update   等价于 update");
    println!("  --check-update 只检查是否有新版本，不下载不安装");
    println!("  --jobs N       编译并行数（默认 8）");
    println!("  --dry-run      只做前置检查并打印将要执行的命令，不改动系统");
    println!("  -h, --help     显示帮助");
    println!("  -V, --version  显示版本");
    println!();
    println!("前置条件:");
    println!("  1. 系统必须是 Ubuntu 26 系列（如 26.04）x86_64；依赖清单仅针对该系统验证");
    println!("  2. ~/openwrt 必须不存在；已存在时请先手工删除或移走后再执行");
    println!();
    println!("日常更新已编译好的固件请使用 gengxin，而不是 anzhuang。");
}

fn build_step_list(jobs: u32) -> Vec<Vec<String>> {
    vec![
        vec!["git".into(), "clone".into(), KIT_URL.into(), KIT_NAME.into()],
        vec!["sh".into(), BUILD_SCRIPT.into(), "--stage".into(), "env".into()],
        vec![
            "sh".into(),
            CHECK_CONFIG_SCRIPT.into(),
            USER_CONFIG.into(),
        ],
        vec![
            "sh".into(),
            BUILD_SCRIPT.into(),
            "--stage".into(),
            "sources".into(),
            "../openwrt".into(),
        ],
        vec![
            "sh".into(),
            BUILD_SCRIPT.into(),
            "--stage".into(),
            "config".into(),
            "../openwrt".into(),
            "from".into(),
            USER_CONFIG.into(),
        ],
        vec![
            "sh".into(),
            BUILD_SCRIPT.into(),
            "--stage".into(),
            "build".into(),
            "../openwrt".into(),
            jobs.to_string(),
        ],
    ]
}

fn print_plan(steps: &[Vec<String>], kit: &Path) {
    println!("anzhuang: 构建目录: {}", kit.display());
    println!("anzhuang: 配置文件: {}（固定使用 buddycompile 自带配置）", USER_CONFIG);
    println!("anzhuang: 计划执行（~/buddycompile 已存在时第一步改为 git pull --ff-only）:");
    for (index, step) in steps.iter().enumerate() {
        println!("anzhuang:   {}. {}", index + 1, step.join(" "));
    }
}

fn anzhuang(jobs: u32, dry_run: bool) -> ExitCode {
    let Some(home) = home_dir() else {
        return fail("环境变量 HOME 未设置，无法定位 ~ 目录");
    };

    if let Err(error) = check_os() {
        return fail(error);
    }
    if let Err(error) = check_openwrt_absent(&home) {
        return fail(error);
    }
    if let Err(error) = check_commands() {
        return fail(error);
    }
    check_resources(&home);

    let kit = home.join(KIT_NAME);
    let steps = build_step_list(jobs);
    print_plan(&steps, &kit);

    if dry_run {
        println!("anzhuang: --dry-run：以上仅为推演，未改动系统");
        return ExitCode::SUCCESS;
    }

    // 1. 拉取 buddycompile（已存在则只做快进更新）
    if kit.is_dir() {
        println!("anzhuang: 1/6 更新 buddycompile: git pull --ff-only");
        if let Err(error) = run_in_dir("git", &["pull", "--ff-only"], &kit) {
            return fail(error);
        }
    } else {
        println!("anzhuang: 1/6 拉取 buddycompile: git clone {}", KIT_URL);
        if let Err(error) = run_in_dir(
            "git",
            &["clone", KIT_URL, &kit.to_string_lossy()],
            &home,
        ) {
            return fail(error);
        }
    }

    // 2. 安装宿主编译依赖（01-env.sh 幂等，缺什么补什么，自行处理 sudo）
    println!("anzhuang: 2/6 安装宿主编译依赖: sh {} --stage env", BUILD_SCRIPT);
    if let Err(error) = run_in_dir("sh", &[BUILD_SCRIPT, "--stage", "env"], &kit) {
        return fail(error);
    }

    // 3. 校验 buddycompile 自带的 configs/user.config
    println!("anzhuang: 3/6 校验配置: sh {} {}", CHECK_CONFIG_SCRIPT, USER_CONFIG);
    let check = match run_capture_in_dir("sh", &[CHECK_CONFIG_SCRIPT, USER_CONFIG], &kit) {
        Ok(output) => output,
        Err(error) => return fail(error),
    };
    print!("{check}");
    if !check.lines().any(|line| line.trim() == "has_config=true") {
        return fail(format!(
            "buddycompile 的 {USER_CONFIG} 不可用，已终止（详见上方信息）"
        ));
    }

    // 4. 拉取固定版本 OpenWrt 源码 + feeds + 注入全部包
    println!(
        "anzhuang: 4/6 拉取固定版本源码并注入包: sh {} --stage sources ../openwrt",
        BUILD_SCRIPT
    );
    if let Err(error) = run_in_dir(
        "sh",
        &[BUILD_SCRIPT, "--stage", "sources", "../openwrt"],
        &kit,
    ) {
        return fail(error);
    }

    // 5. 用 configs/user.config 生成 .config 并补齐依赖
    println!(
        "anzhuang: 5/6 应用 {} : sh {} --stage config ../openwrt from {}",
        USER_CONFIG, BUILD_SCRIPT, USER_CONFIG
    );
    if let Err(error) = run_in_dir(
        "sh",
        &[
            BUILD_SCRIPT,
            "--stage",
            "config",
            "../openwrt",
            "from",
            USER_CONFIG,
        ],
        &kit,
    ) {
        return fail(error);
    }

    // 6. 下载源码并编译整个固件
    println!(
        "anzhuang: 6/6 编译固件: sh {} --stage build ../openwrt {}",
        BUILD_SCRIPT, jobs
    );
    if let Err(error) = run_in_dir(
        "sh",
        &[
            BUILD_SCRIPT,
            "--stage",
            "build",
            "../openwrt",
            &jobs.to_string(),
        ],
        &kit,
    ) {
        return fail(error);
    }

    let output_dir = home.join(OUTPUT_DIR);
    if !output_dir.is_dir() {
        return fail(format!("输出目录不存在: {}", output_dir.display()));
    }
    let image = output_dir.join(MAIN_IMAGE);
    if !image.is_file() {
        return fail(format!("未找到主镜像: {}", image.display()));
    }

    println!("anzhuang: 输出目录: {}", output_dir.display());
    println!("anzhuang: 主镜像: {}", image.display());
    println!(
        "anzhuang: 可在 {} 中运行 `sha256sum -c sha256sums` 校验产物",
        output_dir.display()
    );
    println!("anzhuang: 完成");
    ExitCode::SUCCESS
}

fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME").map(PathBuf::from)
}

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let mut jobs: u32 = 8;
    let mut dry_run = false;
    let mut update_mode = false;
    let mut check_only = false;

    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-h") | Some("--help") => {
                print_usage();
                return ExitCode::SUCCESS;
            }
            Some("-V") | Some("--version") => {
                println!("anzhuang {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            Some("update") | Some("-u") | Some("--update") => update_mode = true,
            Some("--check-update") => check_only = true,
            Some("--dry-run") => dry_run = true,
            Some("--jobs") => {
                let Some(value) = args.next() else {
                    return fail("--jobs 需要一个参数");
                };
                let Some(text) = value.to_str() else {
                    return fail("--jobs 参数无效");
                };
                match text.parse::<u32>() {
                    Ok(n) if n >= 1 && n <= 128 => jobs = n,
                    _ => return fail(format!("--jobs 参数无效（需为 1-128 的整数）: {text}")),
                }
            }
            Some(other) => return fail(format!("未知参数: {other}")),
            None => return fail("参数无效"),
        }
    }

    if update_mode || check_only {
        return if check_only {
            update::check(&UPDATER)
        } else {
            update::run(&UPDATER)
        };
    }

    anzhuang(jobs, dry_run)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_os_release() {
        let content = "NAME=\"Ubuntu\"\nID=ubuntu\nVERSION_ID=\"26.04\"\nPRETTY_NAME=\"Ubuntu 26.04.1 LTS\"\n";
        let os = parse_os_release(content);
        assert_eq!(os.get("ID"), Some(&"ubuntu"));
        assert_eq!(os.get("VERSION_ID"), Some(&"26.04"));
        assert_eq!(os.get("PRETTY_NAME"), Some(&"Ubuntu 26.04.1 LTS"));
        assert!(is_ubuntu_26(&os));
    }

    #[test]
    fn rejects_non_ubuntu_26() {
        let cases = [
            "ID=ubuntu\nVERSION_ID=\"24.04\"\n",
            "ID=debian\nVERSION_ID=\"13\"\n",
            "ID=ubuntu\n",
            "ID=ubuntu\nVERSION_ID=\"27.04\"\n",
            "ID_LIKE=ubuntu\nVERSION_ID=\"26.04\"\n",
        ];
        for content in cases {
            let os = parse_os_release(content);
            assert!(!is_ubuntu_26(&os), "should reject: {content}");
        }
    }

    #[test]
    fn accepts_ubuntu_26_series() {
        for version in ["26", "26.04", "26.10", "26.04.1"] {
            let content = format!("ID=ubuntu\nVERSION_ID=\"{version}\"\n");
            let os = parse_os_release(content.as_str());
            assert!(is_ubuntu_26(&os), "should accept: {version}");
        }
    }

    #[test]
    fn openwrt_absent_check_detects_existing_tree() {
        let home = env::temp_dir().join(format!("anzhuang-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        assert!(check_openwrt_absent(&home).is_ok());

        fs::create_dir_all(home.join(OPENWRT_DIR)).unwrap();
        let error = check_openwrt_absent(&home).unwrap_err();
        assert!(error.contains("rm -rf"));
        assert!(error.contains("目录"));

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn plan_uses_user_config_and_jobs() {
        let steps = build_step_list(12);
        assert_eq!(steps.len(), 6);
        assert!(steps[2].contains(&USER_CONFIG.to_string()));
        assert!(steps[4].contains(&USER_CONFIG.to_string()));
        assert_eq!(steps[5].last().unwrap(), "12");
    }
}
