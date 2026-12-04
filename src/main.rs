#[cfg(not(target_arch = "wasm32"))]
use anyhow::Result;

#[cfg(not(target_arch = "wasm32"))]
mod desktop_main;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<()> {
    desktop_main::main()
}

#[cfg(target_arch = "wasm32")]
fn main() {}
