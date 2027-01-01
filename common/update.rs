//! 共享自升级逻辑（纯 std，零第三方 crate）。
//!
//! 安全链路：当前程序不直接下载二进制，而是先获取最新 Release 中带 cosign
//! 签名的 install.sh，验签通过后才执行它；install.sh 再对实际资产做
//! cosign 验签 + SHA256 校验并安装。这样自升级与首次安装共用同一套安装逻辑
//! 与同一套信任根。

use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

const REPO: &str = "NetForgeCN/tools";
const API: &str = "https://api.github.com/repos/NetForgeCN/tools/releases?per_page=100";
const COSIGN_VERSION: &str = "v3.1.7";
const COSIGN_BASE: &str = "https://github.com/sigstore/cosign/releases/download/v3.1.7";
const COSIGN_IDENTITY_REGEXP: &str = concat!(
    r"^https://github.com/NetForgeCN/tools/\.github/workflows/",
    r"release-(atom|gengxin)\.yml@refs/",
    r"(heads/main|tags/(atom|gengxin)-v[0-9]+\.[0-9]+\.[0-9]+)$"
);
const COSIGN_OIDC_ISSUER: &str = "https://token.actions.githubusercontent.com";

pub struct Updater {
    pub program: &'static str,
    pub tag_prefix: &'static str,
    pub current_version: &'static str,
    /// 是否一次升级整套工具（gengxin 系列为 true，atom 为 false）
    pub suite: bool,
}

struct TempDir(PathBuf);

impl TempDir {
    fn create(prefix: &str) -> Result<Self, String> {
        let dir = env::temp_dir().join(format!("{prefix}-update-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).map_err(|e| format!("无法创建临时目录 {}: {e}", dir.display()))?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fail(program: &str, message: impl AsRef<str>) -> ExitCode {
    eprintln!("{program}: {}", message.as_ref());
    ExitCode::FAILURE
}

fn run_capture(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("无法启动 {program}: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(format!(
            "{program} 执行失败（退出码 {}）{}",
            output.status.code().unwrap_or(-1),
            if stderr.is_empty() {
                String::new()
            } else {
                format!(": {stderr}")
            }
        ))
    }
}

fn download(url: &str, dest: &Path) -> Result<(), String> {
    let dest_str = dest.to_string_lossy();
    let output = Command::new("curl")
        .args([
            "-fL",
            "--retry",
            "3",
            "--proto",
            "=https",
            "--tlsv1.2",
            url,
            "-o",
            &dest_str,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("无法启动 curl: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(format!(
            "下载失败: {url}{}",
            if stderr.is_empty() {
                String::new()
            } else {
                format!(" ({stderr})")
            }
        ));
    }
    // macOS 自带 curl 在 --retry 遇到 404 时可能返回 0，需确认文件非空
    let meta = fs::metadata(dest).map_err(|e| format!("无法检查下载文件 {}: {e}", dest.display()))?;
    if meta.len() == 0 {
        return Err(format!("下载内容为空: {url}"));
    }
    Ok(())
}

fn semver_key(version: &str) -> Option<(u64, u64, u64)> {
    let parts: Vec<&str> = version.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    Some((
        parts[0].parse().ok()?,
        parts[1].parse().ok()?,
        parts[2].parse().ok()?,
    ))
}

fn parse_latest_tag(json: &str, prefix: &str) -> Option<String> {
    let mut best: Option<(u64, u64, u64, String)> = None;
    for line in json.lines() {
        let Some(pos) = line.find("\"tag_name\":") else {
            continue;
        };
        let rest = line[pos + "\"tag_name\":".len()..].trim();
        let rest = rest.strip_prefix('"').unwrap_or(rest);
        let Some(tag) = rest.split_once('"').map(|(tag, _)| tag) else {
            continue;
        };
        let Some(version) = tag.strip_prefix(prefix) else {
            continue;
        };
        let Some((major, minor, patch)) = semver_key(version) else {
            continue;
        };
        let key = (major, minor, patch);
        if best.as_ref().map(|b| key > (b.0, b.1, b.2)).unwrap_or(true) {
            best = Some((major, minor, patch, tag.to_string()));
        }
    }
    best.map(|b| b.3)
}

fn latest_tag(prefix: &str) -> Result<String, String> {
    let json = run_capture("curl", &["-fsSL", "--retry", "3", "--proto", "=https", "--tlsv1.2", API])?;
    parse_latest_tag(&json, prefix)
        .ok_or_else(|| format!("未找到 {prefix}* 的 release（请检查网络或仓库状态）"))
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

fn sha256_of(path: &Path) -> Option<String> {
    let file = path.to_string_lossy();
    for (program, args) in [
        ("sha256sum", vec![file.to_string()]),
        ("shasum", vec!["-a".to_string(), "256".to_string(), file.to_string()]),
    ] {
        if let Ok(output) = Command::new(program).args(&args).output() {
            if output.status.success() {
                if let Some(hash) = String::from_utf8_lossy(&output.stdout)
                    .split_whitespace()
                    .next()
                {
                    return Some(hash.to_string());
                }
            }
        }
    }
    None
}

fn cosign_cache_dir() -> Option<PathBuf> {
    if let Some(dir) = env::var_os("COSIGN_CACHE_DIR") {
        return Some(PathBuf::from(dir));
    }
    let base = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))?;
    Some(base.join("netforge-tools"))
}

fn is_executable(path: &Path) -> bool {
    path.is_file()
        && path
            .metadata()
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
}

fn ensure_cosign(program: &str, temp: &TempDir) -> Result<PathBuf, String> {
    if let Some(path) = env::var_os("COSIGN_BIN") {
        let path = PathBuf::from(path);
        if !is_executable(&path) {
            return Err(format!("COSIGN_BIN 不可执行: {}", path.display()));
        }
        println!("{program}: 使用指定 cosign: {}", path.display());
        return Ok(path);
    }
    if let Some(path) = find_in_path("cosign") {
        println!("{program}: 使用系统 cosign: {}", path.display());
        return Ok(path);
    }

    let (asset, expected) = match (env::consts::OS, env::consts::ARCH) {
        ("macos", "aarch64") => (
            "cosign-darwin-arm64",
            "b631fe3891235e5359c0564b789b958862b36cb16ef476954caac7e57c150522",
        ),
        ("macos", "x86_64") => (
            "cosign-darwin-amd64",
            "95e7b4de8ede9874d7e3550e80ba792341490fa6ad33b8dd704dec9fa86943b6",
        ),
        ("linux", "x86_64") => (
            "cosign-linux-amd64",
            "51c91de4d1a42872db0067b48518175e8cb08f6c1d53c21bdc8cb1c552f53afe",
        ),
        ("linux", "aarch64") => (
            "cosign-linux-arm64",
            "c84ae4e7cf6e53144927a255cc74f160d737d916332d2e78eec681ec33b90977",
        ),
        _ => {
            return Err(format!(
                "未找到 cosign，且当前平台 {}-{} 不支持自动下载；请安装 cosign 或设置 COSIGN_BIN",
                env::consts::OS,
                env::consts::ARCH
            ))
        }
    };

    let cached = cosign_cache_dir().map(|dir| dir.join(format!("cosign-{COSIGN_VERSION}-{asset}")));
    if let Some(path) = &cached {
        if is_executable(path) && sha256_of(path).as_deref() == Some(expected) {
            println!("{program}: 使用已缓存 cosign: {}", path.display());
            return Ok(path.clone());
        }
    }

    println!("{program}: 未找到 cosign，自动下载 {COSIGN_VERSION} ({asset}) ...");
    let dest = temp.path().join("cosign");
    download(&format!("{COSIGN_BASE}/{asset}"), &dest)?;
    let actual = sha256_of(&dest).ok_or_else(|| "无法计算 cosign 的 SHA256（缺少 shasum）".to_string())?;
    if actual != expected {
        return Err(format!(
            "cosign 二进制 SHA256 校验失败（期望 {expected}，实际 {actual}）"
        ));
    }
    fs::set_permissions(&dest, fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("无法设置 cosign 可执行权限: {e}"))?;

    if let Some(path) = &cached {
        if let Some(parent) = path.parent() {
            let staged = parent.join(format!(".cosign-{}.tmp", std::process::id()));
            let stored = fs::create_dir_all(parent)
                .ok()
                .and_then(|_| fs::copy(&dest, &staged).ok())
                .and_then(|_| {
                    fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))
                        .map_err(|_| ())
                        .ok()?;
                    fs::rename(&staged, path).ok()
                });
            let _ = fs::remove_file(&staged);
            if stored.is_some() {
                println!("{program}: cosign 已缓存到 {}（后续升级直接复用）", path.display());
                return Ok(path.clone());
            }
            println!(
                "{program}: 无法写入缓存目录 {}，本次使用临时 cosign",
                parent.display()
            );
        }
    }
    Ok(dest)
}

fn self_dir(program: &str) -> Result<PathBuf, String> {
    let exe = env::current_exe().map_err(|e| format!("无法定位自身路径: {e}"))?;
    exe.parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| format!("无法确定 {program} 所在目录"))
}

fn verify_installer(program: &str, cosign: &Path, installer: &Path, bundle: &Path) -> Result<(), String> {
    let status = Command::new(cosign)
        .args([
            "verify-blob",
            "--bundle",
            &bundle.to_string_lossy(),
            "--certificate-identity-regexp",
            COSIGN_IDENTITY_REGEXP,
            "--certificate-oidc-issuer",
            COSIGN_OIDC_ISSUER,
            &installer.to_string_lossy(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| format!("无法启动 cosign: {e}"))?;
    if !status.success() {
        return Err(format!(
            "install.sh 签名校验失败，拒绝执行升级（该 Release 可能早于 cosign 签名启用）"
        ));
    }
    println!("{program}: install.sh cosign 签名校验通过");
    Ok(())
}

pub fn check(u: &Updater) -> ExitCode {
    let latest = match latest_tag(u.tag_prefix) {
        Ok(tag) => tag,
        Err(e) => return fail(u.program, e),
    };
    let remote = &latest[u.tag_prefix.len()..];
    println!("{}: 当前版本: {}", u.program, u.current_version);
    println!("{}: 最新版本: {} ({})", u.program, remote, latest);
    if remote == u.current_version {
        println!("{}: 已是最新版本", u.program);
    } else if semver_key(remote) > semver_key(u.current_version) {
        println!(
            "{}: 有新版本可用，运行 `{} update` 升级",
            u.program, u.program
        );
    } else {
        println!("{}: 本地版本高于线上版本（开发版？）", u.program);
    }
    ExitCode::SUCCESS
}

pub fn run(u: &Updater) -> ExitCode {
    let latest = match latest_tag(u.tag_prefix) {
        Ok(tag) => tag,
        Err(e) => return fail(u.program, e),
    };
    let remote = &latest[u.tag_prefix.len()..];
    println!("{}: 当前版本: {}", u.program, u.current_version);
    println!("{}: 新版本号: {} ({})", u.program, remote, latest);
    let scope = if u.suite { "整套工具" } else { u.program };
    if remote == u.current_version {
        println!("{}: 已是最新版本，仍将重新校验并安装{scope}", u.program);
    }

    let dir = match self_dir(u.program) {
        Ok(dir) => dir,
        Err(e) => return fail(u.program, e),
    };
    println!("{}: 安装目录: {}", u.program, dir.display());

    let temp = match TempDir::create(u.program) {
        Ok(temp) => temp,
        Err(e) => return fail(u.program, e),
    };

    let base = format!("https://github.com/{REPO}/releases/download/{latest}");
    let installer = temp.path().join("install.sh");
    let bundle = temp.path().join("install.sh.sigstore.json");

    if let Err(e) = download(&format!("{base}/install.sh"), &installer) {
        return fail(u.program, e);
    }
    if let Err(e) = download(&format!("{base}/install.sh.sigstore.json"), &bundle) {
        return fail(
            u.program,
            format!("{e}（该 Release 早于 cosign 签名启用，请手动升级到已签名版本）"),
        );
    }

    let cosign = match ensure_cosign(u.program, &temp) {
        Ok(cosign) => cosign,
        Err(e) => return fail(u.program, e),
    };
    if let Err(e) = verify_installer(u.program, &cosign, &installer, &bundle) {
        return fail(u.program, e);
    }

    println!("{}: 执行已验签的安装脚本，升级{scope} ...", u.program);
    let status = Command::new("sh")
        .arg(&installer)
        .args([
            "--dir",
            &dir.to_string_lossy(),
            "--cosign-bin",
            &cosign.to_string_lossy(),
        ])
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status();
    match status {
        Ok(s) if s.success() => {
            println!("{}: 升级完成", u.program);
            ExitCode::SUCCESS
        }
        Ok(s) => fail(
            u.program,
            format!("安装脚本执行失败（退出码 {}），详见上方信息", s.code().unwrap_or(-1)),
        ),
        Err(e) => fail(u.program, format!("无法启动安装脚本: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_key_parses_versions() {
        assert_eq!(semver_key("0.1.13"), Some((0, 1, 13)));
        assert_eq!(semver_key("1.2.3"), Some((1, 2, 3)));
        assert_eq!(semver_key("0.1"), None);
        assert_eq!(semver_key("v0.1.13"), None);
        assert_eq!(semver_key("0.1.x"), None);
    }

    #[test]
    fn parse_latest_tag_picks_max_semver_regardless_of_order() {
        let json = concat!(
            "{\n",
            "  \"tag_name\": \"gengxin-v0.1.11\",\n",
            "  \"tag_name\": \"atom-v0.1.9\",\n",
            "  \"tag_name\": \"gengxin-v0.1.9\",\n",
            "  \"tag_name\": \"gengxin-v0.1.13\",\n",
            "  \"tag_name\": \"gengxin-v0.1.10\",\n",
            "  \"tag_name\": \"gengxin-v0.2.0\"\n",
            "}\n"
        );
        assert_eq!(
            parse_latest_tag(json, "gengxin-v").as_deref(),
            Some("gengxin-v0.2.0")
        );
        assert_eq!(parse_latest_tag(json, "atom-v").as_deref(), Some("atom-v0.1.9"));
        assert_eq!(parse_latest_tag(json, "missing-v"), None);
    }

    #[test]
    fn parse_latest_tag_ignores_prerelease_and_nonsemver() {
        let json = "{\"tag_name\": \"gengxin-v0.1.13\"}\n{\"tag_name\": \"gengxin-v0.1.13-rc1\"}\n";
        assert_eq!(
            parse_latest_tag(json, "gengxin-v").as_deref(),
            Some("gengxin-v0.1.13")
        );
    }

    #[test]
    fn is_executable_checks_regular_files() {
        assert!(is_executable(Path::new("/bin/sh")));
        assert!(!is_executable(Path::new("/etc/hosts")));
        assert!(!is_executable(Path::new("/definitely/not/exist")));
        assert_eq!(
            format!("cosign-{COSIGN_VERSION}-cosign-linux-amd64"),
            "cosign-v3.1.7-cosign-linux-amd64"
        );
    }
}
