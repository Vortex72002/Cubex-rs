use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredIdentityRecord {
    version: u8,
    hw_hash: String,
    pubkey: String,
    sealed_seed: String,
}

#[derive(Clone)]
pub struct LocalIdentity {
    pub public_key_hex: String,
    pub hw_hash: String,
    signing_key: SigningKey,
}

impl std::fmt::Debug for LocalIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalIdentity")
            .field("public_key_hex", &self.public_key_hex)
            .field("hw_hash", &self.hw_hash)
            .finish()
    }
}

#[cfg(target_os = "linux")]
fn read_trimmed_file(path: &str) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(not(target_arch = "wasm32"))]
fn platform_identifiers() -> (String, String, String) {
    let cpu = crate::optimus::detect_host_cpu();
    let cpu_sig = format!("{}:{}:{}", cpu.brand, cpu.physical_cores, cpu.logical_cores);

    #[cfg(target_os = "linux")]
    {
        let machine_id = read_trimmed_file("/etc/machine-id")
            .or_else(|| read_trimmed_file("/var/lib/dbus/machine-id"))
            .unwrap_or_else(|| "linux-machine-fallback".into());
        let board_uuid = read_trimmed_file("/sys/class/dmi/id/product_uuid")
            .or_else(|| read_trimmed_file("/sys/class/dmi/id/board_serial"))
            .or_else(|| read_trimmed_file("/sys/class/dmi/id/board_name"))
            .or_else(|| read_trimmed_file("/etc/hostname"))
            .unwrap_or_else(|| "linux-board-fallback".into());
        return (machine_id, board_uuid, cpu_sig);
    }

    #[cfg(target_os = "macos")]
    {
        let platform_uuid = std::process::Command::new("ioreg")
            .args(["-rd1", "-c", "IOPlatformExpertDevice"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|txt| {
                txt.lines().find_map(|line| {
                    if line.contains("IOPlatformUUID") {
                        line.split('"').nth(3).map(|s| s.trim().to_string())
                    } else {
                        None
                    }
                })
            })
            .unwrap_or_else(|| "macos-uuid-fallback".into());
        let host = std::env::var("HOSTNAME").unwrap_or_else(|_| "macos".into());
        return (platform_uuid, host, cpu_sig);
    }

    #[cfg(target_os = "windows")]
    {
        let machine_guid = std::process::Command::new("reg")
            .args([
                "query",
                r"HKLM\SOFTWARE\Microsoft\Cryptography",
                "/v",
                "MachineGuid",
            ])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|txt| {
                txt.lines()
                    .find(|l| l.contains("MachineGuid"))
                    .and_then(|l| l.split_whitespace().last())
                    .map(|s| s.trim().to_string())
            })
            .or_else(|| std::env::var("COMPUTERNAME").ok())
            .unwrap_or_else(|| "win-guid-fallback".into());
        let smbios_uuid = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "(Get-CimInstance Win32_ComputerSystemProduct).UUID",
            ])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "win-smbios-fallback".into());
        return (machine_guid, smbios_uuid, cpu_sig);
    }

    #[allow(unreachable_code)]
    ("generic-machine".into(), "generic-board".into(), cpu_sig)
}

#[cfg(target_arch = "wasm32")]
fn platform_identifiers() -> (String, String, String) {
    let salt_path = Path::new("/cubex/cubex_data/hw_salt.v1");
    let salt = if let Some(existing) = crate::web_storage::read_str(salt_path) {
        existing
    } else {
        let mut raw = [0u8; 16];
        if let Some(win) = web_sys::window() {
            if let Ok(crypto) = win.crypto() {
                let _ = crypto.get_random_values_with_u8_array(&mut raw);
            } else {
                OsRng.fill_bytes(&mut raw);
            }
        } else {
            OsRng.fill_bytes(&mut raw);
        }
        let hex_salt = hex::encode(raw);
        let _ = crate::web_storage::mkdir_all(Path::new("/cubex/cubex_data"));
        let _ = crate::web_storage::write_str(salt_path, &hex_salt);
        hex_salt
    };

    let (ua, cores, scr) = if let Some(win) = web_sys::window() {
        let nav = win.navigator();
        let ua = nav.user_agent().unwrap_or_default();
        let cores = nav.hardware_concurrency() as u32;
        let scr = win
            .screen()
            .ok()
            .map(|s| {
                format!(
                    "{}x{}",
                    s.width().unwrap_or(0),
                    s.height().unwrap_or(0)
                )
            })
            .unwrap_or_else(|| "0x0".into());
        (ua, cores, scr)
    } else {
        (String::new(), 4, "0x0".into())
    };
    (salt, format!("{scr}:{cores}"), ua)
}

/// Computes a deterministic salted BLAKE3 hardware fingerprint (`cubex-hw-v1`).
pub fn compute_hardware_hash() -> String {
    let (machine_uuid, board_uuid, cpu_sig) = platform_identifiers();
    let payload = format!("cubex-hw-v1|{machine_uuid}|{board_uuid}|{cpu_sig}");
    blake3::hash(payload.as_bytes()).to_hex().to_string()
}

fn seal_mask(hw_hash: &str) -> [u8; 32] {
    let payload = format!("cubex-key-seal-v1|{hw_hash}");
    *blake3::hash(payload.as_bytes()).as_bytes()
}

fn xor_seed(seed: [u8; 32], mask: [u8; 32]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = seed[i] ^ mask[i];
    }
    out
}

fn read_identity_file(path: &Path) -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::fs::read_to_string(path).ok()
    }
    #[cfg(target_arch = "wasm32")]
    {
        crate::web_storage::read_str(path)
    }
}

fn write_identity_file(path: &Path, json: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if std::fs::write(path, json).is_ok() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(parent) = path.parent() {
            let _ = crate::web_storage::mkdir_all(parent);
        }
        let _ = crate::web_storage::write_str(path, json);
    }
}

impl LocalIdentity {
    pub fn load_or_create(cubex_data_dir: &Path) -> Self {
        let hw_hash = compute_hardware_hash();
        Self::load_or_create_with_hw(cubex_data_dir, hw_hash)
    }

    pub fn load_or_create_with_hw(cubex_data_dir: &Path, hw_hash: String) -> Self {
        let key_path = cubex_data_dir.join("identity.key");
        let mask = seal_mask(&hw_hash);

        if let Some(raw) = read_identity_file(&key_path) {
            if let Ok(rec) = serde_json::from_str::<StoredIdentityRecord>(&raw) {
                if rec.version == 1 && rec.hw_hash == hw_hash {
                    if let Ok(sealed) = hex::decode(rec.sealed_seed.trim()) {
                        if sealed.len() == 32 {
                            let mut sealed_arr = [0u8; 32];
                            sealed_arr.copy_from_slice(&sealed);
                            let seed = xor_seed(sealed_arr, mask);
                            let signing_key = SigningKey::from_bytes(&seed);
                            let pk_hex = hex::encode(signing_key.verifying_key().to_bytes());
                            if pk_hex == rec.pubkey {
                                return Self {
                                    public_key_hex: pk_hex,
                                    hw_hash,
                                    signing_key,
                                };
                            }
                        }
                    }
                }
            }
        }

        let mut seed = [0u8; 32];
        OsRng.fill_bytes(&mut seed);
        let signing_key = SigningKey::from_bytes(&seed);
        let public_key_hex = hex::encode(signing_key.verifying_key().to_bytes());
        let sealed_seed = hex::encode(xor_seed(seed, mask));
        let rec = StoredIdentityRecord {
            version: 1,
            hw_hash: hw_hash.clone(),
            pubkey: public_key_hex.clone(),
            sealed_seed,
        };
        if let Ok(json) = serde_json::to_string_pretty(&rec) {
            write_identity_file(&key_path, &json);
        }
        Self {
            public_key_hex,
            hw_hash,
            signing_key,
        }
    }

    /// Signs a challenge from `Cubex-Auth` with the hardware-bound local Ed25519 private key.
    pub fn sign_challenge(&self, display_username: &str, challenge_nonce: &str) -> String {
        let canonical = display_username.trim().to_ascii_lowercase();
        let msg = format!(
            "cubex-challenge-v1|{}|{}|{}",
            canonical,
            self.hw_hash,
            challenge_nonce.trim()
        );
        let sig: Signature = self.signing_key.sign(msg.as_bytes());
        hex::encode(sig.to_bytes())
    }

    /// Short uppercase hex fingerprint badge for UI display.
    pub fn short_fingerprint(&self) -> String {
        self.public_key_hex
            .chars()
            .take(8)
            .collect::<String>()
            .to_ascii_uppercase()
    }

    pub fn verify_challenge_sig(
        pubkey_hex: &str,
        hw_hash: &str,
        display_username: &str,
        challenge_nonce: &str,
        signature_hex: &str,
    ) -> bool {
        let Ok(pk_bytes) = hex::decode(pubkey_hex.trim()) else {
            return false;
        };
        let Ok(pk_arr): Result<[u8; 32], _> = pk_bytes.try_into() else {
            return false;
        };
        let Ok(vk) = VerifyingKey::from_bytes(&pk_arr) else {
            return false;
        };
        let Ok(sig_bytes) = hex::decode(signature_hex.trim()) else {
            return false;
        };
        let Ok(sig) = Signature::from_slice(&sig_bytes) else {
            return false;
        };
        let canonical = display_username.trim().to_ascii_lowercase();
        let msg = format!(
            "cubex-challenge-v1|{}|{}|{}",
            canonical,
            hw_hash,
            challenge_nonce.trim()
        );
        vk.verify_strict(msg.as_bytes(), &sig).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_hash_is_deterministic_and_identity_is_hw_bound() {
        let h1 = compute_hardware_hash();
        let h2 = compute_hardware_hash();
        assert_eq!(h1.len(), 64);
        assert_eq!(h1, h2);

        let dir = std::env::temp_dir().join("cubex_hw_identity_test");
        let _ = std::fs::remove_dir_all(&dir);
        let id1 = LocalIdentity::load_or_create_with_hw(&dir, h1.clone());
        let id2 = LocalIdentity::load_or_create_with_hw(&dir, h1.clone());
        assert_eq!(id1.public_key_hex, id2.public_key_hex);
        assert_eq!(id1.short_fingerprint().len(), 8);

        let sig = id1.sign_challenge("Dream", "nonce_123");
        assert!(LocalIdentity::verify_challenge_sig(
            &id1.public_key_hex,
            &id1.hw_hash,
            "DREAM",
            "nonce_123",
            &sig
        ));
        assert!(!LocalIdentity::verify_challenge_sig(
            &id1.public_key_hex,
            &id1.hw_hash,
            "Dream",
            "wrong_nonce",
            &sig
        ));

        // Mismatched hardware hash invalidates sealed key and rotates identity safely
        let id_other_hw = LocalIdentity::load_or_create_with_hw(&dir, "0".repeat(64));
        assert_ne!(id1.public_key_hex, id_other_hw.public_key_hex);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
