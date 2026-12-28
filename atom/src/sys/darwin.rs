use std::env;
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::process::Command;
use std::time::Duration;

use crate::core::{
    build_a_query, parse_a_answers, parse_default_route, parse_dns_servers, parse_getinfo,
    parse_netstat_routes, parse_network_service_order, DefaultRoute, DnsMode, NetworkService,
    RouteEntry, ServiceInfo,
};

fn dry_run() -> bool {
    env::var("ATOM_DRY_RUN").as_deref() == Ok("1")
}

fn is_mutating(program: &str, args: &[&str]) -> bool {
    match program {
        "networksetup" => args.first() == Some(&"-setdnsservers"),
        "route" => matches!(args.get(1), Some(&"add")) || matches!(args.get(1), Some(&"delete")),
        _ => false,
    }
}

fn run(program: &str, args: &[&str]) -> Result<String, String> {
    if dry_run() && is_mutating(program, args) {
        println!("[dry-run] {program} {}", args.join(" "));
        return Ok(String::new());
    }
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| format!("无法启动 {program}: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(format!(
            "{program} {} 失败 ({}): {}",
            args.join(" "),
            output.status,
            stderr
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub fn default_route() -> Result<DefaultRoute, String> {
    let text = run("route", &["-n", "get", "default"])?;
    parse_default_route(&text).ok_or_else(|| "无法解析默认路由".into())
}

pub fn services() -> Result<Vec<NetworkService>, String> {
    let text = run("networksetup", &["-listnetworkserviceorder"])?;
    Ok(parse_network_service_order(&text))
}

pub fn service_info(service: &str) -> Result<ServiceInfo, String> {
    let text = run("networksetup", &["-getinfo", service])?;
    Ok(parse_getinfo(&text))
}

pub fn get_dns(service: &str) -> Result<DnsMode, String> {
    let text = run("networksetup", &["-getdnsservers", service])?;
    Ok(parse_dns_servers(&text))
}

pub fn set_dns(service: &str, mode: &DnsMode) -> Result<(), String> {
    match mode {
        DnsMode::Dhcp => {
            run("networksetup", &["-setdnsservers", service, "empty"])?;
        }
        DnsMode::Servers(list) => {
            if list.is_empty() {
                return Err("DNS 服务器列表为空".into());
            }
            let mut args: Vec<&str> = vec!["-setdnsservers", service];
            for server in list {
                args.push(server);
            }
            run("networksetup", &args)?;
        }
    }
    Ok(())
}

pub fn routes() -> Result<Vec<RouteEntry>, String> {
    let text = run("netstat", &["-rn", "-f", "inet"])?;
    Ok(parse_netstat_routes(&text))
}

pub fn add_route(cidr: &str, gateway: &str) -> Result<(), String> {
    run("route", &["-n", "add", "-net", cidr, gateway])?;
    Ok(())
}

pub fn delete_route(cidr: &str, gateway: Option<&str>) -> Result<(), String> {
    match gateway {
        Some(gw) => {
            run("route", &["-n", "delete", "-net", cidr, gw])?;
        }
        None => {
            run("route", &["-n", "delete", "-net", cidr])?;
        }
    }
    Ok(())
}

pub fn flush_dns() {
    let _ = run("dscacheutil", &["-flushcache"]);
    let _ = run("killall", &["-HUP", "mDNSResponder"]);
}

pub fn query_a(server_ip: &str, domain: &str) -> Result<Vec<[u8; 4]>, String> {
    let addr: SocketAddr = format!("{server_ip}:53")
        .parse()
        .map_err(|e| format!("无效 DNS 服务器地址: {e}"))?;
    let mut last_err = "无响应".to_string();
    for attempt in 0..2u16 {
        let socket = UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .map_err(|e| e.to_string())?;
        let query = build_a_query(domain, 0x1234 + attempt);
        if let Err(e) = socket.send_to(&query, addr) {
            last_err = e.to_string();
            continue;
        }
        let mut buf = [0u8; 1024];
        match socket.recv_from(&mut buf) {
            Ok((len, _)) => return parse_a_answers(&buf[..len]),
            Err(e) => last_err = e.to_string(),
        }
    }
    Err(format!("向 {server_ip} 查询 {domain} 失败: {last_err}"))
}

pub fn tcp_probe(ip: &str, port: u16) -> bool {
    let addr: SocketAddr = match format!("{ip}:{port}").parse() {
        Ok(a) => a,
        Err(_) => return false,
    };
    TcpStream::connect_timeout(&addr, Duration::from_millis(600)).is_ok()
}

/// 返回无代理直连 Google 的 HTTP 状态码（如 "200" 或 "000"），仅用于检测，不触发回滚
pub fn verify_http() -> Result<String, String> {
    let output = Command::new("curl")
        .args([
            "--noproxy",
            "*",
            "-sS",
            "-m",
            "8",
            "-o",
            "/dev/null",
            "-w",
            "%{http_code}",
            "https://www.google.com",
        ])
        .output()
        .map_err(|e| format!("无法启动 curl: {e}"))?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub fn current_timestamp() -> String {
    run("date", &["+%Y-%m-%dT%H:%M:%S%z"]).unwrap_or_default().trim().to_string()
}
