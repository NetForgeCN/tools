use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DnsMode {
    Dhcp,
    Servers(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub version: u32,
    pub platform: String,
    pub service: String,
    pub interface: String,
    pub original_dns: DnsMode,
    pub target_ip: String,
    pub fakeip_cidr: String,
    pub fakeip_samples: Vec<String>,
    pub route_added_by_us: bool,
    pub applied_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkService {
    pub order: usize,
    pub name: String,
    pub hardware_port: String,
    pub device: String,
    pub disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceInfo {
    pub ip: Option<String>,
    pub subnet_mask: Option<String>,
    pub router: Option<String>,
    pub dhcp: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultRoute {
    pub gateway: String,
    pub interface: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteEntry {
    pub destination: String,
    pub gateway: String,
    pub flags: String,
    pub interface: String,
}

// ---------- IPv4 / CIDR ----------

pub fn parse_ipv4(input: &str) -> Option<[u8; 4]> {
    let parts: Vec<&str> = input.split('.').collect();
    if parts.len() != 4 {
        return None;
    }
    let mut out = [0u8; 4];
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() || part.len() > 3 || (part.len() > 1 && part.starts_with('0')) {
            return None;
        }
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        out[i] = part.parse::<u8>().ok()?;
    }
    Some(out)
}

pub fn ip_to_u32(ip: [u8; 4]) -> u32 {
    u32::from_be_bytes(ip)
}

pub fn u32_to_ip(v: u32) -> [u8; 4] {
    v.to_be_bytes()
}

pub fn ip_str(ip: [u8; 4]) -> String {
    format!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3])
}

pub fn mask_for(prefix: u8) -> u32 {
    if prefix == 0 {
        0
    } else if prefix >= 32 {
        u32::MAX
    } else {
        u32::MAX << (32 - prefix)
    }
}

/// Parse a CIDR in strict `a.b.c.d/n` form, or a netstat-style `a.b.c/n`.
pub fn parse_cidr(input: &str) -> Option<(u32, u8)> {
    let (addr_part, prefix) = match input.split_once('/') {
        Some((a, p)) => {
            let prefix: u8 = p.parse().ok()?;
            if prefix > 32 {
                return None;
            }
            (a, prefix)
        }
        None => (input, 32),
    };
    let parts: Vec<&str> = addr_part.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let mut octets = [0u8; 4];
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() || part.len() > 3 || (part.len() > 1 && part.starts_with('0')) {
            return None;
        }
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        octets[i] = part.parse::<u8>().ok()?;
    }
    Some((ip_to_u32(octets) & mask_for(prefix), prefix))
}

pub fn format_cidr(net: u32, prefix: u8) -> String {
    format!("{}/{}", ip_str(u32_to_ip(net)), prefix)
}

pub fn cidr_contains(cidr: (u32, u8), ip: [u8; 4]) -> bool {
    let mask = mask_for(cidr.1);
    (ip_to_u32(ip) & mask) == cidr.0
}

pub fn validate_target_ip(ip: [u8; 4], local: [u8; 4], mask: Option<[u8; 4]>) -> Result<(), String> {
    if ip == [0, 0, 0, 0] || ip == [255, 255, 255, 255] {
        return Err("目标 IP 不能是 0.0.0.0 或广播地址".into());
    }
    if ip[0] == 127 {
        return Err("目标 IP 不能是回环地址 127.0.0.0/8".into());
    }
    if ip[0] == 169 && ip[1] == 254 {
        return Err("目标 IP 不能是链路本地地址 169.254.0.0/16".into());
    }
    if ip[0] >= 224 {
        return Err("目标 IP 不能是组播或保留地址".into());
    }
    if ip == local {
        return Err("目标 IP 与本机 IP 相同".into());
    }
    if let Some(m) = mask {
        let bits = ip_to_u32(m).count_ones() as u8;
        if bits > 0 && !cidr_contains((ip_to_u32(local) & mask_for(bits), bits), ip) {
            return Err(format!(
                "目标 IP {} 与本机 {} 不在同一子网（掩码 {}）",
                ip_str(ip),
                ip_str(local),
                ip_str(m)
            ));
        }
    }
    Ok(())
}

/// Known FakeIP / special-use ranges, ordered from most specific to broadest.
pub const KNOWN_FAKEIP_RANGES: &[(&str, &str)] = &[
    ("198.18.0.0/15", "RFC 2544 基准测试段（atom 默认 FakeIP 池）"),
    ("100.64.0.0/10", "RFC 6598 共享地址段"),
    ("10.0.0.0/8", "RFC 1918 私网段"),
    ("172.16.0.0/12", "RFC 1918 私网段"),
    ("192.168.0.0/16", "RFC 1918 私网段"),
];

pub fn common_prefix_cidr(ips: &[[u8; 4]]) -> Option<(u32, u8)> {
    let first = *ips.first()?;
    let base = ip_to_u32(first);
    let mut diff = 0u32;
    for ip in ips {
        diff |= base ^ ip_to_u32(*ip);
    }
    let common = (!diff).leading_zeros() as u8;
    let prefix = common.clamp(8, 24);
    Some((base & mask_for(prefix), prefix))
}

/// Derive the FakeIP CIDR from sampled resolved addresses.
pub fn derive_fakeip_cidr(
    samples: &[[u8; 4]],
    local: [u8; 4],
    gateway: [u8; 4],
    target: [u8; 4],
) -> Result<String, String> {
    if samples.len() < 2 {
        return Err("FakeIP 采样不足（至少需要 2 个域名返回同段 FakeIP）".into());
    }
    let mut best_known: Option<(&str, usize, u8)> = None;
    for (cidr, _desc) in KNOWN_FAKEIP_RANGES {
        let parsed = parse_cidr(cidr).expect("constant CIDR must parse");
        let hits = samples.iter().filter(|ip| cidr_contains(parsed, **ip)).count();
        if hits >= 2 {
            let better = match best_known {
                None => true,
                Some((_, bh, bp)) => hits > bh || (hits == bh && parsed.1 > bp),
            };
            if better {
                best_known = Some((cidr, hits, parsed.1));
            }
        }
    }
    let cidr = match best_known {
        Some((text, _, _)) => text.to_string(),
        None => {
            let (net, prefix) = common_prefix_cidr(samples)
                .ok_or_else(|| "无法从 FakeIP 样本推导网段".to_string())?;
            format_cidr(net, prefix)
        }
    };
    let parsed = parse_cidr(&cidr).ok_or_else(|| format!("推导的 CIDR 无效: {cidr}"))?;
    if parsed.1 < 8 || parsed.1 > 24 {
        return Err(format!("推导的网段 {} 不在允许范围 /8../24", cidr));
    }
    for (label, ip) in [("本机 IP", local), ("默认网关", gateway), ("目标 IP", target)] {
        if cidr_contains(parsed, ip) {
            return Err(format!(
                "推导的网段 {} 包含{}({})，会导致路由环路，拒绝应用",
                cidr,
                label,
                ip_str(ip)
            ));
        }
    }
    Ok(cidr)
}

// ---------- Command output parsers ----------

pub fn parse_default_route(text: &str) -> Option<DefaultRoute> {
    let mut gateway = None;
    let mut interface = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("gateway:") {
            gateway = Some(rest.trim().to_string());
        } else if let Some(rest) = line.strip_prefix("interface:") {
            interface = Some(rest.trim().to_string());
        }
    }
    Some(DefaultRoute {
        gateway: gateway?,
        interface: interface?,
    })
}

pub fn parse_network_service_order(text: &str) -> Vec<NetworkService> {
    let mut services: Vec<NetworkService> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('(') && !line.starts_with("(Hardware Port:") {
            if let Some(rest) = line.strip_prefix('(') {
                if let Some((order_str, name)) = rest.split_once(')') {
                    if let Ok(order) = order_str.trim().parse::<usize>() {
                        let disabled = name.trim_start().starts_with('*');
                        let clean = name.trim().trim_start_matches('*').to_string();
                        services.push(NetworkService {
                            order,
                            name: clean,
                            hardware_port: String::new(),
                            device: String::new(),
                            disabled,
                        });
                    }
                }
            }
        } else if let Some(rest) = line.strip_prefix("(Hardware Port: ") {
            if let Some((port, tail)) = rest.split_once(", Device: ") {
                if let Some(device) = tail.strip_suffix(')') {
                    if let Some(svc) = services.last_mut() {
                        svc.hardware_port = port.trim().to_string();
                        svc.device = device.trim().to_string();
                    }
                }
            }
        }
    }
    services
}

pub fn parse_getinfo(text: &str) -> ServiceInfo {
    let mut info = ServiceInfo {
        ip: None,
        subnet_mask: None,
        router: None,
        dhcp: false,
    };
    for line in text.lines() {
        let line = line.trim();
        if line == "DHCP Configuration" {
            info.dhcp = true;
        } else if let Some(rest) = line.strip_prefix("IP address:") {
            let v = rest.trim();
            if !v.is_empty() && v != "none" {
                info.ip = Some(v.to_string());
            }
        } else if let Some(rest) = line.strip_prefix("Subnet mask:") {
            let v = rest.trim();
            if !v.is_empty() {
                info.subnet_mask = Some(v.to_string());
            }
        } else if let Some(rest) = line.strip_prefix("Router:") {
            let v = rest.trim();
            if !v.is_empty() && v != "none" {
                info.router = Some(v.to_string());
            }
        }
    }
    info
}

pub fn parse_dns_servers(text: &str) -> DnsMode {
    let servers: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter(|line| !line.starts_with("There aren't any DNS Servers"))
        .map(str::to_string)
        .collect();
    if servers.is_empty() {
        DnsMode::Dhcp
    } else {
        DnsMode::Servers(servers)
    }
}

pub fn parse_netstat_routes(text: &str) -> Vec<RouteEntry> {
    let mut routes = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 {
            continue;
        }
        if parse_cidr(parts[0]).is_none() && parts[0] != "default" {
            continue;
        }
        routes.push(RouteEntry {
            destination: parts[0].to_string(),
            gateway: parts[1].to_string(),
            flags: parts[2].to_string(),
            interface: parts[3].to_string(),
        });
    }
    routes
}

pub fn find_route<'a>(routes: &'a [RouteEntry], cidr: (u32, u8)) -> Option<&'a RouteEntry> {
    routes.iter().find(|r| parse_cidr(&r.destination) == Some(cidr))
}

// ---------- Minimal DNS A query codec (no external crates) ----------

pub fn build_a_query(domain: &str, tid: u16) -> Vec<u8> {
    let mut packet = Vec::with_capacity(64);
    packet.extend_from_slice(&tid.to_be_bytes());
    packet.extend_from_slice(&[0x01, 0x00]); // standard query, recursion desired
    packet.extend_from_slice(&[0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
    for label in domain.split('.') {
        let bytes = label.as_bytes();
        packet.push(bytes.len() as u8);
        packet.extend_from_slice(bytes);
    }
    packet.push(0);
    packet.extend_from_slice(&[0x00, 0x01, 0x00, 0x01]); // A, IN
    packet
}

fn skip_name(packet: &[u8], mut pos: usize) -> Option<usize> {
    let mut resume_after_pointer: Option<usize> = None;
    let mut steps = 0;
    loop {
        steps += 1;
        if steps > 128 || pos >= packet.len() {
            return None;
        }
        let len = packet[pos];
        if len == 0 {
            return Some(resume_after_pointer.unwrap_or(pos + 1));
        }
        if len & 0xc0 == 0xc0 {
            if pos + 1 >= packet.len() {
                return None;
            }
            if resume_after_pointer.is_none() {
                resume_after_pointer = Some(pos + 2);
            }
            let ptr = (((len & 0x3f) as usize) << 8) | (packet[pos + 1] as usize);
            pos = ptr;
        } else if len & 0xc0 == 0 {
            pos += 1 + len as usize;
            if pos > packet.len() {
                return None;
            }
        } else {
            return None;
        }
    }
}

pub fn parse_a_answers(packet: &[u8]) -> Result<Vec<[u8; 4]>, String> {
    if packet.len() < 12 {
        return Err("DNS 响应太短".into());
    }
    let rcode = packet[3] & 0x0f;
    if rcode != 0 {
        return Err(format!("DNS 响应 rcode={rcode}"));
    }
    let qd = u16::from_be_bytes([packet[4], packet[5]]) as usize;
    let an = u16::from_be_bytes([packet[6], packet[7]]) as usize;
    let mut pos = 12;
    for _ in 0..qd {
        pos = skip_name(packet, pos)
            .ok_or_else(|| "DNS 问题段解析失败".to_string())?
            .checked_add(4)
            .ok_or_else(|| "DNS 问题段越界".to_string())?;
        if pos > packet.len() {
            return Err("DNS 问题段越界".into());
        }
    }
    let mut answers = Vec::new();
    for _ in 0..an {
        if pos >= packet.len() {
            break;
        }
        pos = skip_name(packet, pos).ok_or_else(|| "DNS 记录名解析失败".to_string())?;
        if pos + 10 > packet.len() {
            break;
        }
        let rtype = u16::from_be_bytes([packet[pos], packet[pos + 1]]);
        let rclass = u16::from_be_bytes([packet[pos + 2], packet[pos + 3]]);
        let rdlen = u16::from_be_bytes([packet[pos + 8], packet[pos + 9]]) as usize;
        pos += 10;
        if rtype == 1 && rclass == 1 && rdlen == 4 && pos + 4 <= packet.len() {
            answers.push([packet[pos], packet[pos + 1], packet[pos + 2], packet[pos + 3]]);
        }
        pos += rdlen;
        if pos > packet.len() {
            break;
        }
    }
    Ok(answers)
}

// ---------- Minimal JSON codec for state file ----------

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Json::Num(n) if *n >= 0.0 && n.fract() == 0.0 => Some(*n as u64),
            _ => None,
        }
    }
    pub fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(items) => Some(items),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }
    fn parse_value(&mut self) -> Result<Json, String> {
        match self.peek().ok_or_else(|| "JSON 意外结束".to_string())? {
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b'"' => Ok(Json::Str(self.parse_string()?)),
            b't' => self.parse_literal("true", Json::Bool(true)),
            b'f' => self.parse_literal("false", Json::Bool(false)),
            b'n' => self.parse_literal("null", Json::Null),
            b'-' | b'0'..=b'9' => self.parse_number(),
            other => Err(format!("JSON 非法字符: {}", other as char)),
        }
    }
    fn parse_literal(&mut self, lit: &str, value: Json) -> Result<Json, String> {
        if self.bytes[self.pos..].starts_with(lit.as_bytes()) {
            self.pos += lit.len();
            Ok(value)
        } else {
            Err(format!("JSON 期望 {lit}"))
        }
    }
    fn parse_number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        while self.pos < self.bytes.len()
            && (self.bytes[self.pos].is_ascii_digit()
                || matches!(self.bytes[self.pos], b'-' | b'+' | b'.' | b'e' | b'E'))
        {
            self.pos += 1;
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|e| e.to_string())?;
        let n = text.parse::<f64>().map_err(|e| e.to_string())?;
        Ok(Json::Num(n))
    }
    fn parse_string(&mut self) -> Result<String, String> {
        self.skip_ws();
        if self.peek() != Some(b'"') {
            return Err("JSON 期望字符串".into());
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == b'"' {
                return Ok(out);
            }
            if b == b'\\' {
                if self.pos >= self.bytes.len() {
                    return Err("JSON 字符串转义未结束".into());
                }
                let esc = self.bytes[self.pos];
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    _ => return Err(format!("JSON 不支持的转义: \\{}", esc as char)),
                }
            } else {
                let ch = std::str::from_utf8(&self.bytes[self.pos - 1..self.pos])
                    .map_err(|e| e.to_string())?;
                out.push_str(ch);
            }
        }
        Err("JSON 字符串未结束".into())
    }
    fn parse_array(&mut self) -> Result<Json, String> {
        self.pos += 1;
        let mut items = Vec::new();
        loop {
            if self.peek() == Some(b']') {
                self.pos += 1;
                return Ok(Json::Arr(items));
            }
            items.push(self.parse_value()?);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Arr(items));
                }
                _ => return Err("JSON 数组缺少逗号或右括号".into()),
            }
        }
    }
    fn parse_object(&mut self) -> Result<Json, String> {
        self.pos += 1;
        let mut entries = Vec::new();
        loop {
            if self.peek() == Some(b'}') {
                self.pos += 1;
                return Ok(Json::Obj(entries));
            }
            let key = self.parse_string()?;
            if self.peek() != Some(b':') {
                return Err("JSON 对象缺少冒号".into());
            }
            self.pos += 1;
            let value = self.parse_value()?;
            entries.push((key, value));
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Obj(entries));
                }
                _ => return Err("JSON 对象缺少逗号或右花括号".into()),
            }
        }
    }
}

pub fn parse_json(text: &str) -> Result<Json, String> {
    let mut parser = JsonParser::new(text);
    let value = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err("JSON 尾部有多余内容".into());
    }
    Ok(value)
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

impl State {
    pub fn to_json(&self) -> String {
        let servers = match &self.original_dns {
            DnsMode::Dhcp => "[]".to_string(),
            DnsMode::Servers(list) => {
                let items: Vec<String> = list.iter().map(|s| format!("\"{}\"", json_escape(s))).collect();
                format!("[{}]", items.join(","))
            }
        };
        let mode = match &self.original_dns {
            DnsMode::Dhcp => "dhcp",
            DnsMode::Servers(_) => "servers",
        };
        let samples: Vec<String> = self
            .fakeip_samples
            .iter()
            .map(|s| format!("\"{}\"", json_escape(s)))
            .collect();
        format!(
            "{{\n  \"version\": {},\n  \"platform\": \"{}\",\n  \"service\": \"{}\",\n  \"interface\": \"{}\",\n  \"original_dns\": {{\"mode\": \"{}\", \"servers\": {}}},\n  \"target_ip\": \"{}\",\n  \"fakeip_cidr\": \"{}\",\n  \"fakeip_samples\": [{}],\n  \"route_added_by_us\": {},\n  \"applied_at\": \"{}\"\n}}\n",
            self.version,
            json_escape(&self.platform),
            json_escape(&self.service),
            json_escape(&self.interface),
            mode,
            servers,
            json_escape(&self.target_ip),
            json_escape(&self.fakeip_cidr),
            samples.join(", "),
            self.route_added_by_us,
            json_escape(&self.applied_at)
        )
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let v = parse_json(text)?;
        let original = v
            .get("original_dns")
            .ok_or_else(|| "状态文件缺少 original_dns".to_string())?;
        let mode = original
            .get("mode")
            .and_then(Json::as_str)
            .ok_or_else(|| "状态文件缺少 original_dns.mode".to_string())?;
        let original_dns = match mode {
            "dhcp" => DnsMode::Dhcp,
            "servers" => {
                let servers = original
                    .get("servers")
                    .and_then(Json::as_arr)
                    .ok_or_else(|| "状态文件缺少 original_dns.servers".to_string())?
                    .iter()
                    .map(|item| item.as_str().map(str::to_string))
                    .collect::<Option<Vec<String>>>()
                    .ok_or_else(|| "original_dns.servers 含非字符串".to_string())?;
                DnsMode::Servers(servers)
            }
            other => return Err(format!("未知 original_dns.mode: {other}")),
        };
        let samples = v
            .get("fakeip_samples")
            .and_then(Json::as_arr)
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        Ok(State {
            version: v.get("version").and_then(Json::as_u64).unwrap_or(1) as u32,
            platform: v
                .get("platform")
                .and_then(Json::as_str)
                .unwrap_or("darwin")
                .to_string(),
            service: v
                .get("service")
                .and_then(Json::as_str)
                .ok_or_else(|| "状态文件缺少 service".to_string())?
                .to_string(),
            interface: v
                .get("interface")
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_string(),
            original_dns,
            target_ip: v
                .get("target_ip")
                .and_then(Json::as_str)
                .ok_or_else(|| "状态文件缺少 target_ip".to_string())?
                .to_string(),
            fakeip_cidr: v
                .get("fakeip_cidr")
                .and_then(Json::as_str)
                .ok_or_else(|| "状态文件缺少 fakeip_cidr".to_string())?
                .to_string(),
            fakeip_samples: samples,
            route_added_by_us: v
                .get("route_added_by_us")
                .and_then(Json::as_bool)
                .unwrap_or(true),
            applied_at: v
                .get("applied_at")
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_string(),
        })
    }
}

impl fmt::Display for DnsMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DnsMode::Dhcp => write!(f, "DHCP 自动"),
            DnsMode::Servers(list) => write!(f, "{}", list.join(", ")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv4_parsing() {
        assert_eq!(parse_ipv4("192.168.1.113"), Some([192, 168, 1, 113]));
        assert_eq!(parse_ipv4("192.168.001.1"), None);
        assert_eq!(parse_ipv4("256.1.1.1"), None);
        assert_eq!(parse_ipv4("192.168.1"), None);
    }

    #[test]
    fn cidr_parsing_and_membership() {
        assert_eq!(parse_cidr("198.18.0.0/15"), Some((0xc6120000, 15)));
        assert_eq!(parse_cidr("198.18.0/15"), Some((0xc6120000, 15)));
        assert!(cidr_contains(parse_cidr("198.18.0.0/15").unwrap(), [198, 18, 1, 99]));
        assert!(cidr_contains(parse_cidr("198.18.0.0/15").unwrap(), [198, 19, 255, 254]));
        assert!(!cidr_contains(parse_cidr("198.18.0.0/15").unwrap(), [198, 20, 0, 1]));
    }

    #[test]
    fn fakeip_derivation_uses_known_range_not_common_prefix() {
        let samples = [
            [198, 18, 0, 2],
            [198, 18, 0, 8],
            [198, 18, 0, 87],
            [198, 18, 0, 6],
        ];
        let cidr = derive_fakeip_cidr(&samples, [192, 168, 1, 105], [192, 168, 1, 1], [192, 168, 1, 113])
            .unwrap();
        assert_eq!(cidr, "198.18.0.0/15");
    }

    #[test]
    fn fakeip_derivation_rejects_unsafe_range() {
        let samples = [[192, 168, 1, 2], [192, 168, 1, 8]];
        assert!(derive_fakeip_cidr(&samples, [192, 168, 1, 105], [192, 168, 1, 1], [192, 168, 1, 113]).is_err());
    }

    #[test]
    fn service_order_parsing() {
        let text = "An asterisk (*) denotes that a network service is disabled.\n\
                    (1) PPPoE\n(Hardware Port: Ethernet, Device: en0)\n\n\
                    (2) Ethernet\n(Hardware Port: Ethernet, Device: en0)\n\n\
                    (8) SFM\n(Hardware Port: io.nekohasekai.sfavt, Device: )\n";
        let services = parse_network_service_order(text);
        assert_eq!(services.len(), 3);
        assert_eq!(services[0].name, "PPPoE");
        assert_eq!(services[0].device, "en0");
        assert_eq!(services[1].name, "Ethernet");
        assert_eq!(services[2].device, "");
    }

    #[test]
    fn getinfo_and_dns_parsing() {
        let info = parse_getinfo("DHCP Configuration\nIP address: 192.168.1.105\nSubnet mask: 255.255.255.0\nRouter: 192.168.1.1\n");
        assert_eq!(info.ip.as_deref(), Some("192.168.1.105"));
        assert_eq!(info.router.as_deref(), Some("192.168.1.1"));
        assert!(info.dhcp);
        assert_eq!(parse_dns_servers("There aren't any DNS Servers set on Ethernet.\n"), DnsMode::Dhcp);
        assert_eq!(parse_dns_servers("192.168.1.113\n8.8.8.8\n"), DnsMode::Servers(vec!["192.168.1.113".into(), "8.8.8.8".into()]));
    }

    #[test]
    fn netstat_and_default_route_parsing() {
        let text = "Routing tables\n\nInternet:\nDestination Gateway Flags Netif Expire\ndefault 192.168.1.1 UGScg en0\n198.18.0/15 192.168.1.113 UGSc en0\n";
        let routes = parse_netstat_routes(text);
        assert_eq!(routes.len(), 2);
        assert_eq!(find_route(&routes, parse_cidr("198.18.0.0/15").unwrap()).unwrap().gateway, "192.168.1.113");
        let dr = parse_default_route("   gateway: 192.168.1.1\n interface: en0\n").unwrap();
        assert_eq!(dr.gateway, "192.168.1.1");
        assert_eq!(dr.interface, "en0");
    }

    #[test]
    fn dns_query_codec() {
        let q = build_a_query("www.google.com", 0x1234);
        assert_eq!(&q[0..2], &[0x12, 0x34]);
        let mut resp = q.clone();
        resp[2] = 0x81;
        resp[3] = 0x80;
        resp[7] = 1; // ANCOUNT = 1
        resp.extend_from_slice(&[0xc0, 0x0c]); // pointer to question name
        resp.extend_from_slice(&[0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x3c, 0x00, 0x04]);
        resp.extend_from_slice(&[198, 18, 0, 2]);
        assert_eq!(parse_a_answers(&resp).unwrap(), vec![[198, 18, 0, 2]]);
    }

    #[test]
    fn state_json_roundtrip() {
        let state = State {
            version: 1,
            platform: "darwin".into(),
            service: "Ethernet".into(),
            interface: "en0".into(),
            original_dns: DnsMode::Dhcp,
            target_ip: "192.168.1.113".into(),
            fakeip_cidr: "198.18.0.0/15".into(),
            fakeip_samples: vec!["198.18.0.2".into(), "198.18.0.8".into()],
            route_added_by_us: true,
            applied_at: "2026-12-28T12:00:00+08:00".into(),
        };
        let json = state.to_json();
        assert_eq!(State::from_json(&json).unwrap(), state);
    }
}
