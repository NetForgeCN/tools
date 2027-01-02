#[path = "../../common/update.rs"]
mod update;

mod core;
mod sys;

use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode};

use core::*;
use sys as platform;

const STATE_DIR: &str = "/var/db/atom";
const BACKUP_DIR: &str = ".atom-uninstall-backup";
const SAMPLE_DOMAINS: &[&str] = &[
    "www.google.com",
    "www.youtube.com",
    "dns.google",
    "www.cloudflare.com",
];
const VERSION: &str = env!("CARGO_PKG_VERSION");

const UPDATER: update::Updater = update::Updater {
    program: "atom",
    tag_prefix: "atom-v",
    current_version: VERSION,
    suite: false,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Apply,
    Status,
    Restore,
    Uninstall,
    Update,
    Help,
    Version,
}

#[derive(Debug)]
struct Options {
    action: Action,
    target_ip: Option<String>,
    service: Option<String>,
    fakeip_cidr: Option<String>,
    force: bool,
    no_check: bool,
    dry_run: bool,
    check_only: bool,
}

fn state_dir() -> String {
    env::var("ATOM_STATE_DIR").unwrap_or_else(|_| STATE_DIR.to_string())
}

fn state_path() -> String {
    format!("{}/state.json", state_dir())
}

fn dry_run() -> bool {
    env::var("ATOM_DRY_RUN").as_deref() == Ok("1")
}

fn usage() {
    println!("用法: atom [命令] [选项]");
    println!();
    println!("命令（省略时显示状态）:");
    println!("  <IP>             快捷配置，等价于 atom apply <IP>");
    println!("  apply <IP>       自动定位当前网络服务，改 DNS 并添加 FakeIP 路由");
    println!("  status           查看期望状态 vs 实际状态、漂移与连通性");
    println!("  restore          只撤销网络改动，保留程序");
    println!("  uninstall        先 restore，再把二进制移到备份目录");
    println!("  update           升级 atom 到最新 Release");
    println!();
    println!("选项:");
    println!("  -u, --update          等价于 update");
    println!("  --check-update        只检查是否有新版本，不下载不安装");
    println!("  --service <名称>       手动指定网络服务（默认自动定位）");
    println!("  --fakeip-cidr <CIDR>   手动指定 FakeIP 网段（默认从 DNS 探测推导）");
    println!("  --force               允许覆盖外部修改或冲突路由");
    println!("  --no-check            跳过端口可达性探测");
    println!("  --dry-run             只推演并打印将要执行的系统变更，不实际修改");
    println!("  -y, --yes             卸载时跳过交互确认");
    println!("  -h, --help / -V, --version");
}

fn parse_args() -> Result<Options, String> {
    let mut opts = Options {
        action: Action::Status,
        target_ip: None,
        service: None,
        fakeip_cidr: None,
        force: false,
        no_check: false,
        dry_run: false,
        check_only: false,
    };
    let args: Vec<String> = env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "-h" | "--help" => {
                opts.action = Action::Help;
                return Ok(opts);
            }
            "-V" | "--version" => {
                opts.action = Action::Version;
                return Ok(opts);
            }
            "update" | "-u" | "--update" => opts.action = Action::Update,
            "--check-update" => opts.check_only = true,
            "--force" => opts.force = true,
            "--no-check" => opts.no_check = true,
            "--dry-run" => opts.dry_run = true,
            "-y" | "--yes" => {}
            "--service" | "--fakeip-cidr" => {
                if i + 1 >= args.len() {
                    return Err(format!("{arg} 缺少参数"));
                }
                let value = args[i + 1].clone();
                if arg == "--service" {
                    opts.service = Some(value);
                } else {
                    opts.fakeip_cidr = Some(value);
                }
                i += 1;
            }
            "apply" | "status" | "restore" | "uninstall" => {
                opts.action = match arg {
                    "apply" => Action::Apply,
                    "status" => Action::Status,
                    "restore" => Action::Restore,
                    "uninstall" => Action::Uninstall,
                    _ => unreachable!(),
                };
            }
            other if parse_ipv4(other).is_some() => {
                opts.action = Action::Apply;
                opts.target_ip = Some(other.to_string());
            }
            other => return Err(format!("未知参数: {other}")),
        }
        i += 1;
    }
    if opts.action == Action::Apply && opts.target_ip.is_none() {
        return Err("apply 需要目标 IP".into());
    }
    Ok(opts)
}

fn dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".atom-write-test-{}", std::process::id()));
    match fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&probe)
    {
        Ok(file) => {
            drop(file);
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn ensure_root() {
    let uid = Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    if uid.as_deref() == Some("0") {
        return;
    }
    let err = Command::new("sudo")
        .args(env::args_os().skip(1))
        .exec();
    eprintln!("atom: 无法调用 sudo: {err}");
    eprintln!("atom: 请以普通用户运行以自动提权，或手动执行 sudo atom ...");
    std::process::exit(1);
}

fn read_state() -> Option<State> {
    let path = state_path();
    let text = fs::read_to_string(&path).ok()?;
    match State::from_json(&text) {
        Ok(state) => Some(state),
        Err(e) => {
            eprintln!("atom: 状态文件解析失败（{e}），请人工检查 {path}");
            None
        }
    }
}

fn write_state(state: &State) -> Result<(), String> {
    if dry_run() {
        println!("[dry-run] 将写入状态文件 {}", state_path());
        return Ok(());
    }
    let dir = state_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建 {dir}: {e}"))?;
    let tmp = format!("{dir}/.state.json.tmp");
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|e| format!("无法写入状态文件: {e}"))?;
    file.write_all(state.to_json().as_bytes())
        .map_err(|e| format!("无法写入状态文件: {e}"))?;
    fs::rename(&tmp, state_path()).map_err(|e| format!("无法替换状态文件: {e}"))?;
    Ok(())
}

fn remove_state() {
    if dry_run() {
        println!("[dry-run] 将删除状态文件 {}", state_path());
        return;
    }
    let _ = fs::remove_file(state_path());
}

fn resolve_service(explicit: Option<&str>) -> Result<(NetworkService, ServiceInfo, DefaultRoute), String> {
    let dr = platform::default_route()?;
    let all = platform::services()?;
    if let Some(name) = explicit {
        let svc = all
            .iter()
            .find(|s| s.name == name)
            .ok_or_else(|| format!("找不到网络服务: {name}"))?;
        if svc.disabled {
            return Err(format!("网络服务 {} 已禁用", svc.name));
        }
        let info = platform::service_info(&svc.name)?;
        return Ok((svc.clone(), info, dr));
    }

    let mut candidates: Vec<&NetworkService> = all
        .iter()
        .filter(|s| !s.disabled && !s.device.is_empty() && s.device == dr.interface)
        .collect();
    if candidates.is_empty() {
        return Err(format!(
            "找不到与默认网卡 {} 对应的网络服务，请用 --service 指定",
            dr.interface
        ));
    }
    candidates.sort_by_key(|s| s.order);

    let mut matched = Vec::new();
    for svc in &candidates {
        let info = platform::service_info(&svc.name)?;
        if info.ip.is_some() && info.router.as_deref() == Some(dr.gateway.as_str()) {
            matched.push(((*svc).clone(), info));
        }
    }
    if matched.len() == 1 {
        let (svc, info) = matched.remove(0);
        return Ok((svc, info, dr));
    }
    if matched.len() > 1 {
        let names: Vec<String> = matched.iter().map(|(s, _)| s.name.clone()).collect();
        return Err(format!(
            "默认网卡 {} 上有多个活跃服务匹配网关 {}（{}），请用 --service 指定",
            dr.interface,
            dr.gateway,
            names.join(", ")
        ));
    }
    for svc in &candidates {
        let info = platform::service_info(&svc.name)?;
        if info.ip.is_some() {
            println!(
                "atom: 提示: 未能通过网关精确匹配，选用服务 {}（{}）",
                svc.name, dr.interface
            );
            return Ok(((*svc).clone(), info, dr));
        }
    }
    Err(format!(
        "默认网卡 {} 对应的服务均未配置 IPv4，请用 --service 指定",
        dr.interface
    ))
}

fn is_fakeip_ip(ip: [u8; 4]) -> bool {
    KNOWN_FAKEIP_RANGES
        .iter()
        .any(|(cidr, _)| cidr_contains(parse_cidr(cidr).expect("constant CIDR"), ip))
}

fn preflight(
    target: [u8; 4],
    local: [u8; 4],
    mask: Option<[u8; 4]>,
    explicit_cidr: Option<&str>,
    no_check: bool,
) -> Result<(), String> {
    validate_target_ip(target, local, mask)?;
    let target_str = ip_str(target);
    if !no_check {
        if !platform::tcp_probe(&target_str, 53) {
            return Err(format!("目标 {target_str}:53 不可达，请检查 atom 是否运行"));
        }
        if !platform::tcp_probe(&target_str, 7890) {
            return Err(format!(
                "目标 {target_str}:7890 不可达，atom 可能尚未配置可用节点"
            ));
        }
    }
    let answers = platform::query_a(&target_str, "www.google.com")?;
    if answers.is_empty() {
        return Err(format!("目标 {target_str} 未返回 www.google.com 的解析结果"));
    }
    if let Some(cidr_text) = explicit_cidr {
        let cidr = parse_cidr(cidr_text)
            .ok_or_else(|| format!("无效的 --fakeip-cidr: {cidr_text}"))?;
        if !answers.iter().all(|ip| cidr_contains(cidr, *ip)) {
            return Err(format!(
                "目标返回的解析结果 {} 不在指定网段 {} 内",
                answers.iter().map(|ip| ip_str(*ip)).collect::<Vec<_>>().join(", "),
                cidr_text
            ));
        }
    } else if !answers.iter().any(|ip| is_fakeip_ip(*ip)) {
        return Err(format!(
            "目标 {} 未返回 FakeIP（返回 {}），不是 FakeIP 分流网关，拒绝修改 DNS",
            target_str,
            answers.iter().map(|ip| ip_str(*ip)).collect::<Vec<_>>().join(", ")
        ));
    }
    Ok(())
}

fn sample_fakeip(target: &str) -> Vec<[u8; 4]> {
    let mut samples = Vec::new();
    for domain in SAMPLE_DOMAINS {
        if let Ok(answers) = platform::query_a(target, domain) {
            if let Some(ip) = answers.into_iter().find(|ip| is_fakeip_ip(*ip)) {
                if !samples.contains(&ip) {
                    samples.push(ip);
                }
            }
        }
    }
    samples
}

fn rollback(state: &State, remove_route: bool) -> Result<(), String> {
    platform::set_dns(&state.service, &state.original_dns)?;
    platform::flush_dns();
    if remove_route && state.route_added_by_us {
        let _ = platform::delete_route(&state.fakeip_cidr, Some(&state.target_ip));
    }
    remove_state();
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SwitchAction {
    /// 旧服务 DNS 仍指向旧网关，需自动还原为原 DNS
    Restore,
    /// 旧服务 DNS 已是原值，只需清理旧路由与状态
    AlreadyRestored,
    /// 旧服务 DNS 已被外部改动，不覆盖，中止并保留状态文件
    ExternalChange,
}

fn classify_old_service_dns(st: &State, current_dns: &DnsMode) -> SwitchAction {
    let expected = DnsMode::Servers(vec![st.target_ip.clone()]);
    if *current_dns == expected {
        SwitchAction::Restore
    } else if *current_dns == st.original_dns {
        SwitchAction::AlreadyRestored
    } else {
        SwitchAction::ExternalChange
    }
}

fn derive_original_dns(
    current_dns: &DnsMode,
    expected_dns: &DnsMode,
    existing_same_service: Option<&State>,
) -> DnsMode {
    if current_dns == expected_dns {
        println!("atom: 检测到 DNS 已是 {expected_dns}，原 DNS 按 DHCP 自动处理");
        DnsMode::Dhcp
    } else if let Some(st) = existing_same_service {
        if *current_dns == DnsMode::Servers(vec![st.target_ip.clone()]) {
            st.original_dns.clone()
        } else {
            current_dns.clone()
        }
    } else {
        current_dns.clone()
    }
}

fn delete_route_if_ours(st: &State, routes: &[RouteEntry]) {
    if !st.route_added_by_us {
        return;
    }
    if let Some(old_cidr) = parse_cidr(&st.fakeip_cidr) {
        if find_route(routes, old_cidr)
            .map(|r| r.gateway == st.target_ip)
            .unwrap_or(false)
        {
            println!("atom: 删除旧路由 {} → {}", st.fakeip_cidr, st.target_ip);
            let _ = platform::delete_route(&st.fakeip_cidr, Some(&st.target_ip));
        }
    }
}

/// 服务切换时先安全还原旧服务，避免旧 DNS 指向失效网关且 original_dns 随状态覆盖丢失。
/// 成功时已清理旧状态文件；失败时保持状态文件不变，由调用方中止 apply。
fn restore_previous_service(
    st: &State,
    new_service: &str,
    routes: &[RouteEntry],
) -> Result<(), String> {
    println!(
        "atom: 检测到网络服务切换（{} → {}），先处理旧服务 {} 的残留配置",
        st.service, new_service, st.service
    );
    let old_dns = platform::get_dns(&st.service).map_err(|e| {
        format!(
            "无法读取旧服务 {} 的 DNS（{e}），为避免覆盖外部配置或丢失原 DNS，已中止；状态文件保留原 DNS {}",
            st.service, st.original_dns
        )
    })?;
    match classify_old_service_dns(st, &old_dns) {
        SwitchAction::Restore => {
            println!("atom: 恢复旧服务 {} 的 DNS 为 {} ...", st.service, st.original_dns);
            platform::set_dns(&st.service, &st.original_dns).map_err(|e| {
                format!(
                    "恢复旧服务 {} 的 DNS 失败（{e}），已中止且保留状态文件（原 DNS {}），可运行 atom restore --force 重试",
                    st.service, st.original_dns
                )
            })?;
            platform::flush_dns();
            delete_route_if_ours(st, routes);
            remove_state();
            Ok(())
        }
        SwitchAction::AlreadyRestored => {
            println!(
                "atom: 旧服务 {} 的 DNS 已是原值 {}，无需还原",
                st.service, st.original_dns
            );
            delete_route_if_ours(st, routes);
            remove_state();
            Ok(())
        }
        SwitchAction::ExternalChange => Err(format!(
            "旧服务 {} 的 DNS 已被外部改为 {}（不再指向 {}），不自动覆盖；状态文件已保留原 DNS {}。如需继续切换，请先运行 atom restore --force 恢复旧服务，再重新执行 atom apply",
            st.service, old_dns, st.target_ip, st.original_dns
        )),
    }
}

fn apply(opts: &Options) -> Result<(), String> {
    let target_ip_str = opts.target_ip.clone().expect("target IP checked");
    let target = parse_ipv4(&target_ip_str).ok_or_else(|| format!("无效 IPv4: {target_ip_str}"))?;
    let (svc, info, dr) = resolve_service(opts.service.as_deref())?;
    let local_ip = parse_ipv4(
        info.ip
            .as_deref()
            .ok_or_else(|| format!("服务 {} 没有 IPv4 地址", svc.name))?,
    )
    .ok_or_else(|| "本机 IPv4 地址解析失败".to_string())?;
    let mask = info.subnet_mask.as_deref().and_then(parse_ipv4);
    let gateway = parse_ipv4(&dr.gateway).unwrap_or([0, 0, 0, 0]);

    preflight(target, local_ip, mask, opts.fakeip_cidr.as_deref(), opts.no_check)?;

    let current_dns = platform::get_dns(&svc.name)?;
    let current_routes = platform::routes()?;
    let existing = read_state();
    let expected_dns = DnsMode::Servers(vec![target_ip_str.clone()]);

    if let Some(ref st) = existing {
        let route_ok = parse_cidr(&st.fakeip_cidr)
            .and_then(|c| find_route(&current_routes, c))
            .map(|r| r.gateway == st.target_ip)
            .unwrap_or(false);
        if st.target_ip == target_ip_str && st.service == svc.name && current_dns == expected_dns && route_ok {
            println!("atom: 已生效（服务 {}，DNS {}，网段 {}），无需改动", svc.name, target_ip_str, st.fakeip_cidr);
            return Ok(());
        }
    }

    // 服务切换：必须先还原旧服务，再覆盖状态文件，否则旧服务 DNS 残留且原 DNS 永久丢失
    let mut switch_handled = false;
    if let Some(ref st) = existing {
        if st.service != svc.name {
            restore_previous_service(st, &svc.name, &current_routes)?;
            switch_handled = true;
        }
    }

    let original_dns = derive_original_dns(
        &current_dns,
        &expected_dns,
        existing.as_ref().filter(|st| st.service == svc.name),
    );

    let mut state = State {
        version: 1,
        platform: "darwin".into(),
        service: svc.name.clone(),
        interface: dr.interface.clone(),
        original_dns,
        target_ip: target_ip_str.clone(),
        fakeip_cidr: String::new(),
        fakeip_samples: Vec::new(),
        route_added_by_us: false,
        applied_at: platform::current_timestamp(),
    };
    write_state(&state)?;

    if !switch_handled {
        if let Some(ref st) = existing {
            delete_route_if_ours(st, &current_routes);
        }
    }

    println!("atom: 网络服务 {} ({})，原 DNS {}", svc.name, dr.interface, state.original_dns);
    println!("atom: 设置 DNS 为 {target_ip_str} ...");
    if let Err(e) = platform::set_dns(&svc.name, &expected_dns) {
        remove_state();
        return Err(format!("设置 DNS 失败（未留下路由）: {e}"));
    }
    platform::flush_dns();

    let samples = sample_fakeip(&target_ip_str);
    let cidr = match opts.fakeip_cidr.as_deref() {
        Some(text) => {
            let parsed = parse_cidr(text).ok_or_else(|| format!("无效的 --fakeip-cidr: {text}"))?;
            for (label, ip) in [("本机 IP", local_ip), ("默认网关", gateway), ("目标 IP", target)] {
                if cidr_contains(parsed, ip) {
                    let _ = rollback(&state, false);
                    return Err(format!("指定网段 {text} 包含{label}，会导致路由环路，已回滚"));
                }
            }
            text.to_string()
        }
        None => match derive_fakeip_cidr(&samples, local_ip, gateway, target) {
            Ok(c) => c,
            Err(e) => {
                let _ = rollback(&state, false);
                return Err(format!("{e}；已恢复 DNS"));
            }
        },
    };
    state.fakeip_cidr = cidr.clone();
    state.fakeip_samples = samples.iter().map(|ip| ip_str(*ip)).collect();
    write_state(&state)?;
    println!(
        "atom: 探测 FakeIP 样本 {}，推导网段 {}",
        state.fakeip_samples.join(", "),
        cidr
    );

    let routes_now = platform::routes()?;
    if let Some(parsed) = parse_cidr(&cidr) {
        if let Some(entry) = find_route(&routes_now, parsed) {
            if entry.gateway != target_ip_str && !opts.force {
                let _ = rollback(&state, false);
                return Err(format!(
                    "网段 {} 已被 {} 占用，拒绝覆盖（可用 --force）；已恢复 DNS",
                    cidr, entry.gateway
                ));
            }
        }
    }

    println!("atom: 添加静态路由 {} → {target_ip_str} ...", cidr);
    if let Err(e) = platform::add_route(&cidr, &target_ip_str) {
        let _ = rollback(&state, false);
        return Err(format!("添加路由失败，已恢复 DNS: {e}"));
    }
    state.route_added_by_us = true;
    write_state(&state)?;

    println!("atom: 完成。注意 DNS 为持久配置，路由为临时配置；重启或换网后请运行 atom status 并按提示处理。");
    Ok(())
}

fn status(opts: &Options) -> Result<(), String> {
    let resolved = resolve_service(None);
    match &resolved {
        Ok((svc, info, dr)) => println!(
            "atom: 当前网络: {} ({})，本机 IP {}，网关 {}",
            svc.name,
            dr.interface,
            info.ip.as_deref().unwrap_or("无"),
            dr.gateway
        ),
        Err(e) => println!("atom: 当前网络: 无法自动定位（{e}）"),
    }
    let routes = platform::routes().unwrap_or_default();
    let state = read_state();
    match state {
        None => {
            let dns = resolved
                .ok()
                .and_then(|(svc, _, _)| platform::get_dns(&svc.name).ok());
            println!(
                "atom: 状态: 未由 atom 配置（当前 DNS: {}）",
                dns.map(|d| d.to_string()).unwrap_or_else(|| "未知".into())
            );
            println!("atom: 使用: atom <IP>  # 例如 atom 192.0.2.10");
        }
        Some(st) => {
            let current_dns = platform::get_dns(&st.service).unwrap_or_else(|_| DnsMode::Dhcp);
            let dns_ok = current_dns == DnsMode::Servers(vec![st.target_ip.clone()]);
            let route_ok = parse_cidr(&st.fakeip_cidr)
                .and_then(|c| find_route(&routes, c))
                .map(|r| r.gateway == st.target_ip)
                .unwrap_or(false);
            println!(
                "atom: 期望: 服务 {}，DNS {}，FakeIP 网段 {} → {}",
                st.service, st.target_ip, st.fakeip_cidr, st.target_ip
            );
            println!(
                "atom: 实际: DNS {} [{}]，路由 [{}]",
                current_dns,
                if dns_ok { "OK" } else { "不符" },
                if route_ok { "OK" } else { "缺失/不符" }
            );
            println!("atom: 配置时间: {}，原 DNS: {}", st.applied_at, st.original_dns);
            if !dns_ok {
                println!(
                    "atom: 告警: DNS 已被外部修改，请运行 atom restore --force 或重新 atom apply {}",
                    st.target_ip
                );
            } else if !route_ok {
                println!(
                    "atom: 告警: 路由已丢失（常见于重启或网络切换），请运行 atom {} 或 atom restore",
                    st.target_ip
                );
            } else if !opts.no_check {
                let probe =
                    platform::tcp_probe(&st.target_ip, 53) && platform::tcp_probe(&st.target_ip, 7890);
                println!(
                    "atom: 目标 {} 端口探测: {}",
                    st.target_ip,
                    if probe { "正常" } else { "异常" }
                );
            }
        }
    }
    for var in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        if env::var(var).is_ok() {
            println!("atom: 提示: 环境变量 {var} 已设置，可能绕过本机 DNS 或干扰验收（curl 请用 --noproxy '*'）");
        }
    }
    Ok(())
}

fn restore(force: bool) -> Result<(), String> {
    let state = read_state().ok_or_else(|| "未找到状态文件，当前没有由 atom 记录的配置".to_string())?;
    let current_dns = platform::get_dns(&state.service)?;
    let expected = DnsMode::Servers(vec![state.target_ip.clone()]);
    if !force && current_dns != expected {
        return Err(format!(
            "检测到 {} 的 DNS 已被外部修改（当前: {}），如仍需恢复请加 --force",
            state.service, current_dns
        ));
    }
    println!("atom: 先恢复 DNS 为 {} ...", state.original_dns);
    platform::set_dns(&state.service, &state.original_dns)?;
    platform::flush_dns();
    if state.route_added_by_us {
        println!("atom: 再删除路由 {} → {}", state.fakeip_cidr, state.target_ip);
        if platform::delete_route(&state.fakeip_cidr, Some(&state.target_ip)).is_err() {
            let _ = platform::delete_route(&state.fakeip_cidr, None);
        }
    }
    remove_state();
    println!("atom: 已恢复原网络配置");
    Ok(())
}

fn user_home() -> std::path::PathBuf {
    if let Ok(user) = env::var("SUDO_USER") {
        if !user.is_empty() && user != "root" {
            let target = format!("/Users/{user}");
            if let Ok(out) = Command::new("dscl")
                .args([".", "-read", &target, "NFSHomeDirectory"])
                .output()
            {
                if let Some(home) = String::from_utf8_lossy(&out.stdout)
                    .split_whitespace()
                    .nth(1)
                {
                    return Path::new(home).to_path_buf();
                }
            }
        }
    }
    env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/var/root"))
}

fn uninstall() -> Result<(), String> {
    if read_state().is_some() {
        restore(true)?;
    }
    let exe = env::current_exe().map_err(|e| format!("无法定位自身路径: {e}"))?;
    let stamp = platform::current_timestamp().replace(':', "-");
    let backup = user_home().join(BACKUP_DIR).join(&stamp);
    fs::create_dir_all(&backup).map_err(|e| format!("无法创建备份目录: {e}"))?;
    let dest = backup.join("atom");
    if env::var("ATOM_DRY_RUN").as_deref() == Ok("1") {
        println!("[dry-run] 将二进制移到备份 {}", dest.display());
        return Ok(());
    }
    fs::rename(&exe, &dest).map_err(|e| format!("无法移走二进制: {e}"))?;
    println!("atom: 二进制已移到备份 {}", dest.display());
    Ok(())
}

fn run(opts: &Options) -> Result<(), String> {
    if opts.dry_run {
        env::set_var("ATOM_DRY_RUN", "1");
    }
    match opts.action {
        Action::Help => usage(),
        Action::Version => println!("atom {}", VERSION),
        Action::Update => unreachable!("update 在 main 中处理"),
        Action::Apply => {
            ensure_root();
            apply(opts)?;
        }
        Action::Status => {
            ensure_root();
            status(opts)?;
        }
        Action::Restore => {
            ensure_root();
            restore(opts.force)?;
        }
        Action::Uninstall => {
            ensure_root();
            uninstall()?;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let opts = match parse_args() {
        Ok(opts) => opts,
        Err(e) => {
            eprintln!("atom: {e}");
            return ExitCode::FAILURE;
        }
    };
    if opts.check_only {
        return update::check(&UPDATER);
    }
    if opts.action == Action::Update {
        // 仅当安装目录不可写时提权，避免无谓的 sudo 密码提示
        let uid = Command::new("id")
            .arg("-u")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
        if uid.as_deref() != Some("0") {
            let needs_root = match env::current_exe() {
                Ok(exe) => !dir_writable(exe.parent().unwrap_or(Path::new("/"))),
                Err(_) => true,
            };
            if needs_root {
                ensure_root();
            }
        }
        return update::run(&UPDATER);
    }
    match run(&opts) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("atom: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_state(service: &str, original_dns: DnsMode, target_ip: &str) -> State {
        State {
            version: 1,
            platform: "darwin".into(),
            service: service.into(),
            interface: "en1".into(),
            original_dns,
            target_ip: target_ip.into(),
            fakeip_cidr: "198.18.0.0/15".into(),
            fakeip_samples: vec!["198.18.0.2".into(), "198.18.0.8".into()],
            route_added_by_us: true,
            applied_at: "2026-12-28T12:00:00+08:00".into(),
        }
    }

    #[test]
    fn switch_restores_old_service_dns_when_pointing_to_old_gateway() {
        let st = sample_state(
            "Wi-Fi",
            DnsMode::Servers(vec!["192.0.2.53".into()]),
            "192.0.2.10",
        );
        assert_eq!(
            classify_old_service_dns(&st, &DnsMode::Servers(vec!["192.0.2.10".into()])),
            SwitchAction::Restore
        );
    }

    #[test]
    fn switch_cleans_up_when_old_service_already_restored() {
        let st = sample_state("Wi-Fi", DnsMode::Dhcp, "192.0.2.10");
        assert_eq!(classify_old_service_dns(&st, &DnsMode::Dhcp), SwitchAction::AlreadyRestored);
    }

    #[test]
    fn switch_refuses_to_overwrite_external_dns_change() {
        let st = sample_state(
            "Wi-Fi",
            DnsMode::Servers(vec!["192.0.2.53".into()]),
            "192.0.2.10",
        );
        assert_eq!(
            classify_old_service_dns(&st, &DnsMode::Servers(vec!["198.51.100.1".into()])),
            SwitchAction::ExternalChange
        );
    }

    #[test]
    fn original_dns_never_inherited_across_services() {
        let old = sample_state(
            "Wi-Fi",
            DnsMode::Servers(vec!["192.0.2.53".into()]),
            "192.0.2.10",
        );
        let current = DnsMode::Dhcp;
        let expected = DnsMode::Servers(vec!["192.0.2.10".into()]);
        // 服务切换后 existing_same_service 为 None，原 DNS 必须取新服务的当前值
        assert_eq!(derive_original_dns(&current, &expected, None), DnsMode::Dhcp);

        // 同一服务换目标 IP 重复 apply 时，沿用已记录的原 DNS
        let new_expected = DnsMode::Servers(vec!["192.0.2.11".into()]);
        assert_eq!(
            derive_original_dns(&expected, &new_expected, Some(&old)),
            old.original_dns
        );
    }
}
