use crate::core::{DefaultRoute, DnsMode, NetworkService, RouteEntry, ServiceInfo};

fn unsupported() -> String {
    format!("atom 暂不支持平台 {}", std::env::consts::OS)
}

pub fn default_route() -> Result<DefaultRoute, String> {
    Err(unsupported())
}
pub fn services() -> Result<Vec<NetworkService>, String> {
    Err(unsupported())
}
pub fn service_info(_service: &str) -> Result<ServiceInfo, String> {
    Err(unsupported())
}
pub fn get_dns(_service: &str) -> Result<DnsMode, String> {
    Err(unsupported())
}
pub fn set_dns(_service: &str, _mode: &DnsMode) -> Result<(), String> {
    Err(unsupported())
}
pub fn routes() -> Result<Vec<RouteEntry>, String> {
    Err(unsupported())
}
pub fn add_route(_cidr: &str, _gateway: &str) -> Result<(), String> {
    Err(unsupported())
}
pub fn delete_route(_cidr: &str, _gateway: Option<&str>) -> Result<(), String> {
    Err(unsupported())
}
pub fn flush_dns() {}
pub fn query_a(_server_ip: &str, _domain: &str) -> Result<Vec<[u8; 4]>, String> {
    Err(unsupported())
}
pub fn tcp_probe(_ip: &str, _port: u16) -> bool {
    false
}
pub fn verify_http() -> Result<bool, String> {
    Err(unsupported())
}
pub fn current_timestamp() -> String {
    String::new()
}
