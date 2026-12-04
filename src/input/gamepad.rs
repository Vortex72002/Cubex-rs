#[cfg(not(target_arch = "wasm32"))]
#[path = "gamepad_native.rs"]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use self::native::*;

#[cfg(target_arch = "wasm32")]
mod wasm_stub {
    #[derive(Debug, Clone)]
    pub struct ConnectedGamepad {
        pub slot: usize,
        pub id: usize,
        pub name: String,
        pub is_dualsense: bool,
    }

    #[derive(Debug, Clone, Default)]
    pub struct GamepadFrameInput {
        pub slot: usize,
        pub name: String,
        pub is_dualsense: bool,
        pub move_x: f32,
        pub move_y: f32,
        pub look_x: f32,
        pub look_y: f32,
        pub jump: bool,
        pub sneak_held: bool,
        pub mine_held: bool,
        pub place_held: bool,
        pub zoom: bool,
        pub jump_pressed: bool,
        pub sneak_toggled: bool,
        pub sprint_toggled: bool,
        pub inventory_pressed: bool,
        pub camera_toggle_pressed: bool,
        pub hotbar_prev: bool,
        pub hotbar_next: bool,
        pub drop_pressed: bool,
        pub f3_pressed: bool,
        pub pause_pressed: bool,
        pub place_pressed: bool,
        pub ui_up: bool,
        pub ui_down: bool,
        pub ui_left: bool,
        pub ui_right: bool,
        pub ui_confirm: bool,
        pub ui_secondary: bool,
        pub ui_shift: bool,
        pub ui_cancel: bool,
    }

    pub fn apply_radial_deadzone(x: f32, y: f32, deadzone: f32, curve: f32) -> (f32, f32) {
        let dz = deadzone.clamp(0.0, 0.9);
        let mag = (x * x + y * y).sqrt();
        if mag <= dz || mag < 1e-6 {
            return (0.0, 0.0);
        }
        let scaled = ((mag - dz) / (1.0 - dz)).clamp(0.0, 1.0);
        let curved = scaled.powf(curve.max(0.5));
        (
            ((x / mag) * curved).clamp(-1.0, 1.0),
            ((y / mag) * curved).clamp(-1.0, 1.0),
        )
    }

    pub fn is_dualsense_name(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        lower.contains("dualsense")
            || lower.contains("ps5")
            || lower.contains("dualshock")
            || (lower.contains("sony") && lower.contains("wireless controller"))
            || lower.contains("054c")
    }

    #[derive(Default)]
    pub struct GamepadManager {
        connected_cache: Vec<ConnectedGamepad>,
    }

    impl GamepadManager {
        pub fn empty() -> Self {
            Self::default()
        }

        pub fn new() -> Self {
            Self::default()
        }

        pub fn poll(&mut self, _deadzone: f32, _dt: f32) {}

        pub fn connected_gamepads(&self) -> &[ConnectedGamepad] {
            &self.connected_cache
        }

        pub fn frame_for_slot(&self, _slot: usize) -> Option<&GamepadFrameInput> {
            None
        }

        pub fn any_unassigned_start_pressed(&self, _assigned_slots: &[usize]) -> Option<usize> {
            None
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use self::wasm_stub::*;
