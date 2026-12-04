pub mod auth_client;
pub mod invite;
#[cfg(not(target_arch = "wasm32"))]
pub mod lan;
pub mod motd;
pub mod protocol;
pub mod relay;
pub mod servers;
pub mod tunnel;
#[cfg(not(target_arch = "wasm32"))]
pub mod web_client;
#[cfg(target_arch = "wasm32")]
pub mod ws_relay;

#[cfg(not(target_arch = "wasm32"))]
pub use lan::{local_lan_ipv4, DEFAULT_LAN_PORT};
#[cfg(target_arch = "wasm32")]
pub const DEFAULT_LAN_PORT: u16 = 8090;
