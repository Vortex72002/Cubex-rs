use parking_lot::Mutex;
use regex::Regex;
use std::io::{BufRead, BufReader};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread;

use crate::network::invite::encode_invite;

pub const PLAYIT_LINUX_AMD64_URL: &str =
    "https://github.com/playit-cloud/playit-agent/releases/latest/download/playit-linux-amd64";
pub const PLAYIT_LINUX_AARCH64_URL: &str =
    "https://github.com/playit-cloud/playit-agent/releases/latest/download/playit-linux-aarch64";
pub const PLAYIT_DARWIN_ARM64_URL: &str =
    "https://github.com/playit-cloud/playit-agent/releases/latest/download/playit-darwin-arm64";
pub const PLAYIT_MACOS_UNIVERSAL_URL: &str =
    "https://github.com/playit-cloud/playit-agent/releases/latest/download/playit-macos-universal.tar.gz";
pub const PLAYIT_WINDOWS_X64_URL: &str =
    "https://github.com/playit-cloud/playit-agent/releases/latest/download/playit-windows-x86_64.exe";

#[derive(Debug, Clone, Default)]
pub struct TunnelStatus {
    pub running: bool,
    pub public_address: String,
    pub invite_code: String,
    pub claim_url: String,
    pub status_text: String,
    pub logs: Vec<String>,
    pub binary_installed: bool,
    pub installing: bool,
    pub install_error: Option<String>,
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        meta.is_file() && (meta.permissions().mode() & 0o111) != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

/// Auto-locate the `playit` binary in the managed cubex bin directory first, then system `PATH`.
pub fn resolve_playit_binary(managed_path: &Path) -> Option<PathBuf> {
    if is_executable_file(managed_path) {
        return Some(managed_path.to_path_buf());
    }
    let bin_name = if cfg!(target_os = "windows") {
        "playit.exe"
    } else {
        "playit"
    };
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join(bin_name);
            if is_executable_file(&cand) {
                return Some(cand);
            }
        }
    }
    None
}

fn strip_ansi_codes(input: &str) -> String {
    let re = Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]").unwrap();
    re.replace_all(input, "").into_owned()
}

pub(crate) fn parse_tunnel_line_into_status(line: &str, st: &mut TunnelStatus) {
    let clean = strip_ansi_codes(line).trim().to_string();
    if clean.is_empty() {
        return;
    }
    st.logs.push(clean.clone());
    if st.logs.len() > 200 {
        st.logs.remove(0);
    }

    let claim_re = Regex::new(r"(https://playit\.gg/claim/[A-Za-z0-9_\-]+)").unwrap();
    if let Some(cap) = claim_re.captures(&clean) {
        st.claim_url = cap[1].to_string();
        if st.public_address.is_empty() {
            st.status_text = "Claim required — link playit.gg account in browser".into();
        }
    }

    let addr_re = Regex::new(
        r"\b([a-zA-Z0-9][a-zA-Z0-9.\-]*\.(?:ply\.gg|playit\.gg|at\.ply\.gg|joinmc\.link):\d{2,5})\b",
    )
    .unwrap();
    if let Some(cap) = addr_re.captures(&clean) {
        let addr = cap[1].to_string();
        if let Some((h, p_s)) = addr.rsplit_once(':') {
            if let Ok(port) = p_s.parse::<u16>() {
                if let Ok(code) = encode_invite(h, port) {
                    st.public_address = addr.clone();
                    st.invite_code = code.clone();
                    st.status_text = format!("WAN Tunnel Online: {addr}");
                    let info_path = std::env::temp_dir().join("cubex_wan_info.txt");
                    let _ = std::fs::write(
                        info_path,
                        format!("Address: {addr}  |  Invite Code: {code}"),
                    );
                }
            }
        }
    }
}

fn download_url_to_path(url: &str, dest: &Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        if Command::new("curl.exe")
            .args(["-fsSL", "--connect-timeout", "10", "-o"])
            .arg(dest)
            .arg(url)
            .status()
            .is_ok_and(|s| s.success())
        {
            return true;
        }
        let _ = std::fs::remove_file(dest);
        let cmd = format!(
            "Invoke-WebRequest -UseBasicParsing -Uri '{}' -OutFile '{}'",
            url.replace('\'', "''"),
            dest.to_string_lossy().replace('\'', "''")
        );
        Command::new("powershell")
            .args(["-NoProfile", "-Command", &cmd])
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(not(target_os = "windows"))]
    {
        if Command::new("curl")
            .args(["-fsSL", "--connect-timeout", "10", "-o"])
            .arg(dest)
            .arg(url)
            .status()
            .is_ok_and(|s| s.success())
        {
            return true;
        }
        let _ = std::fs::remove_file(dest);
        Command::new("wget")
            .args(["-qO"])
            .arg(dest)
            .arg(url)
            .status()
            .is_ok_and(|s| s.success())
    }
}

fn validate_binary_magic(path: &Path) -> anyhow::Result<()> {
    use std::io::Read;
    let meta = std::fs::metadata(path)?;
    if meta.len() < 1_000_000 {
        anyhow::bail!(
            "Downloaded playit binary unexpectedly small ({} bytes)",
            meta.len()
        );
    }
    let mut hdr = [0u8; 4];
    let mut f = std::fs::File::open(path)?;
    f.read_exact(&mut hdr)?;

    #[cfg(target_os = "linux")]
    if &hdr != b"\x7fELF" {
        anyhow::bail!("Downloaded file is not a valid Linux ELF binary");
    }
    #[cfg(target_os = "macos")]
    {
        let valid_macho = matches!(
            hdr,
            [0xCA, 0xFE, 0xBA, 0xBE]
                | [0xBE, 0xBA, 0xFE, 0xCA]
                | [0xCF, 0xFA, 0xED, 0xFE]
                | [0xFE, 0xED, 0xFA, 0xCF]
                | [0xCE, 0xFA, 0xED, 0xFE]
                | [0xFE, 0xED, 0xFA, 0xCE]
        );
        if !valid_macho {
            anyhow::bail!("Downloaded file is not a valid macOS Mach-O binary");
        }
    }
    #[cfg(target_os = "windows")]
    if &hdr[..2] != b"MZ" {
        anyhow::bail!("Downloaded file is not a valid Windows PE executable");
    }
    Ok(())
}

fn download_playit_agent_for_current_os(target: &Path) -> anyhow::Result<()> {
    let parent = target
        .parent()
        .ok_or_else(|| anyhow::anyhow!("Invalid playit target directory"))?;
    std::fs::create_dir_all(parent)?;
    let tmp = target.with_extension("download.tmp");
    let _ = std::fs::remove_file(&tmp);

    #[cfg(target_os = "macos")]
    {
        let mut installed_direct = false;
        if cfg!(target_arch = "aarch64") && download_url_to_path(PLAYIT_DARWIN_ARM64_URL, &tmp) {
            if validate_binary_magic(&tmp).is_ok() {
                installed_direct = true;
            } else {
                let _ = std::fs::remove_file(&tmp);
            }
        }
        if !installed_direct {
            let tgz = target.with_extension("tar.gz.tmp");
            let extract_dir = target.with_extension("extract.tmp");
            let _ = std::fs::remove_file(&tgz);
            let _ = std::fs::remove_dir_all(&extract_dir);
            if !download_url_to_path(PLAYIT_MACOS_UNIVERSAL_URL, &tgz) {
                let _ = std::fs::remove_file(&tgz);
                anyhow::bail!("Failed to download playit macOS agent archive");
            }
            std::fs::create_dir_all(&extract_dir)?;
            let tar_ok = Command::new("tar")
                .args(["-xzf"])
                .arg(&tgz)
                .arg("-C")
                .arg(&extract_dir)
                .status()
                .is_ok_and(|s| s.success());
            let _ = std::fs::remove_file(&tgz);
            if !tar_ok {
                let _ = std::fs::remove_dir_all(&extract_dir);
                anyhow::bail!("Failed to extract playit-macos-universal.tar.gz");
            }
            let cand = extract_dir.join("playit-macos-universal").join("playit");
            let alt = extract_dir.join("playit");
            let src = if cand.is_file() { cand } else { alt };
            if !src.is_file() {
                let _ = std::fs::remove_dir_all(&extract_dir);
                anyhow::bail!("playit binary missing inside macOS archive");
            }
            std::fs::copy(&src, &tmp)?;
            let _ = std::fs::remove_dir_all(&extract_dir);
            validate_binary_magic(&tmp).inspect_err(|_| {
                let _ = std::fs::remove_file(&tmp);
            })?;
        }
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
        std::fs::rename(&tmp, target)?;
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        if !download_url_to_path(PLAYIT_WINDOWS_X64_URL, &tmp) {
            let _ = std::fs::remove_file(&tmp);
            anyhow::bail!("Failed to download playit-windows-x86_64.exe");
        }
        validate_binary_magic(&tmp).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })?;
        if target.exists() {
            let _ = std::fs::remove_file(target);
        }
        std::fs::rename(&tmp, target)?;
        return Ok(());
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let url = if cfg!(target_arch = "aarch64") {
            PLAYIT_LINUX_AARCH64_URL
        } else {
            PLAYIT_LINUX_AMD64_URL
        };
        if !download_url_to_path(url, &tmp) {
            let _ = std::fs::remove_file(&tmp);
            anyhow::bail!("Failed to download playit agent via curl/wget");
        }
        validate_binary_magic(&tmp).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })?;
        #[cfg(unix)]
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
        std::fs::rename(&tmp, target)?;
        Ok(())
    }
}

pub struct PlayitTunnelManager {
    pub binary: PathBuf,
    pub secret_path: PathBuf,
    pub log_path: PathBuf,
    pub status: Arc<Mutex<TunnelStatus>>,
    managed_install_path: PathBuf,
    resolved_binary: Arc<Mutex<PathBuf>>,
    child: Arc<Mutex<Option<Child>>>,
}

impl PlayitTunnelManager {
    pub fn new(
        binary: impl AsRef<Path>,
        secret_path: impl AsRef<Path>,
        log_path: impl AsRef<Path>,
    ) -> Self {
        let bin = binary.as_ref().to_path_buf();
        let installed = bin.is_file() || resolve_playit_binary(&bin).is_some();
        Self {
            binary: bin.clone(),
            secret_path: secret_path.as_ref().to_path_buf(),
            log_path: log_path.as_ref().to_path_buf(),
            status: Arc::new(Mutex::new(TunnelStatus {
                status_text: "Offline".into(),
                binary_installed: installed,
                ..Default::default()
            })),
            managed_install_path: bin.clone(),
            resolved_binary: Arc::new(Mutex::new(bin)),
            child: Arc::new(Mutex::new(None)),
        }
    }

    pub fn with_managed_install_path(mut self, path: impl AsRef<Path>) -> Self {
        let managed = path.as_ref().to_path_buf();
        let active = resolve_playit_binary(&managed).unwrap_or_else(|| {
            if is_executable_file(&self.binary) {
                self.binary.clone()
            } else {
                managed.clone()
            }
        });
        let installed = active.is_file();
        self.managed_install_path = managed;
        *self.resolved_binary.lock() = active.clone();
        self.binary = active;
        self.status.lock().binary_installed = installed;
        self
    }

    pub fn managed_install_path(&self) -> &Path {
        &self.managed_install_path
    }

    pub fn has_binary(&self) -> bool {
        let current = self.resolved_binary.lock().clone();
        if is_executable_file(&current) {
            self.status.lock().binary_installed = true;
            return true;
        }
        if let Some(found) = resolve_playit_binary(&self.managed_install_path) {
            *self.resolved_binary.lock() = found;
            self.status.lock().binary_installed = true;
            return true;
        }
        self.status.lock().binary_installed = false;
        false
    }

    pub fn install_agent_async(&self) {
        {
            let mut st = self.status.lock();
            if st.installing {
                return;
            }
            st.installing = true;
            st.install_error = None;
            st.status_text = "Downloading playit.gg agent...".into();
        }
        let target = self.managed_install_path.clone();
        let status_arc = self.status.clone();
        let resolved_arc = self.resolved_binary.clone();

        thread::spawn(move || match download_playit_agent_for_current_os(&target) {
            Ok(()) => {
                *resolved_arc.lock() = target.clone();
                let mut st = status_arc.lock();
                st.installing = false;
                st.binary_installed = true;
                st.install_error = None;
                st.status_text = "Agent installed — ready".into();
            }
            Err(e) => {
                let mut st = status_arc.lock();
                st.installing = false;
                st.install_error = Some(e.to_string());
                st.status_text = format!("Install failed: {e}");
            }
        });
    }

    pub fn build_args(&self) -> Vec<String> {
        vec![
            "--secret-path".into(),
            self.secret_path.to_string_lossy().to_string(),
            "--log-path".into(),
            self.log_path.to_string_lossy().to_string(),
        ]
    }

    pub fn is_running(&self) -> bool {
        let mut g = self.child.lock();
        if let Some(ref mut c) = *g {
            match c.try_wait() {
                Ok(None) => return true,
                _ => *g = None,
            }
        }
        false
    }

    pub fn pid(&self) -> Option<u32> {
        self.child.lock().as_ref().map(Child::id)
    }

    pub fn start(&self) -> anyhow::Result<()> {
        if self.is_running() {
            return Ok(());
        }

        let bin = {
            let cur = self.resolved_binary.lock().clone();
            if cur.is_file() {
                cur
            } else if let Some(found) = resolve_playit_binary(&self.managed_install_path) {
                *self.resolved_binary.lock() = found.clone();
                found
            } else {
                cur
            }
        };

        if !bin.is_file() {
            let mut st = self.status.lock();
            st.running = false;
            st.binary_installed = false;
            st.status_text = format!("Missing binary: {}", bin.display());
            anyhow::bail!("playit binary missing at {}", bin.display());
        }

        if let Some(p) = self.secret_path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        if let Some(p) = self.log_path.parent() {
            let _ = std::fs::create_dir_all(p);
        }

        let mut cmd = Command::new(&bin);
        cmd.args(self.build_args())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(unix)]
        unsafe {
            cmd.pre_exec(|| {
                let _ = libc_setpgid();
                Ok(())
            });
        }

        let mut spawned = cmd.spawn()?;
        let stdout = spawned.stdout.take();
        let stderr = spawned.stderr.take();
        *self.child.lock() = Some(spawned);

        {
            let mut st = self.status.lock();
            st.running = true;
            st.binary_installed = true;
            st.public_address.clear();
            st.invite_code.clear();
            st.claim_url.clear();
            st.status_text = "Connecting to playit.gg...".into();
        }

        if let Some(out) = stdout {
            let st_arc = self.status.clone();
            thread::spawn(move || {
                let reader = BufReader::new(out);
                for line in reader.lines().map_while(Result::ok) {
                    let mut st = st_arc.lock();
                    parse_tunnel_line_into_status(&line, &mut st);
                }
            });
        }

        if let Some(err) = stderr {
            let st_arc = self.status.clone();
            thread::spawn(move || {
                let reader = BufReader::new(err);
                for line in reader.lines().map_while(Result::ok) {
                    let mut st = st_arc.lock();
                    parse_tunnel_line_into_status(&line, &mut st);
                }
            });
        }

        Ok(())
    }

    pub fn stop(&self) {
        let child_opt = self.child.lock().take();
        if let Some(mut child) = child_opt {
            #[cfg(unix)]
            {
                let pid = child.id() as i32;
                libc_kill_pg(pid, 15);
                let deadline = std::time::Instant::now() + std::time::Duration::from_millis(350);
                let mut exited = false;
                while std::time::Instant::now() < deadline {
                    match child.try_wait() {
                        Ok(Some(_)) => {
                            exited = true;
                            break;
                        }
                        Ok(None) => std::thread::sleep(std::time::Duration::from_millis(10)),
                        Err(_) => break,
                    }
                }
                if !exited {
                    libc_kill_pg(pid, 9);
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
            #[cfg(not(unix))]
            {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        let mut st = self.status.lock();
        st.running = false;
        st.status_text = "Offline".into();
        st.public_address.clear();
        st.invite_code.clear();
        st.claim_url.clear();
    }
}

impl Drop for PlayitTunnelManager {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(unix)]
fn libc_setpgid() -> i32 {
    unsafe {
        extern "C" {
            fn setpgid(pid: i32, pgid: i32) -> i32;
        }
        setpgid(0, 0)
    }
}

#[cfg(unix)]
fn libc_kill_pg(pgid: i32, sig: i32) -> i32 {
    if pgid <= 0 {
        return -1;
    }
    unsafe {
        extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }
        kill(-pgid, sig)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ansi_stripped_claim_url_and_ply_address() {
        let mut st = TunnelStatus::default();
        parse_tunnel_line_into_status(
            "\x1b[33mClaim link: https://playit.gg/claim/AbCd1234_xy\x1b[0m",
            &mut st,
        );
        assert_eq!(st.claim_url, "https://playit.gg/claim/AbCd1234_xy");

        parse_tunnel_line_into_status(
            "\x1b[32mtunnel active: friends-relay.at.ply.gg:48291 -> 192.168.0.146:30000\x1b[0m",
            &mut st,
        );
        assert_eq!(st.public_address, "friends-relay.at.ply.gg:48291");
        assert!(st.status_text.contains("WAN Tunnel Online:"));
        assert!(st.invite_code.starts_with("CBX-"));
    }

    #[test]
    fn resolve_playit_binary_prefers_managed_executable() {
        let dir = std::env::temp_dir().join("cubex_resolve_playit_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join(if cfg!(target_os = "windows") {
            "playit.exe"
        } else {
            "playit"
        });
        std::fs::write(&bin, b"#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

        assert_eq!(resolve_playit_binary(&bin), Some(bin.clone()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
