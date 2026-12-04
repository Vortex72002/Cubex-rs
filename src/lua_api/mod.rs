#[cfg(not(target_arch = "wasm32"))]
pub mod core_api;
#[cfg(not(target_arch = "wasm32"))]
pub mod mod_loader;
#[cfg(not(target_arch = "wasm32"))]
pub mod noise;
#[cfg(not(target_arch = "wasm32"))]
pub mod userdata;
#[cfg(not(target_arch = "wasm32"))]
mod native_runtime;
#[cfg(not(target_arch = "wasm32"))]
pub use self::core_api::{resolve_craft_recipe, CraftOutput, PendingSoundEvent};
#[cfg(not(target_arch = "wasm32"))]
pub use self::mod_loader::{discover_and_sort_mods, ModSpec};
#[cfg(not(target_arch = "wasm32"))]
pub use self::native_runtime::*;
#[cfg(not(target_arch = "wasm32"))]
pub use self::userdata::{
    cubex_to_lua_pos, drain_player_inventory_for_death, format_death_cause, object_ref_to_lua,
    register_userdata_ctors, ItemStackData, ItemStackUD, ObjectState,
};
#[cfg(not(target_arch = "wasm32"))]
pub use crate::registry::{compute_dig_params, compute_dig_params_with_wear, DigParams};

#[cfg(target_arch = "wasm32")]
mod wasm_compat;
#[cfg(target_arch = "wasm32")]
pub use self::wasm_compat::*;
