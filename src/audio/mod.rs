#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use self::native::*;

#[cfg(target_arch = "wasm32")]
mod wasm_stub {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};

    use crate::config::AudioSettings;
    use crate::registry::SoundSpec;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum SoundCategory {
        Master,
        Music,
        Blocks,
        Weather,
        Hostile,
        Friendly,
        Ambient,
        Ui,
    }

    impl SoundCategory {
        pub fn effective_volume(self, settings: &AudioSettings, gain: f32) -> f32 {
            let cat_vol = match self {
                Self::Master => 1.0,
                Self::Music => settings.music,
                Self::Blocks => settings.blocks,
                Self::Weather => settings.weather,
                Self::Hostile => settings.hostile,
                Self::Friendly => settings.friendly,
                Self::Ambient => settings.ambient,
                Self::Ui => settings.blocks.max(0.6),
            };
            (settings.master * cat_vol * gain).clamp(0.0, 2.0)
        }
    }

    pub struct AudioEngine {
        pub sounds: HashMap<String, Vec<PathBuf>>,
    }

    impl AudioEngine {
        pub fn new(_mod_paths: &HashMap<String, PathBuf>, _game_dir: &Path) -> Self {
            Self::empty_silent()
        }

        pub fn new_silent() -> Self {
            Self::empty_silent()
        }

        pub fn empty_silent() -> Self {
            Self {
                sounds: HashMap::new(),
            }
        }

        pub fn has_device(&self) -> bool {
            false
        }

        pub fn sound_count(&self) -> usize {
            0
        }

        pub fn last_played_sound(&self) -> Option<String> {
            None
        }

        pub fn resolve_sound_path(&self, _name: &str) -> Option<PathBuf> {
            None
        }

        pub fn play_named(
            &self,
            _name: &str,
            _gain: f32,
            _pitch: f32,
            _cat: SoundCategory,
            _settings: &AudioSettings,
        ) -> bool {
            false
        }

        pub fn play_ui_click(&self, _settings: &AudioSettings) {}
        pub fn play_pickup(&self, _settings: &AudioSettings) {}
        pub fn play_eat(&self, _settings: &AudioSettings) {}
        pub fn play_ambient(&self, _name: &str, _gain: f32, _settings: &AudioSettings) {}
        pub fn play_footstep(&self, _name: &str, _gain: f32, _settings: &AudioSettings) {}
        pub fn play_node_sound(&self, _spec: &SoundSpec, _cat: SoundCategory, _settings: &AudioSettings) {}
    }

    pub fn scan_all_sounds(
        _mod_paths: &HashMap<String, PathBuf>,
        _game_dir: &Path,
    ) -> HashMap<String, Vec<PathBuf>> {
        HashMap::new()
    }
}

#[cfg(target_arch = "wasm32")]
pub use self::wasm_stub::*;
