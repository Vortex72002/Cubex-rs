use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct EnginePaths {
    pub project_root: PathBuf,
    pub assets_dir: PathBuf,
    pub builtin_dir: PathBuf,
    pub game_dir: PathBuf,
    pub minetest_dir: PathBuf,
    pub textures_dir: PathBuf,
    pub skins_dir: PathBuf,
    pub worlds_dir: PathBuf,
    pub conf_file: PathBuf,
    pub lua_override_dir: PathBuf,
    pub playit_bin: PathBuf,
    pub playit_managed_bin: PathBuf,
    pub playit_config_dir: PathBuf,
    pub cubex_data_dir: PathBuf,
    pub settings_toml_file: PathBuf,
}

/// Resolve `assets/` across workspace CWD, executable directory, macOS `.app` bundle
/// (`../Resources/assets`), and compile-time manifest fallback.
pub fn resolve_assets_dir_from(
    project_root: &Path,
    exe_dir: Option<&Path>,
    manifest_dir: Option<&Path>,
) -> PathBuf {
    let local = project_root.join("assets");
    if local.is_dir() {
        return local;
    }
    if let Some(dir) = exe_dir {
        let near_exe = dir.join("assets");
        if near_exe.is_dir() {
            return near_exe;
        }
        let mac_bundle_resources = dir.join("..").join("Resources").join("assets");
        if mac_bundle_resources.is_dir() {
            return mac_bundle_resources;
        }
    }
    if let Some(mdir) = manifest_dir {
        let manifest_assets = mdir.join("assets");
        if manifest_assets.is_dir() {
            return manifest_assets;
        }
    }
    local
}

impl EnginePaths {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn resolve() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let minetest_dir = home.join(".minetest");
        let fallback_project = home.join("cubex-project");
        let project_root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let exe_path = std::env::current_exe().ok();
        let exe_dir = exe_path.as_deref().and_then(Path::parent);
        let assets_dir = resolve_assets_dir_from(
            &project_root,
            exe_dir,
            Some(Path::new(env!("CARGO_MANIFEST_DIR"))),
        );

        let builtin_dir = std::env::var_os("CUBEX_BUILTIN_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let local = project_root.join("cubex-engine-src").join("builtin");
                if local.is_dir() {
                    local
                } else {
                    fallback_project.join("cubex-engine-src").join("builtin")
                }
            });

        let game_dir = std::env::var_os("CUBEX_GAME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let mcl = minetest_dir.join("games").join("mineclonia");
                if mcl.is_dir() {
                    mcl
                } else {
                    minetest_dir.join("games").join("cubex")
                }
            });

        let worlds_dir = std::env::var_os("CUBEX_WORLD_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| minetest_dir.join("worlds"));

        let textures_dir = minetest_dir.join("textures");
        let skins_dir = std::env::var_os("CUBEX_SKINS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| assets_dir.join("skins"));
        let conf_file = minetest_dir.join("minetest.conf");
        let lua_override_dir = fallback_project.join("lua_overrides").join("cubex_bridge");
        let cubex_data_dir = minetest_dir.join("cubex_data");
        let settings_toml_file = cubex_data_dir.join("settings.toml");
        let playit_bin_name = if cfg!(target_os = "windows") {
            "playit.exe"
        } else {
            "playit"
        };
        let playit_managed_bin = cubex_data_dir.join("bin").join(playit_bin_name);
        let playit_bin = crate::network::tunnel::resolve_playit_binary(&playit_managed_bin)
            .unwrap_or_else(|| playit_managed_bin.clone());
        let playit_config_dir = home.join(".config").join("playit_gg");

        Self {
            project_root,
            assets_dir,
            builtin_dir,
            game_dir,
            minetest_dir,
            textures_dir,
            skins_dir,
            worlds_dir,
            conf_file,
            lua_override_dir,
            playit_bin,
            playit_managed_bin,
            playit_config_dir,
            cubex_data_dir,
            settings_toml_file,
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn resolve() -> Self {
        let minetest_dir = PathBuf::from("/cubex");
        let cubex_data_dir = minetest_dir.join("cubex_data");
        Self {
            project_root: PathBuf::from("/"),
            assets_dir: PathBuf::from("/assets"),
            builtin_dir: minetest_dir.join("builtin"),
            game_dir: minetest_dir.join("games").join("mineclonia"),
            minetest_dir: minetest_dir.clone(),
            textures_dir: minetest_dir.join("textures"),
            skins_dir: PathBuf::from("/assets/skins"),
            worlds_dir: minetest_dir.join("worlds"),
            conf_file: minetest_dir.join("minetest.conf"),
            lua_override_dir: minetest_dir.join("lua_overrides"),
            playit_bin: cubex_data_dir.join("bin").join("playit"),
            playit_managed_bin: cubex_data_dir.join("bin").join("playit"),
            playit_config_dir: minetest_dir.join("playit_gg"),
            settings_toml_file: cubex_data_dir.join("settings.toml"),
            cubex_data_dir,
        }
    }

    pub fn ensure_dirs(&self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = std::fs::create_dir_all(&self.worlds_dir);
            let _ = std::fs::create_dir_all(&self.textures_dir);
            let _ = std::fs::create_dir_all(&self.skins_dir);
            let _ = std::fs::create_dir_all(&self.cubex_data_dir);
            let _ = std::fs::create_dir_all(&self.playit_config_dir);
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = crate::web_storage::mkdir_all(&self.worlds_dir);
            let _ = crate::web_storage::mkdir_all(&self.textures_dir);
            let _ = crate::web_storage::mkdir_all(&self.skins_dir);
            let _ = crate::web_storage::mkdir_all(&self.cubex_data_dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::resolve_assets_dir_from;

    #[test]
    fn resolve_assets_dir_finds_local_and_macos_app_resources() {
        let base = std::env::temp_dir().join(format!("cubex_paths_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);

        // 1. macOS .app layout: <base>/Cubex-rs.app/Contents/MacOS/../Resources/assets
        let cwd_empty = base.join("empty_cwd");
        let mac_exe_dir = base.join("Cubex-rs.app").join("Contents").join("MacOS");
        let mac_res_assets = base.join("Cubex-rs.app").join("Contents").join("Resources").join("assets");
        std::fs::create_dir_all(&cwd_empty).unwrap();
        std::fs::create_dir_all(&mac_exe_dir).unwrap();
        std::fs::create_dir_all(&mac_res_assets).unwrap();

        let resolved_mac = resolve_assets_dir_from(&cwd_empty, Some(&mac_exe_dir), None);
        assert_eq!(resolved_mac, mac_exe_dir.join("..").join("Resources").join("assets"));

        // 2. Local ./assets takes precedence when present
        let local_assets = cwd_empty.join("assets");
        std::fs::create_dir_all(&local_assets).unwrap();
        let resolved_local = resolve_assets_dir_from(&cwd_empty, Some(&mac_exe_dir), None);
        assert_eq!(resolved_local, local_assets);

        let _ = std::fs::remove_dir_all(&base);
    }
}
