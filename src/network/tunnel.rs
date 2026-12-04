#[cfg(not(target_arch = "wasm32"))]
#[path = "tunnel_native.rs"]
mod native;

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(target_arch = "wasm32")]
mod wasm_stub {
    use parking_lot::Mutex;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    pub const PLAYIT_LINUX_AMD64_URL: &str =
        "https://github.com/playit-cloud/playit-agent/releases/latest/download/playit-linux-amd64";
    pub const PLAYIT_LINUX_AARCH64_URL: &str =
        "https://github.com/playit-cloud/playit-agent/releases/latest/download/playit-linux-aarch64";
    pub const PLAYIT_DARWIN_ARM64_URL: &str =
        "https://github.com/playit-cloud/playit-agent/releases/latest/download/playit-darwin-arm64";
    pub const PLAYIT_MACOS_UNIVERSAL_URL: &str =
        "https://github.com/playit-cloud/playit-agent/releases/latest/download/playit-darwin";
    pub const PLAYIT_WINDOWS_X64_URL: &str =
        "https://github.com/playit-cloud/playit-agent/releases/latest/download/playit-windows-x86_64-signed.exe";

    #[derive(Clone, Default)]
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

    pub fn resolve_playit_binary(_managed_path: &Path) -> Option<PathBuf> {
        None
    }

    pub struct PlayitTunnelManager {
        pub binary: PathBuf,
        pub secret_path: PathBuf,
        pub log_path: PathBuf,
        pub status: Arc<Mutex<TunnelStatus>>,
    }

    impl PlayitTunnelManager {
        pub fn new(
            binary: impl Into<PathBuf>,
            secret_path: impl Into<PathBuf>,
            log_path: impl Into<PathBuf>,
        ) -> Self {
            Self {
                binary: binary.into(),
                secret_path: secret_path.into(),
                log_path: log_path.into(),
                status: Arc::new(Mutex::new(TunnelStatus {
                    status_text: "Browser WebSocket relay mode".into(),
                    binary_installed: false,
                    ..Default::default()
                })),
            }
        }

        pub fn with_managed_install_path(self, _path: impl AsRef<Path>) -> Self {
            self
        }

        pub fn managed_install_path(&self) -> &Path {
            &self.binary
        }

        pub fn has_binary(&self) -> bool {
            false
        }

        pub fn install_agent_async(&self) {}

        pub fn build_args(&self) -> Vec<String> {
            Vec::new()
        }

        pub fn is_running(&self) -> bool {
            false
        }

        pub fn pid(&self) -> Option<u32> {
            None
        }

        pub fn start(&self) -> anyhow::Result<()> {
            anyhow::bail!("playit.gg subprocess tunnels are not available in WebAssembly browsers")
        }

        pub fn stop(&self) {}
    }
}

#[cfg(target_arch = "wasm32")]
pub use wasm_stub::*;
