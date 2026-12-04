use crate::config::{EngineSettings, MinetestConfig};
use crate::identity::LocalIdentity;
use crate::lua_api::ObjectState;
use crate::network::auth_client::{authenticate_async, resolve_room_async, AuthError};
use crate::network::protocol::{NetPacket, RemotePlayerState};
use crate::network::relay::{PrivateServerSessionInfo, RelayEvent, RelayRole, RelayRoomMeta};
use crate::network::tunnel::PlayitTunnelManager;
use crate::network::ws_relay::WsRelayClient;
use crate::optimus::{detect_host_cpu, OptimusEngine};
use crate::paths::EnginePaths;
use crate::physics::collision::{GameMode, MoveInput, PlayerController};
use crate::physics::raycast::{
    add_drops_to_inventory, raycast_voxel_ex, selected_world_boxes, try_eat_held_food,
    try_interact_or_place, DigController, RaycastHit,
};
use crate::registry::{EngineRegistries, CONTENT_AIR, CONTENT_UNKNOWN};
use crate::render::mesher::mesh_chunk_with_atlas;
use crate::render::{RemotePlayerRenderSnapshot, WgpuRenderer};
use crate::textures::{
    list_available_skins, list_resource_packs, resolve_skin_rgba, ResourcePackInfo, TextureAtlas,
};
use crate::ui::creative_inventory::{render_creative_inventory, CreativeInventoryState};
use crate::ui::death_screen::{render_death_screen, DeathScreenAction};
use crate::ui::formspec::{
    ensure_craft_grid_size, parse_formspec, refresh_craft_preview, render_formspec_interactive,
    FormspecContext, InventoryCursor, ParsedFormspec,
};
use crate::ui::hud::{render_hud_full, BossBarHud, HudTelemetry};
use crate::ui::pause_menu::{render_pause_menu, PauseAction, PauseMenuState};
use crate::ui::private_server::PrivateServerAction;
use crate::ui::theme::{ItemIconCache, McTheme};
use crate::ui::title_screen::{
    render_title_screen_with_atlas, TitleAction, TitleScreenState,
};
use crate::web_catalog::build_web_registries_and_atlas;
use crate::world::dimension::DimensionId;
use crate::world::end_dim::{
    activate_end_exit_portal, ensure_end_columns, generate_end_chunk, EndPalette,
    END_CHUNK_Y_RANGE,
};
use crate::world::light::propagate_world_light;
use crate::world::mapgen::{
    chunk_y_range_for, find_spawn_pos, generate_chunk_for_world, MapgenPalette,
};
use crate::world::mobs::{
    ActiveBossBar, MeleeNativeResult, MobManager, MobParticleKind, MobPlayerInput, NativeMobKind,
};
use crate::world::nether::{
    ensure_nether_columns, generate_nether_chunk, NetherPalette, NETHER_CHUNK_Y_RANGE,
};
use crate::world::persistence::{load_world, save_dimension_chunks, save_world_players};
use crate::world::portal::{
    find_or_build_destination_portal, is_end_exit_portal_node, is_end_portal_node,
    is_nether_portal_node, PortalAxis,
};
use crate::world::{
    create_world_ex, next_default_world_name, scale_portal_coords, Difficulty, Gamerules,
    WorldGenType, WorldInfo, WorldStore,
};
use glam::{IVec3, Mat4, Vec3};
use parking_lot::RwLock;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::platform::web::{EventLoopExtWebSys, WindowAttributesExtWebSys};
use winit::window::{CursorGrabMode, Window, WindowId};

fn js_set_progress(fraction: f32, label: &str) {
    if let Some(win) = web_sys::window() {
        if let Ok(func) = js_sys::Reflect::get(&win, &JsValue::from_str("__cubex_set_progress")) {
            if let Some(f) = func.dyn_ref::<js_sys::Function>() {
                let _ = f.call2(
                    &win,
                    &JsValue::from_f64(fraction as f64),
                    &JsValue::from_str(label),
                );
            }
        }
    }
}

fn js_set_backend(label: &str) {
    if let Some(win) = web_sys::window() {
        if let Ok(func) = js_sys::Reflect::get(&win, &JsValue::from_str("__cubex_set_backend")) {
            if let Some(f) = func.dyn_ref::<js_sys::Function>() {
                let _ = f.call1(&win, &JsValue::from_str(label));
            }
        }
    }
}

fn pointer_locked() -> bool {
    web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.pointer_lock_element())
        .is_some()
}

fn request_canvas_pointer_lock(canvas: Option<&web_sys::HtmlCanvasElement>, win: &Window) {
    if let Some(c) = canvas {
        c.request_pointer_lock();
    }
    let _ = win.set_cursor_grab(CursorGrabMode::Locked);
    win.set_cursor_visible(false);
}

fn exit_pointer_lock(win: &Window) {
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        doc.exit_pointer_lock();
    }
    let _ = win.set_cursor_grab(CursorGrabMode::None);
    win.set_cursor_visible(true);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WebMode {
    Title,
    Playing,
    Paused,
    Inventory,
    Chat,
}

struct ActiveWebFormspec {
    formname: String,
    parsed: ParsedFormspec,
    context_pos: Option<IVec3>,
}

struct WebApp {
    paths: EnginePaths,
    servers_file: std::path::PathBuf,
    settings: EngineSettings,
    config: MinetestConfig,
    registries: Arc<RwLock<EngineRegistries>>,
    atlas: Arc<TextureAtlas>,
    palette: MapgenPalette,
    nether_palette: NetherPalette,
    end_palette: EndPalette,
    optimus: OptimusEngine,
    packs: Vec<ResourcePackInfo>,
    tunnel: PlayitTunnelManager,

    window: Option<Arc<Window>>,
    canvas: Option<web_sys::HtmlCanvasElement>,
    egui_ctx: Option<egui::Context>,
    egui_state: Option<egui_winit::State>,
    theme: Option<McTheme>,
    icon_cache: ItemIconCache,
    renderer: Option<WgpuRenderer>,
    pending_renderer: Rc<RefCell<Option<Result<WgpuRenderer, String>>>>,
    renderer_failed: bool,

    title_state: TitleScreenState,
    pause_state: PauseMenuState,
    creative_state: CreativeInventoryState,
    inv_cursor: InventoryCursor,
    active_formspec: Option<ActiveWebFormspec>,
    formspec_fields: HashMap<String, String>,

    mode: WebMode,
    was_pointer_locked: bool,
    time_of_day: f32,
    start_instant: Instant,
    last_frame_instant: Instant,
    last_save_instant: Instant,
    last_net_send: Instant,
    fps_smooth: f32,
    frame_ms_smooth: f32,

    world: Arc<WorldStore>,
    nether_world: Arc<WorldStore>,
    end_world: Arc<WorldStore>,
    generated_cols: HashSet<(i32, i32)>,
    generated_nether_cols: HashSet<(i32, i32)>,
    generated_end_cols: HashSet<(i32, i32)>,
    panorama_built: bool,
    panorama_center: Vec3,

    player: PlayerController,
    player_state: Arc<RwLock<ObjectState>>,
    dig: DigController,
    keys_down: HashSet<KeyCode>,
    lmb_down: bool,
    lmb_was_down: bool,
    rmb_just_pressed: bool,
    attack_tflp: f32,
    targeted: Option<RaycastHit>,
    third_person: u8,
    chat_messages: Vec<String>,
    chat_draft: String,

    mob_manager: MobManager,
    boss_sync_accum: f32,
    last_synced_destroyed_pillars: u8,
    last_synced_dragon_defeated: bool,

    identity: LocalIdentity,
    ws_relay: Option<WsRelayClient>,
    pending_ws_relay: Rc<RefCell<Option<Result<WsRelayClient, String>>>>,
    relay_info: PrivateServerSessionInfo,
    remote_players: HashMap<String, RemotePlayerState>,
}

fn boss_bar_to_hud(b: ActiveBossBar) -> BossBarHud {
    BossBarHud {
        title: b.title,
        hp: b.hp,
        max_hp: b.max_hp,
        phase_label: b.phase_label,
        color_rgb: b.color_rgb,
    }
}

fn find_surface_y(world: &WorldStore, reg: &EngineRegistries, x: i32, z: i32) -> f32 {
    for y in (0..=96).rev() {
        let (id, _, _) = world.get_node(IVec3::new(x, y, z));
        if reg.get_node_def(id).map(|d| d.walkable).unwrap_or(false) {
            return (y + 1) as f32;
        }
    }
    24.0
}

impl WebApp {
    fn new() -> Self {
        let paths = EnginePaths::resolve();
        let servers_file = paths.cubex_data_dir.join("servers.json");
        let mut settings =
            EngineSettings::load_toml(&paths.settings_toml_file).unwrap_or_default();
        if settings.relay_address.trim().is_empty()
            || settings.relay_address.trim() == "192.168.0.146:30000"
        {
            settings.relay_address = "ws://192.168.0.146:8080".into();
        }
        let config = MinetestConfig::load(&paths.conf_file);
        let (reg, atlas) = build_web_registries_and_atlas();
        let palette = MapgenPalette::from_registries_with_game_dir(&reg, None);
        let nether_palette = NetherPalette::from_registries(&reg);
        let end_palette = EndPalette::from_registries(&reg);
        let registries = Arc::new(RwLock::new(reg));
        let atlas = Arc::new(atlas);

        let cpu_hw = detect_host_cpu();
        let optimus = OptimusEngine::initialize_host(
            cpu_hw,
            settings.optimus_cpu_profile,
            settings.optimus_gpu_profile,
            settings.optimus_cpu_assist,
            settings.optimus_fake_frame,
        );

        let identity = LocalIdentity::load_or_create(&paths.cubex_data_dir);
        let mut title_state = TitleScreenState::new(&paths.worlds_dir, &servers_file);
        title_state.splash = "WebAssembly + WebGPU / WebGL2 Edition!".into();
        title_state.hw_key_fingerprint = identity.short_fingerprint();
        let packs = list_resource_packs(&paths.textures_dir);
        let tunnel = PlayitTunnelManager::new(
            paths.playit_bin.clone(),
            paths.playit_config_dir.join("secret.toml"),
            paths.playit_config_dir.join("playit.log"),
        );

        let world_path = paths.worlds_dir.join("Cubex_Panorama");
        let world = Arc::new(WorldStore::new_for_dimension(
            &world_path,
            1337,
            DimensionId::Overworld,
            WorldGenType::Default,
            Difficulty::Normal,
            Gamerules::default(),
            "Survival",
        ));
        let nether_world = Arc::new(WorldStore::new_for_dimension(
            &world_path,
            1337,
            DimensionId::Nether,
            WorldGenType::Default,
            Difficulty::Normal,
            Gamerules::default(),
            "Survival",
        ));
        let end_world = Arc::new(WorldStore::new_for_dimension(
            &world_path,
            1337,
            DimensionId::End,
            WorldGenType::Default,
            Difficulty::Normal,
            Gamerules::default(),
            "Survival",
        ));

        let player_name = if settings.player_name.trim().is_empty() {
            "WebPlayer".to_string()
        } else {
            settings.player_name.clone()
        };
        let player_state = Arc::new(RwLock::new(ObjectState::new_player(player_name)));

        let now = Instant::now();
        Self {
            paths,
            servers_file,
            settings,
            config,
            registries,
            atlas,
            palette,
            nether_palette,
            end_palette,
            optimus,
            packs,
            tunnel,
            window: None,
            canvas: None,
            egui_ctx: None,
            egui_state: None,
            theme: None,
            icon_cache: ItemIconCache::new(),
            renderer: None,
            pending_renderer: Rc::new(RefCell::new(None)),
            renderer_failed: false,
            title_state,
            pause_state: PauseMenuState::default(),
            creative_state: CreativeInventoryState::default(),
            inv_cursor: InventoryCursor::default(),
            active_formspec: None,
            formspec_fields: HashMap::new(),
            mode: WebMode::Title,
            was_pointer_locked: false,
            time_of_day: 0.36,
            start_instant: now,
            last_frame_instant: now,
            last_save_instant: now,
            last_net_send: now,
            fps_smooth: 60.0,
            frame_ms_smooth: 16.6,
            world,
            nether_world,
            end_world,
            generated_cols: HashSet::new(),
            generated_nether_cols: HashSet::new(),
            generated_end_cols: HashSet::new(),
            panorama_built: false,
            panorama_center: Vec3::new(0.5, 42.0, 0.5),
            player: PlayerController::default(),
            player_state,
            dig: DigController::default(),
            keys_down: HashSet::new(),
            lmb_down: false,
            lmb_was_down: false,
            rmb_just_pressed: false,
            attack_tflp: 0.5,
            targeted: None,
            third_person: 0,
            chat_messages: vec!["§aCubex-rs Web Edition ready.".into()],
            chat_draft: String::new(),
            mob_manager: MobManager::new(1337),
            boss_sync_accum: 0.0,
            last_synced_destroyed_pillars: 0,
            last_synced_dragon_defeated: false,
            identity,
            ws_relay: None,
            pending_ws_relay: Rc::new(RefCell::new(None)),
            relay_info: PrivateServerSessionInfo::default(),
            remote_players: HashMap::new(),
        }
    }

    fn push_chat(&mut self, msg: impl Into<String>) {
        self.chat_messages.push(msg.into());
        if self.chat_messages.len() > 80 {
            let drain_len = self.chat_messages.len() - 80;
            self.chat_messages.drain(..drain_len);
        }
    }

    fn sync_settings_and_skin(&mut self) {
        self.optimus.apply_overrides(
            self.settings.optimus_cpu_profile,
            self.settings.optimus_gpu_profile,
            self.settings.optimus_cpu_assist,
            self.settings.optimus_fake_frame,
        );
        self.config.apply_engine_settings(&self.settings);
        let _ = self.settings.save_toml(&self.paths.settings_toml_file);
        let _ = self.config.save();

        let skins = list_available_skins(&self.paths.skins_dir, &self.atlas.player_skin);
        let resolved = resolve_skin_rgba(&skins, &self.settings.player_skin, &self.atlas.player_skin);
        if let Some(ref mut r) = self.renderer {
            r.set_optimus_config(self.optimus.frame_config());
            r.set_vsync(self.settings.vsync);
            r.set_anisotropy_quality(self.settings.anisotropy_quality);
            r.set_extruded_held_items(self.settings.extruded_held_items);
            r.set_player_skin(0, &self.settings.player_skin, &resolved);
        }
        if let Some(ref ctx) = self.egui_ctx {
            self.title_state
                .icons
                .set_player_skin_rgba(ctx, resolved.as_raw(), resolved.width(), resolved.height());
        }
        self.player_state.write().name = self.settings.player_name.clone();
    }

    #[inline]
    fn world_for_parts<'a>(
        ow: &'a Arc<WorldStore>,
        nw: &'a Arc<WorldStore>,
        ew: &'a Arc<WorldStore>,
        dim: DimensionId,
    ) -> &'a Arc<WorldStore> {
        match dim {
            DimensionId::Overworld => ow,
            DimensionId::Nether => nw,
            DimensionId::End => ew,
        }
    }

    fn generate_column_sync(&mut self, cx: i32, cz: i32, dim: DimensionId) {
        let seed = self.world.seed;
        let reg = self.registries.read();
        let target_world = match dim {
            DimensionId::Overworld => &self.world,
            DimensionId::Nether => &self.nether_world,
            DimensionId::End => &self.end_world,
        };
        let wt = *target_world.world_type.read();
        let (cy_min, cy_max) = match dim {
            DimensionId::Overworld => {
                let yr = chunk_y_range_for(wt);
                (*yr.start(), *yr.end())
            }
            DimensionId::Nether => (*NETHER_CHUNK_Y_RANGE.start(), *NETHER_CHUNK_Y_RANGE.end()),
            DimensionId::End => END_CHUNK_Y_RANGE,
        };
        let mut new_coords = Vec::new();

        for cy in cy_min..=cy_max {
            let cpos = IVec3::new(cx, cy, cz);
            let exists = target_world.chunks.read().contains_key(&cpos);
            if !exists {
                let chunk = match dim {
                    DimensionId::Overworld => {
                        generate_chunk_for_world(cpos, seed, wt, &self.palette, &reg)
                    }
                    DimensionId::Nether => {
                        generate_nether_chunk(cpos, seed, &self.nether_palette, &reg)
                    }
                    DimensionId::End => generate_end_chunk(cpos, seed, &self.end_palette, &reg),
                };
                target_world
                    .chunks
                    .write()
                    .insert(cpos, Arc::new(RwLock::new(chunk)));
                new_coords.push(cpos);
            }
        }
        if !new_coords.is_empty() {
            propagate_world_light(target_world, &new_coords, &reg);
            let mut dq = target_world.dirty_queue.write();
            for cpos in new_coords {
                dq.insert(cpos);
                for d in [
                    IVec3::X,
                    IVec3::NEG_X,
                    IVec3::Z,
                    IVec3::NEG_Z,
                ] {
                    dq.insert(cpos + d);
                }
            }
        }
        match dim {
            DimensionId::Overworld => {
                self.generated_cols.insert((cx, cz));
            }
            DimensionId::Nether => {
                self.generated_nether_cols.insert((cx, cz));
            }
            DimensionId::End => {
                self.generated_end_cols.insert((cx, cz));
            }
        }
    }

    fn build_panorama_preview(&mut self) {
        if self.panorama_built {
            return;
        }
        self.panorama_built = true;
        let sp = find_spawn_pos(self.world.seed, WorldGenType::Default);
        let center_cx = sp.x.div_euclid(16);
        let center_cz = sp.z.div_euclid(16);
        for dz in -2..=2 {
            for dx in -2..=2 {
                self.generate_column_sync(center_cx + dx, center_cz + dz, DimensionId::Overworld);
            }
        }
        let surface_y = {
            let reg = self.registries.read();
            find_surface_y(&self.world, &reg, sp.x, sp.z).max(16.0)
        };
        self.panorama_center = Vec3::new(sp.x as f32 + 0.5, surface_y + 18.0, sp.z as f32 + 0.5);
        self.mesh_dirty_chunks(DimensionId::Overworld, 24);
    }

    fn mesh_dirty_chunks(&mut self, dim: DimensionId, max_chunks: usize) {
        let Some(ref mut r) = self.renderer else {
            return;
        };
        let target_world = match dim {
            DimensionId::Overworld => &self.world,
            DimensionId::Nether => &self.nether_world,
            DimensionId::End => &self.end_world,
        };
        let mut to_mesh: Vec<IVec3> = Vec::with_capacity(max_chunks);
        {
            let mut pq = target_world.priority_dirty_queue.write();
            for cpos in pq.drain() {
                to_mesh.push(cpos);
            }
        }
        if to_mesh.len() < max_chunks {
            let mut dq = target_world.dirty_queue.write();
            let remain = max_chunks - to_mesh.len();
            let pchunk = IVec3::new(
                (self.player.pos.x.floor() as i32).div_euclid(16),
                (self.player.pos.y.floor() as i32).div_euclid(16),
                (self.player.pos.z.floor() as i32).div_euclid(16),
            );
            let mut candidates: Vec<IVec3> = dq.iter().copied().collect();
            candidates.sort_by_key(|c| c.distance_squared(pchunk));
            for cpos in candidates.into_iter().take(remain) {
                dq.remove(&cpos);
                to_mesh.push(cpos);
            }
        }
        if to_mesh.is_empty() {
            return;
        }
        let reg = self.registries.read();
        let smooth = self.settings.smooth_lighting;
        for cpos in to_mesh {
            if let Some(snap) = target_world.snapshot_chunk(cpos) {
                let mesh = mesh_chunk_with_atlas(&snap, &reg, &self.atlas, smooth);
                r.upload_chunk_mesh_for_dimension(mesh, dim);
            }
        }
    }

    fn give_starter_kit_if_empty(&mut self) {
        let ps = self.player_state.write();
        let mut meta = ps.meta.write();
        let main = meta.inventories.entry("main".into()).or_default();
        if main.len() < 36 {
            main.resize(36, Default::default());
        }
        let has_any = main.iter().any(|s| !s.is_empty());
        if !has_any {
            let starter = [
                ("mcl_tools:pick_iron", 1),
                ("mcl_tools:axe_iron", 1),
                ("mcl_tools:shovel_iron", 1),
                ("mcl_tools:sword_iron", 1),
                ("mcl_torches:torch", 32),
                ("mcl_trees:wood_oak", 32),
                ("mcl_core:cobble", 32),
                ("mcl_crafting_table:crafting_table", 1),
                ("mcl_farming:bread", 8),
            ];
            for (idx, &(nm, cnt)) in starter.iter().enumerate() {
                main[idx].name = nm.into();
                main[idx].count = cnt;
            }
        }
    }

    fn save_current_world(&self) {
        if self.mode == WebMode::Title {
            return;
        }
        let reg = self.registries.read();
        {
            let mut ps = self.player_state.write();
            ps.pos = self.player.pos;
            ps.yaw = self.player.yaw;
            ps.pitch = self.player.pitch;
            ps.hp = self.player.hp;
            ps.hunger = self.player.hunger;
            ps.wield_index = self.player.selected_slot;
            ps.dimension = self.player.dimension;
        }
        let ps_guard = self.player_state.read();
        let _ = save_world_players(&self.world, &reg, &[&*ps_guard]);
        let _ = save_dimension_chunks(&self.nether_world, &reg);
        let _ = save_dimension_chunks(&self.end_world, &reg);
    }

    fn enter_world(&mut self, info: WorldInfo, spawn_override: Option<Vec3>) {
        self.save_current_world();
        let world = Arc::new(WorldStore::new_for_dimension(
            &info.path,
            info.seed,
            DimensionId::Overworld,
            info.world_type,
            info.difficulty,
            info.gamerules.clone(),
            info.gamemode.clone(),
        ));

        let nether = Arc::new(WorldStore::new_for_dimension(
            &info.path,
            info.seed,
            DimensionId::Nether,
            info.world_type,
            info.difficulty,
            info.gamerules.clone(),
            info.gamemode.clone(),
        ));

        let end_world = Arc::new(WorldStore::new_for_dimension(
            &info.path,
            info.seed,
            DimensionId::End,
            info.world_type,
            info.difficulty,
            info.gamerules.clone(),
            info.gamemode.clone(),
        ));

        self.world = world;
        self.nether_world = nether;
        self.end_world = end_world;
        self.generated_cols.clear();
        self.generated_nether_cols.clear();
        self.generated_end_cols.clear();
        self.mob_manager = MobManager::new(info.seed);
        self.boss_sync_accum = 0.0;
        self.last_synced_destroyed_pillars = 0;
        self.last_synced_dragon_defeated = false;
        if let Some(ref mut r) = self.renderer {
            let reg = self.registries.read();
            let _ = r.prune_distant_chunks_for_dimension(DimensionId::Overworld, &[(0, 0)], -1);
            let _ = r.prune_distant_chunks_for_dimension(DimensionId::Nether, &[(0, 0)], -1);
            let _ = r.prune_distant_chunks_for_dimension(DimensionId::End, &[(0, 0)], -1);
            r.update_entities(&[], &reg, &self.atlas);
            r.update_nether_entities(&[], &reg, &self.atlas);
            r.update_end_entities(&[], &reg, &self.atlas);
            r.update_dimension_beams(DimensionId::Overworld, &[]);
            r.update_dimension_beams(DimensionId::Nether, &[]);
            r.update_dimension_beams(DimensionId::End, &[]);
        }

        let mut loaded_player = None;
        {
            let reg = self.registries.read();
            let mut ps = self.player_state.write();
            *ps = ObjectState::new_player(self.settings.player_name.clone());
            if let Ok(saved) = load_world(&self.world, &reg, Some(&mut ps)) {
                loaded_player = saved.player;
            }
            let _ = load_world(&self.nether_world, &reg, None);
            let _ = load_world(&self.end_world, &reg, None);
        }

        self.player = PlayerController::default();
        self.player.gamemode = if info.gamemode.eq_ignore_ascii_case("creative") {
            GameMode::Creative
        } else if info.gamemode.eq_ignore_ascii_case("spectator") {
            GameMode::Spectator
        } else {
            GameMode::Survival
        };
        if let Some(sp) = spawn_override {
            self.player.pos = sp;
        } else if let Some(ref pp) = loaded_player {
            self.player.pos = Vec3::new(pp.pos[0], pp.pos[1], pp.pos[2]);
            self.player.yaw = pp.yaw;
            self.player.pitch = pp.pitch;
            self.player.hp = pp.hp.max(1);
            self.player.hunger = pp.hunger;
            self.player.selected_slot = pp.wield_index.min(8);
            self.player.dimension = pp.dimension;
        } else {
            let sp = find_spawn_pos(info.seed, info.world_type);
            let scx = sp.x.div_euclid(16);
            let scz = sp.z.div_euclid(16);
            for dz in -1..=1 {
                for dx in -1..=1 {
                    self.generate_column_sync(scx + dx, scz + dz, DimensionId::Overworld);
                }
            }
            let sy = {
                let reg = self.registries.read();
                find_surface_y(&self.world, &reg, sp.x, sp.z)
            };
            self.player.pos = Vec3::new(sp.x as f32 + 0.5, sy + 0.5, sp.z as f32 + 0.5);
        }

        if loaded_player.is_none() {
            self.give_starter_kit_if_empty();
        } else if self.player.dimension == DimensionId::Nether {
            let pcx = (self.player.pos.x / 16.0).floor() as i32;
            let pcz = (self.player.pos.z / 16.0).floor() as i32;
            let reg = self.registries.read();
            let _ = ensure_nether_columns(
                &self.nether_world,
                pcx,
                pcz,
                2,
                self.nether_world.seed,
                &self.nether_palette,
                &reg,
            );
            for dz in -2..=2 {
                for dx in -2..=2 {
                    self.generated_nether_cols.insert((pcx + dx, pcz + dz));
                }
            }
        } else if self.player.dimension == DimensionId::End {
            let pcx = (self.player.pos.x / 16.0).floor() as i32;
            let pcz = (self.player.pos.z / 16.0).floor() as i32;
            let reg = self.registries.read();
            let _ = ensure_end_columns(
                &self.end_world,
                pcx,
                pcz,
                2,
                self.end_world.seed,
                &self.end_palette,
                &reg,
            );
            for dz in -2..=2 {
                for dx in -2..=2 {
                    self.generated_end_cols.insert((pcx + dx, pcz + dz));
                }
            }
        }
        self.dig.reset();
        self.active_formspec = None;
        self.mode = WebMode::Playing;
        self.last_save_instant = Instant::now();
        self.last_frame_instant = Instant::now();

        let pcx = (self.player.pos.x.floor() as i32).div_euclid(16);
        let pcz = (self.player.pos.z.floor() as i32).div_euclid(16);
        let dim = self.player.dimension;
        for dz in -2..=2 {
            for dx in -2..=2 {
                self.generate_column_sync(pcx + dx, pcz + dz, dim);
            }
        }
        self.mesh_dirty_chunks(dim, 24);
        self.sync_settings_and_skin();
        if let Some(ref win) = self.window {
            request_canvas_pointer_lock(self.canvas.as_ref(), win);
        }
    }

    fn return_to_title(&mut self) {
        self.save_current_world();
        if let Some(mut ws) = self.ws_relay.take() {
            ws.send_leave(&self.settings.player_name);
        }
        self.remote_players.clear();
        self.relay_info = PrivateServerSessionInfo::default();
        self.active_formspec = None;
        self.keys_down.clear();
        self.lmb_down = false;
        self.mode = WebMode::Title;
        self.title_state.refresh_worlds(&self.paths.worlds_dir);
        if let Some(ref win) = self.window {
            exit_pointer_lock(win);
        }
    }

    fn open_inventory_ui(&mut self) {
        if self.player.gamemode == GameMode::Creative {
            let reg = self.registries.read();
            self.creative_state.ensure_synced(&reg);
        } else {
            let ps = self.player_state.read();
            let reg = self.registries.read();
            ensure_craft_grid_size(&ps.meta, 4);
            refresh_craft_preview(&ps.meta, &reg);
            let raw = "formspec_version[4]size[11.75,9.6]label[2.25,0.35;Crafting]list[current_player;craft;2.25,0.75;2,2;0]image[5.0,1.35;1.25,1.0;gui_crafting_arrow.png]list[current_player;craftpreview;6.6,1.35;1,1;]label[0.375,3.4;Inventory]list[current_player;main;0.375,3.8;9,3;9]list[current_player;main;0.375,7.85;9,1;0]listring[current_player;main]listring[current_player;craft]button_exit[9.0,0.75;2.2,0.8;close;Done]";
            self.active_formspec = Some(ActiveWebFormspec {
                formname: "cubex:inventory".into(),
                parsed: parse_formspec(raw),
                context_pos: None,
            });
        }
        self.mode = WebMode::Inventory;
        self.keys_down.clear();
        self.lmb_down = false;
        if let Some(ref win) = self.window {
            exit_pointer_lock(win);
        }
    }

    fn handle_private_server_action(&mut self, act: PrivateServerAction) {
        match act {
            PrivateServerAction::None => {}
            PrivateServerAction::ApplySettings => {
                self.sync_settings_and_skin();
            }
            PrivateServerAction::InstallPlayitAgent
            | PrivateServerAction::StartTunnel
            | PrivateServerAction::StopTunnel => {}
            PrivateServerAction::HostRoom {
                relay_addr,
                secret,
                room_password,
            } => {
                self.settings.relay_address = relay_addr.clone();
                self.settings.relay_secret = secret.clone();
                self.sync_settings_and_skin();

                let (seed, wt_str, spawn_pos) = if self.mode != WebMode::Title {
                    (
                        self.world.seed,
                        self.world.world_type.read().as_str().to_string(),
                        Some([self.player.pos.x, self.player.pos.y, self.player.pos.z]),
                    )
                } else if let Some(w) = self.title_state.worlds.get(self.title_state.selected_world)
                {
                    (w.seed, w.world_type.as_str().to_string(), None)
                } else {
                    (1337, self.settings.world_gen_type.as_str().to_string(), None)
                };

                let meta = RelayRoomMeta {
                    seed,
                    world_type: wt_str,
                    spawn_pos,
                    host_name: self.settings.player_name.clone(),
                };
                let pname = self.settings.player_name.clone();
                let auth_url = self.settings.auth_server_url.trim().to_string();
                let identity = self.identity.clone();
                let pending = self.pending_ws_relay.clone();
                self.ws_relay = None;
                self.relay_info.connecting = true;
                self.relay_info.error_msg = None;
                self.relay_info.status_msg = if auth_url.is_empty() {
                    format!("Connecting WebSocket {relay_addr}...")
                } else {
                    format!("Authenticating & hosting on {relay_addr}...")
                };
                wasm_bindgen_futures::spawn_local(async move {
                    let token = if auth_url.is_empty() {
                        None
                    } else {
                        match authenticate_async(auth_url, pname.clone(), identity).await {
                            Ok(tok) => Some(tok),
                            Err(AuthError::UsernameClaimed(msg))
                            | Err(AuthError::Banned(msg)) => {
                                *pending.borrow_mut() = Some(Err(msg));
                                return;
                            }
                            Err(AuthError::Network(_)) | Err(AuthError::InvalidResponse(_)) => None,
                        }
                    };
                    let res = WsRelayClient::connect_host_with_auth(
                        &relay_addr,
                        &secret,
                        &room_password,
                        &pname,
                        meta,
                        token.as_ref(),
                    )
                    .map_err(|e| format!("Host failed: {e}"));
                    *pending.borrow_mut() = Some(res);
                });
            }
            PrivateServerAction::EnterHostedWorld => {
                if let Some(w) = self
                    .title_state
                    .worlds
                    .get(self.title_state.selected_world)
                    .cloned()
                {
                    self.enter_world(w, None);
                } else {
                    let wname = next_default_world_name(&self.paths.worlds_dir);
                    if let Ok(w) = create_world_ex(
                        &self.paths.worlds_dir,
                        &wname,
                        "Survival",
                        1337,
                        self.settings.world_gen_type,
                        self.settings.difficulty,
                        self.settings.gamerules.clone(),
                    ) {
                        self.title_state.refresh_worlds(&self.paths.worlds_dir);
                        self.enter_world(w, None);
                    }
                }
            }
            PrivateServerAction::StopRoom => {
                if let Some(mut ws) = self.ws_relay.take() {
                    ws.send_leave(&self.settings.player_name);
                }
                self.remote_players.clear();
                self.relay_info = PrivateServerSessionInfo::default();
            }
            PrivateServerAction::JoinRoom {
                relay_addr,
                code,
                room_password,
            } => {
                if !relay_addr.trim().is_empty() {
                    self.settings.relay_address = relay_addr.clone();
                    self.sync_settings_and_skin();
                }
                let pname = self.settings.player_name.clone();
                let auth_url = self.settings.auth_server_url.trim().to_string();
                let default_relay = self.settings.relay_address.trim().to_string();
                let identity = self.identity.clone();
                let pending = self.pending_ws_relay.clone();
                self.ws_relay = None;
                self.relay_info.connecting = true;
                self.relay_info.error_msg = None;
                self.relay_info.status_msg = if relay_addr.trim().is_empty() {
                    format!("Looking up room CBX-{code} & authenticating...")
                } else {
                    format!("Joining WebSocket room CBX-{code}...")
                };
                wasm_bindgen_futures::spawn_local(async move {
                    let target_relay = if !relay_addr.trim().is_empty() {
                        relay_addr.trim().to_string()
                    } else if !auth_url.is_empty() {
                        match resolve_room_async(auth_url.clone(), code.clone()).await {
                            Ok(ep) => ep,
                            Err(e) => {
                                *pending.borrow_mut() = Some(Err(format!("{e}")));
                                return;
                            }
                        }
                    } else if !default_relay.is_empty() {
                        default_relay
                    } else {
                        *pending.borrow_mut() = Some(Err(
                            "No relay address or Auth Server URL configured".into(),
                        ));
                        return;
                    };

                    let token = if auth_url.is_empty() {
                        None
                    } else {
                        match authenticate_async(auth_url, pname.clone(), identity).await {
                            Ok(tok) => Some(tok),
                            Err(AuthError::UsernameClaimed(msg))
                            | Err(AuthError::Banned(msg)) => {
                                *pending.borrow_mut() = Some(Err(msg));
                                return;
                            }
                            Err(AuthError::Network(_)) | Err(AuthError::InvalidResponse(_)) => None,
                        }
                    };

                    let res = WsRelayClient::connect_join_with_auth(
                        &target_relay,
                        &code,
                        &room_password,
                        &pname,
                        token.as_ref(),
                    )
                    .map_err(|e| format!("Join failed: {e}"));
                    *pending.borrow_mut() = Some(res);
                });
            }
        }
    }

    fn poll_ws_relay(&mut self) {
        if let Some(outcome) = self.pending_ws_relay.borrow_mut().take() {
            match outcome {
                Ok(cli) => {
                    self.relay_info = cli.session_info();
                    self.ws_relay = Some(cli);
                }
                Err(msg) => {
                    self.relay_info.connecting = false;
                    self.relay_info.error_msg = Some(msg.clone());
                    self.relay_info.status_msg = msg;
                }
            }
        }
        let Some(mut cli) = self.ws_relay.take() else {
            return;
        };
        let events = cli.poll_events();
        self.relay_info = cli.session_info();

        let mut welcome_info: Option<(u64, String, Option<[f32; 3]>)> = None;
        let mut peer_joined_name: Option<String> = None;
        let mut block_edits: Vec<(DimensionId, IVec3, String, u8, u8)> = Vec::new();
        let mut chats: Vec<String> = Vec::new();
        let mut closed = false;

        for ev in events {
            match ev {
                RelayEvent::PeerJoined { player_name, .. } => {
                    peer_joined_name = Some(player_name.clone());
                    chats.push(format!("§e{player_name} joined the Private Room"));
                }
                RelayEvent::PeerLeft { peer, .. } => {
                    chats.push(format!("§7Peer {peer} left"));
                }
                RelayEvent::RoomClosed => {
                    chats.push("§cHost closed the Private Room".into());
                    closed = true;
                }
                RelayEvent::Packet(pkt) => match pkt {
                    NetPacket::Welcome {
                        seed,
                        world_type,
                        spawn_pos,
                        ..
                    } => {
                        welcome_info = Some((seed, world_type, spawn_pos));
                    }
                    NetPacket::PlayerMove {
                        player_name,
                        x,
                        y,
                        z,
                        yaw,
                        pitch,
                        swinging,
                        sneaking,
                        sprinting,
                        held_item,
                        dimension,
                    } => {
                        if player_name != self.settings.player_name {
                            self.remote_players.insert(
                                player_name.clone(),
                                RemotePlayerState {
                                    player_name,
                                    x,
                                    y,
                                    z,
                                    yaw,
                                    pitch,
                                    swinging,
                                    sneaking,
                                    sprinting,
                                    held_item,
                                    dimension,
                                },
                            );
                        }
                    }
                    NetPacket::PlayerLeave { player_name } => {
                        self.remote_players.remove(&player_name);
                        chats.push(format!("§7{player_name} left the game"));
                    }
                    NetPacket::BlockEdit {
                        x,
                        y,
                        z,
                        node_name,
                        param1,
                        param2,
                        dimension,
                    } => {
                        block_edits.push((dimension, IVec3::new(x, y, z), node_name, param1, param2));
                    }
                    NetPacket::BlockSet { x, y, z, node_name } => {
                        block_edits.push((
                            DimensionId::Overworld,
                            IVec3::new(x, y, z),
                            node_name,
                            0,
                            0,
                        ));
                    }
                    NetPacket::BossState {
                        dimension,
                        boss_name,
                        hp,
                        max_hp,
                        x,
                        y,
                        z,
                        yaw,
                        phase,
                        defeated,
                    } => {
                        self.mob_manager.apply_remote_boss_state(
                            dimension,
                            &boss_name,
                            hp,
                            max_hp,
                            Vec3::new(x, y, z),
                            yaw,
                            phase,
                            defeated,
                        );
                        if defeated && dimension == DimensionId::End {
                            let reg = self.registries.read();
                            let changed = activate_end_exit_portal(&self.end_world, &reg);
                            for bp in changed {
                                self.end_world.mark_priority_dirty_with_neighbors(bp);
                            }
                            self.last_synced_dragon_defeated = true;
                        }
                    }
                    NetPacket::CrystalDestroyed { pillar_idx } => {
                        let _ = self.mob_manager.destroy_crystal_by_pillar(pillar_idx);
                        self.last_synced_destroyed_pillars = self.mob_manager.destroyed_pillars;
                    }
                    NetPacket::MobSnapshot { dimension, mobs } => {
                        if cli.role != RelayRole::Host {
                            self.mob_manager.apply_remote_mob_snapshots(dimension, &mobs);
                        }
                    }
                    NetPacket::Chat { sender, message } => {
                        chats.push(format!("<{sender}> {message}"));
                    }
                    _ => {}
                },
            }
        }

        if let Some(ref _joined) = peer_joined_name {
            if self.mode != WebMode::Title {
                let held_item = {
                    let ps = self.player_state.read();
                    let meta = ps.meta.read();
                    meta.inventories
                        .get("main")
                        .and_then(|v| v.get(self.player.selected_slot.min(8)))
                        .map(|s| s.name.clone())
                        .unwrap_or_default()
                };
                cli.send_player_move(&RemotePlayerState {
                    player_name: self.settings.player_name.clone(),
                    x: self.player.pos.x,
                    y: self.player.pos.y,
                    z: self.player.pos.z,
                    yaw: self.player.yaw,
                    pitch: self.player.pitch,
                    swinging: false,
                    sneaking: self.player.is_sneaking,
                    sprinting: self.player.is_sprinting,
                    held_item,
                    dimension: self.player.dimension,
                });
            }
        }

        if let Some((seed, wt_str, sp)) = welcome_info {
            let wt = WorldGenType::from_str(&wt_str);
            let wpath = self
                .paths
                .worlds_dir
                .join(format!("Remote_CBX_{}", self.relay_info.room_code));
            let info = WorldInfo {
                name: format!("Remote CBX-{}", self.relay_info.room_code),
                path: wpath,
                gamemode: "Survival".into(),
                seed,
                world_type: wt,
                difficulty: Difficulty::Normal,
                gamerules: Gamerules::default(),
            };
            let spawn_v = sp.map(|a| Vec3::new(a[0], a[1], a[2]));
            self.enter_world(info, spawn_v);
            self.push_chat(format!("§aConnected to room CBX-{}", self.relay_info.room_code));
        }

        if !block_edits.is_empty() && self.mode != WebMode::Title {
            let reg = self.registries.read();
            let mut touched: Vec<(DimensionId, IVec3)> = Vec::new();
            for (bdim, pos, node_name, param1, param2) in block_edits {
                let id = if node_name == "air" || node_name.is_empty() {
                    CONTENT_AIR
                } else {
                    let cid = reg.get_content_id(&node_name);
                    if cid == CONTENT_UNKNOWN {
                        CONTENT_AIR
                    } else {
                        cid
                    }
                };
                let target_world = Self::world_for_parts(&self.world, &self.nether_world, &self.end_world, bdim);
                target_world.set_node(pos, id, param1, param2);
                touched.push((bdim, pos));
            }
            drop(reg);
            if let Some(ref mut r) = self.renderer {
                let reg = self.registries.read();
                for (bdim, pos) in touched {
                    let target_world = Self::world_for_parts(&self.world, &self.nether_world, &self.end_world, bdim);
                    r.relight_and_remesh_at(
                        target_world,
                        pos,
                        &reg,
                        &self.atlas,
                        self.settings.smooth_lighting,
                    );
                }
            }
        }

        for c in chats {
            self.push_chat(c);
        }

        if !closed {
            self.ws_relay = Some(cli);
        } else {
            self.relay_info = PrivateServerSessionInfo::default();
        }
    }

    fn step_gameplay(&mut self, dt: f32) {
        // Check pointer lock loss -> Pause smoothly
        let locked_now = pointer_locked();
        if self.mode == WebMode::Playing && self.was_pointer_locked && !locked_now {
            self.mode = WebMode::Paused;
            self.keys_down.clear();
            self.lmb_down = false;
            if let Some(ref win) = self.window {
                let _ = win.set_cursor_grab(CursorGrabMode::None);
                win.set_cursor_visible(true);
            }
        }
        self.was_pointer_locked = locked_now;

        if self.mode != WebMode::Playing {
            self.rmb_just_pressed = false;
            return;
        }

        // Advance day/night cycle subtly
        self.time_of_day = (self.time_of_day + dt / 1200.0).fract();

        // Stream chunks around player within per-frame budget
        let dim = self.player.dimension;
        let pcx = (self.player.pos.x.floor() as i32).div_euclid(16);
        let pcz = (self.player.pos.z.floor() as i32).div_euclid(16);
        let r_chunks = (self.settings.render_distance_chunks as i32).clamp(3, 10);
        let gen_limit = if self.optimus.cpu_assist_active() { 2 } else { 1 };
        let mut generated = 0usize;
        'col_loop: for rad in 0..=r_chunks {
            for dz in -rad..=rad {
                for dx in -rad..=rad {
                    if dx.abs().max(dz.abs()) != rad {
                        continue;
                    }
                    let col = (pcx + dx, pcz + dz);
                    let already = match dim {
                        DimensionId::Overworld => self.generated_cols.contains(&col),
                        DimensionId::Nether => self.generated_nether_cols.contains(&col),
                        DimensionId::End => self.generated_end_cols.contains(&col),
                    };
                    if !already {
                        self.generate_column_sync(col.0, col.1, dim);
                        generated += 1;
                        if generated >= gen_limit {
                            break 'col_loop;
                        }
                    }
                }
            }
        }
        let max_mesh = self.optimus.current_max_uploads().clamp(2, 8);
        self.mesh_dirty_chunks(dim, max_mesh);
        if let Some(ref mut r) = self.renderer {
            let _ = r.prune_distant_chunks_for_dimension(dim, &[(pcx, pcz)], r_chunks + 2);
            let budget_mb = self.optimus.gpu.vram_budget_mb;
            if budget_mb > 0 {
                let _ = r.evict_chunks_for_vram_budget(
                    dim,
                    self.player.pos,
                    budget_mb * 1024 * 1024,
                );
            }
        }

        // Physics & Movement
        let input = MoveInput {
            forward: self.keys_down.contains(&KeyCode::KeyW),
            backward: self.keys_down.contains(&KeyCode::KeyS),
            left: self.keys_down.contains(&KeyCode::KeyA),
            right: self.keys_down.contains(&KeyCode::KeyD),
            jump: self.keys_down.contains(&KeyCode::Space),
            sneak: self.keys_down.contains(&KeyCode::ShiftLeft)
                || self.keys_down.contains(&KeyCode::ShiftRight),
            sprint: self.keys_down.contains(&KeyCode::ControlLeft)
                || self.keys_down.contains(&KeyCode::ControlRight),
            zoom: self.keys_down.contains(&KeyCode::KeyC),
            analog_x: 0.0,
            analog_y: 0.0,
        };
        let active_world = match dim {
            DimensionId::Overworld => &self.world,
            DimensionId::Nether => &self.nether_world,
            DimensionId::End => &self.end_world,
        };
        {
            let reg = self.registries.read();
            let _ = self
                .player
                .step(dt, &input, active_world, &reg, &self.settings);
        }

        // Portal charge & 3-dimension teleportation
        self.player.portal_cooldown = (self.player.portal_cooldown - dt).max(0.0);
        self.player.portal_warp_flash = (self.player.portal_warp_flash - dt * 1.4).max(0.0);
        if !self.player.is_dead {
            let p_feet = IVec3::new(
                self.player.pos.x.floor() as i32,
                (self.player.pos.y + 0.1).floor() as i32,
                self.player.pos.z.floor() as i32,
            );
            let p_eye = IVec3::new(
                self.player.pos.x.floor() as i32,
                (self.player.pos.y + 1.3).floor() as i32,
                self.player.pos.z.floor() as i32,
            );
            let reg = self.registries.read();
            let cur_w = Self::world_for_parts(&self.world, &self.nether_world, &self.end_world, self.player.dimension);
            let (nid_f, _, p2_f) = cur_w.get_node(p_feet);
            let (nid_e, _, p2_e) = cur_w.get_node(p_eye);
            let in_nether = is_nether_portal_node(nid_f, &reg) || is_nether_portal_node(nid_e, &reg);
            let in_end = is_end_portal_node(nid_f, &reg) || is_end_portal_node(nid_e, &reg);
            let in_exit =
                is_end_exit_portal_node(nid_f, &reg) || is_end_exit_portal_node(nid_e, &reg);
            let f_is_nether = is_nether_portal_node(nid_f, &reg);
            drop(reg);
            if in_nether || in_end || in_exit {
                if self.player.portal_cooldown <= 0.0 {
                    let rate = if in_end || in_exit || self.player.gamemode == GameMode::Creative {
                        1.0 / 0.25
                    } else {
                        1.0 / 2.5
                    };
                    self.player.portal_charge = (self.player.portal_charge + dt * rate).min(1.0);
                    self.player.portal_warp_flash = self
                        .player
                        .portal_warp_flash
                        .max(0.35 + self.player.portal_charge * 0.65);
                    if self.player.portal_charge >= 1.0 {
                        let wt = *self.world.world_type.read();
                        if in_exit {
                            self.player.dimension = DimensionId::Overworld;
                            let sp = find_spawn_pos(self.world.seed, wt);
                            self.generate_column_sync(
                                sp.x.div_euclid(16),
                                sp.z.div_euclid(16),
                                DimensionId::Overworld,
                            );
                            let reg_s = self.registries.read();
                            let sy = find_surface_y(&self.world, &reg_s, sp.x, sp.z);
                            self.player.pos =
                                Vec3::new(sp.x as f32 + 0.5, sy + 0.5, sp.z as f32 + 0.5);
                        } else if in_end {
                            for dz in -2..=2 {
                                for dx in -2..=2 {
                                    self.generate_column_sync(dx, 2 + dz, DimensionId::End);
                                }
                            }
                            self.player.dimension = DimensionId::End;
                            self.player.pos = Vec3::new(0.5, 57.2, 42.5);
                        } else {
                            let axis = if f_is_nether {
                                PortalAxis::from_param2(p2_f)
                            } else {
                                PortalAxis::from_param2(p2_e)
                            };
                            let to_dim = if self.player.dimension == DimensionId::Nether {
                                DimensionId::Overworld
                            } else {
                                DimensionId::Nether
                            };
                            let scaled = scale_portal_coords(p_feet, self.player.dimension, to_dim);
                            let dcx = scaled.x.div_euclid(16);
                            let dcz = scaled.z.div_euclid(16);
                            for dz in -1..=1 {
                                for dx in -1..=1 {
                                    self.generate_column_sync(dcx + dx, dcz + dz, to_dim);
                                }
                            }
                            let reg2 = self.registries.read();
                            let dest_w = Self::world_for_parts(&self.world, &self.nether_world, &self.end_world, to_dim);
                            let stand = find_or_build_destination_portal(dest_w, &reg2, scaled, axis);
                            self.player.dimension = to_dim;
                            self.player.pos = Vec3::new(
                                stand.x as f32 + 0.5,
                                stand.y as f32 + 0.05,
                                stand.z as f32 + 0.5,
                            );
                        }
                        self.player.vel = Vec3::ZERO;
                        self.player.portal_charge = 0.0;
                        self.player.portal_cooldown = 4.0;
                        self.player.portal_warp_flash = 1.0;
                        self.player.spawn_invuln_timer = self.player.spawn_invuln_timer.max(2.0);
                        self.player.reset_fall_state();
                        self.mesh_dirty_chunks(self.player.dimension, 16);
                        let lbl = self.player.dimension.display_label(wt);
                        self.push_chat(format!("§dTraveled to {lbl}."));
                    }
                }
            } else {
                self.player.portal_charge = (self.player.portal_charge - dt * 2.5).max(0.0);
            }
        }

        // Raycast
        let eye = self.player.eye_pos();
        let look = self.player.look_dir();
        {
            let active_world = Self::world_for_parts(&self.world, &self.nether_world, &self.end_world, self.player.dimension);
            let reg = self.registries.read();
            self.targeted = raycast_voxel_ex(
                eye,
                look,
                5.0,
                self.settings.liquids_pointable,
                active_world,
                &reg,
            );
        }

        // Melee combat against native mobs, bosses & End Crystals
        self.attack_tflp = (self.attack_tflp + dt).min(10.0);
        let lmb_just = self.lmb_down && !self.lmb_was_down;
        self.lmb_was_down = self.lmb_down;
        let block_dist = self
            .targeted
            .as_ref()
            .map(|h| h.distance_sq.sqrt())
            .unwrap_or(f32::INFINITY);
        let melee_dist = 4.2f32.min(block_dist);
        let mut melee_hit = false;
        if !self.player.is_dead
            && melee_dist > 0.05
            && self
                .mob_manager
                .has_melee_target(eye, look, melee_dist, self.player.dimension)
        {
            melee_hit = true;
            if lmb_just || (self.lmb_down && self.attack_tflp >= 0.45) {
                self.attack_tflp = 0.0;
                let held_dmg = {
                    let ps = self.player_state.read();
                    let widx = self.player.selected_slot.min(8);
                    let wname = ps
                        .meta
                        .read()
                        .inventories
                        .get("main")
                        .and_then(|v| v.get(widx))
                        .map(|s| s.name.clone())
                        .unwrap_or_default();
                    let reg = self.registries.read();
                    reg.get_item_def(&wname)
                        .and_then(|d| d.tool_capabilities.as_ref())
                        .and_then(|tc| tc.damage_groups.get("fleshy").copied())
                        .unwrap_or(2)
                        .max(2)
                };
                if let Some(res) = self.mob_manager.try_melee_hit(
                    eye,
                    look,
                    melee_dist,
                    self.player.dimension,
                    0,
                    held_dmg,
                ) {
                    match res {
                        MeleeNativeResult::DeflectedFireball(fpos) => {
                            if let Some(ref mut r) = self.renderer {
                                let psys = r.particles_for_mut(self.player.dimension);
                                for _ in 0..8 {
                                    psys.spawn_torch_ember(fpos);
                                }
                            }
                        }
                        MeleeNativeResult::HitMob {
                            pos,
                            killed,
                            drops,
                            ..
                        } => {
                            if let Some(ref mut r) = self.renderer {
                                let psys = r.particles_for_mut(self.player.dimension);
                                for _ in 0..(if killed { 12 } else { 5 }) {
                                    psys.spawn_nether_ash(pos + Vec3::Y);
                                }
                            }
                            if !drops.is_empty() {
                                let reg = self.registries.read();
                                let _ = add_drops_to_inventory(&self.player_state, &drops, &reg);
                            }
                        }
                    }
                }
            }
        }

        // Digging
        let mut net_edits: Vec<(DimensionId, IVec3, String, u8, u8)> = Vec::new();
        {
            let active_world = Self::world_for_parts(&self.world, &self.nether_world, &self.end_world, self.player.dimension);
            let reg = self.registries.read();
            let dig_res = self.dig.update(
                dt,
                self.lmb_down && !self.player.is_dead && !melee_hit,
                if melee_hit { None } else { self.targeted.as_ref() },
                active_world,
                &reg,
                &self.player,
                &self.player_state,
                None,
            );
            if let Some(ref completed) = dig_res.completed_dig {
                net_edits.push((self.player.dimension, completed.pos, "air".into(), 0, 0));
                if let Some(ref mut r) = self.renderer {
                    r.relight_and_remesh_at(
                        active_world,
                        completed.pos,
                        &reg,
                        &self.atlas,
                        self.settings.smooth_lighting,
                    );
                }
            }
            let crack_boxes = if let Some(ref hit) = self.targeted {
                selected_world_boxes(hit, &reg)
            } else {
                Vec::new()
            };
            if let Some(ref mut r) = self.renderer {
                r.set_crack_overlay(&crack_boxes, dig_res.crack_stage, &self.atlas);
            }
        }

        // Interact / Place / Eat
        if self.rmb_just_pressed && !self.player.is_dead {
            self.rmb_just_pressed = false;
            let mut interacted = false;
            let mut placed_pos: Option<IVec3> = None;
            {
                let active_world = Self::world_for_parts(&self.world, &self.nether_world, &self.end_world, self.player.dimension);
                let reg = self.registries.read();
                if let Some(ref hit) = self.targeted {
                    let pr = try_interact_or_place(
                        hit,
                        active_world,
                        &reg,
                        &self.player,
                        &self.player_state,
                        None,
                    );
                    interacted = pr.interacted;
                    if pr.placed {
                        placed_pos = pr.placed_pos;
                    }
                    if let Some(open_pos) = pr.open_chest_pos {
                        let (node_id, _, _) = active_world.get_node(open_pos);
                        let node_name = reg
                            .nodes_by_id
                            .get(node_id as usize)
                            .and_then(|o| o.as_ref())
                            .map(|d| d.name.as_str())
                            .unwrap_or("");
                        if node_name.contains("crafting_table") {
                            let ps = self.player_state.read();
                            ensure_craft_grid_size(&ps.meta, 9);
                            refresh_craft_preview(&ps.meta, &reg);
                            let raw = "formspec_version[4]size[11.75,10.425]label[2.25,0.35;Crafting]list[current_player;craft;2.25,0.75;3,3;0]list[current_player;craftpreview;6.6,1.8;1,1;]list[current_player;main;0.375,4.8;9,3;9]list[current_player;main;0.375,8.85;9,1;0]listring[current_player;main]listring[current_player;craft]button_exit[9.0,0.75;2.2,0.8;close;Done]";
                            self.active_formspec = Some(ActiveWebFormspec {
                                formname: "mcl_crafting_table:table".into(),
                                parsed: parse_formspec(raw),
                                context_pos: Some(open_pos),
                            });
                            self.mode = WebMode::Inventory;
                            if let Some(ref win) = self.window {
                                exit_pointer_lock(win);
                            }
                        }
                    }
                }
                if !interacted && placed_pos.is_none() {
                    let _ = try_eat_held_food(&mut self.player, &self.player_state, &reg, None);
                }
            }
            if let Some(pp) = placed_pos {
                let active_world = Self::world_for_parts(&self.world, &self.nether_world, &self.end_world, self.player.dimension);
                let reg = self.registries.read();
                let (nid, p1, p2) = active_world.get_node(pp);
                let nname = reg
                    .nodes_by_id
                    .get(nid as usize)
                    .and_then(|o| o.as_ref())
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| "air".into());
                net_edits.push((self.player.dimension, pp, nname, p1, p2));
                if let Some(ref mut r) = self.renderer {
                    r.relight_and_remesh_at(
                        active_world,
                        pp,
                        &reg,
                        &self.atlas,
                        self.settings.smooth_lighting,
                    );
                }
            }
        }
        self.rmb_just_pressed = false;

        // Step native mobs, bosses & projectiles
        let p_in = [MobPlayerInput {
            slot: 0,
            dimension: self.player.dimension,
            pos: self.player.pos,
            eye_pos: self.player.eye_pos(),
            alive: !self.player.is_dead,
            survival: self.player.gamemode == GameMode::Survival,
        }];
        let wt_now = *self.world.world_type.read();
        let mob_ev = {
            let reg = self.registries.read();
            self.mob_manager.step_all_dimensions(
                dt,
                &p_in,
                &self.world,
                &self.nether_world,
                Some(&self.end_world),
                wt_now,
                &reg,
            )
        };
        for dmg in mob_ev.player_damages {
            if !self.player.is_dead
                && self.player.gamemode == GameMode::Survival
                && self.player.spawn_invuln_timer <= 0.0
            {
                self.player.hp = (self.player.hp - dmg.damage).max(0);
                self.player.vel += dmg.knockback;
                if dmg.apply_wither_secs > 0.0 {
                    self.player.apply_wither(dmg.apply_wither_secs);
                }
                if self.player.hp == 0 {
                    self.player.death_cause = dmg.death_cause.into();
                    self.player.is_dead = true;
                    self.keys_down.clear();
                    self.lmb_down = false;
                }
            }
        }
        if !mob_ev.mob_drops.is_empty() {
            let reg = self.registries.read();
            for (_dim, _pos, drops) in mob_ev.mob_drops {
                let _ = add_drops_to_inventory(&self.player_state, &drops, &reg);
            }
        }
        if !mob_ev.modified_blocks.is_empty() {
            let reg = self.registries.read();
            for (mdim, bpos) in mob_ev.modified_blocks {
                let w = match mdim {
                    DimensionId::Overworld => &self.world,
                    DimensionId::Nether => &self.nether_world,
                    DimensionId::End => &self.end_world,
                };
                if let Some(ref mut r) = self.renderer {
                    r.relight_and_remesh_at(w, bpos, &reg, &self.atlas, self.settings.smooth_lighting);
                }
            }
        }
        let newly_shattered =
            self.mob_manager.destroyed_pillars & !self.last_synced_destroyed_pillars;
        if newly_shattered != 0 {
            self.last_synced_destroyed_pillars = self.mob_manager.destroyed_pillars;
            for pidx in 0..8u8 {
                if (newly_shattered & (1u8 << pidx)) != 0 {
                    if let Some(ref ws) = self.ws_relay {
                        ws.send_crystal_destroyed(pidx);
                    }
                }
            }
        }
        if !self.last_synced_dragon_defeated && self.mob_manager.dragon_defeated {
            self.last_synced_dragon_defeated = true;
            let reg = self.registries.read();
            let changed = activate_end_exit_portal(&self.end_world, &reg);
            for bp in changed {
                self.end_world.mark_priority_dirty_with_neighbors(bp);
                let (nid, p1, p2) = self.end_world.get_node(bp);
                let nm = reg.get_name_from_content_id(nid).to_string();
                net_edits.push((DimensionId::End, bp, nm, p1, p2));
            }
            drop(reg);
            if let Some(ref mut r) = self.renderer {
                r.end_particles
                    .spawn_explosion_burst(Vec3::new(0.5, 58.0, 0.5), 24);
                let reg2 = self.registries.read();
                r.remesh_priority_chunks_now(
                    &self.end_world,
                    &reg2,
                    &self.atlas,
                    self.settings.smooth_lighting,
                );
            }
            self.push_chat(
                "§dThe Ender Dragon is slain! The Exit Portal has opened and the Dragon Egg awaits!",
            );
            if let Some(ref ws) = self.ws_relay {
                ws.send_boss_state(
                    DimensionId::End,
                    "cubex:ender_dragon",
                    0,
                    200,
                    Vec3::ZERO,
                    0.0,
                    0,
                    true,
                );
            }
        }

        // Wireframe selection boxes & viewmodel & remote players
        let held_name = {
            let ps = self.player_state.read();
            let mg = ps.meta.read();
            mg.inventories
                .get("main")
                .and_then(|v| v.get(self.player.selected_slot.min(8)))
                .filter(|s| !s.is_empty())
                .map(|s| s.name.clone())
        };
        if let Some(ref mut r) = self.renderer {
            let reg = self.registries.read();
            let boxes = if let Some(ref hit) = self.targeted {
                selected_world_boxes(hit, &reg)
            } else {
                Vec::new()
            };
            r.set_selection_boxes(&boxes);
            r.show_viewmodel = self.third_person == 0;
            r.show_player_model = self.third_person != 0;
            r.update_viewmodel(
                held_name.as_deref(),
                self.player.selected_slot,
                dt,
                self.player.horizontal_speed,
                self.player.on_ground,
                self.player.is_sprinting,
                self.player.is_sneaking,
                &reg,
                &self.atlas,
            );
            if self.third_person != 0 {
                let swing = self.lmb_down;
                r.update_player_model_with_swing(
                    self.player.pos,
                    self.player.yaw,
                    self.player.pitch,
                    self.player.horizontal_speed,
                    self.player.is_sneaking,
                    swing,
                    0.5,
                    held_name.as_deref(),
                    dt,
                    15,
                    0,
                    &reg,
                    &self.atlas,
                );
            }
            let remotes: Vec<RemotePlayerRenderSnapshot> = self
                .remote_players
                .values()
                .map(|rp| RemotePlayerRenderSnapshot {
                    name: rp.player_name.clone(),
                    pos: Vec3::new(rp.x, rp.y, rp.z),
                    yaw: rp.yaw,
                    pitch: rp.pitch,
                    horizontal_speed: if rp.sprinting { 6.0 } else { 3.5 },
                    is_sneaking: rp.sneaking,
                    is_swinging: rp.swinging,
                    swing_progress: 0.5,
                    held_item: (!rp.held_item.is_empty()).then(|| rp.held_item.clone()),
                    hurt_flash: 0.0,
                    dimension: rp.dimension,
                })
                .collect();
            r.update_remote_players(&remotes, dt, &reg, &self.atlas);

            let ow_snaps = self
                .mob_manager
                .render_snapshots_for(DimensionId::Overworld, &self.world);
            let nw_snaps = self
                .mob_manager
                .render_snapshots_for(DimensionId::Nether, &self.nether_world);
            let ew_snaps = self
                .mob_manager
                .render_snapshots_for(DimensionId::End, &self.end_world);
            r.update_entities(&ow_snaps, &reg, &self.atlas);
            r.update_nether_entities(&nw_snaps, &reg, &self.atlas);
            r.update_end_entities(&ew_snaps, &reg, &self.atlas);
            for bdim in [DimensionId::Overworld, DimensionId::Nether, DimensionId::End] {
                let beams = self.mob_manager.active_laser_beams(bdim, &p_in);
                r.update_dimension_beams(bdim, &beams);
            }
            for pev in mob_ev.particles {
                let psys = r.particles_for_mut(pev.dimension);
                for _ in 0..pev.count {
                    match pev.kind {
                        MobParticleKind::Flame => psys.spawn_torch_ember(pev.pos),
                        MobParticleKind::Smoke => psys.spawn_nether_ash(pev.pos),
                        MobParticleKind::LaserHit => psys.spawn_portal_spark(pev.pos),
                        MobParticleKind::Explosion => psys.spawn_explosion_burst(pev.pos, 1),
                    }
                }
            }
            r.particles
                .update_with_world(dt, Some(&self.world), Some(&reg));
            r.nether_particles
                .update_with_world(dt, Some(&self.nether_world), Some(&reg));
            r.end_particles
                .update_with_world(dt, Some(&self.end_world), Some(&reg));
        }

        // Broadcast net updates
        if let Some(ref ws) = self.ws_relay {
            for (bdim, pos, nm, p1, p2) in net_edits {
                ws.send_block_edit_in_dim(bdim, pos, &nm, p1, p2);
            }
            if self.last_net_send.elapsed().as_millis() >= 50 {
                self.last_net_send = Instant::now();
                ws.send_player_move(&RemotePlayerState {
                    player_name: self.settings.player_name.clone(),
                    x: self.player.pos.x,
                    y: self.player.pos.y,
                    z: self.player.pos.z,
                    yaw: self.player.yaw,
                    pitch: self.player.pitch,
                    swinging: self.lmb_down,
                    sneaking: self.player.is_sneaking,
                    sprinting: self.player.is_sprinting,
                    held_item: held_name.unwrap_or_default(),
                    dimension: self.player.dimension,
                });
            }
            self.boss_sync_accum += dt;
            if self.boss_sync_accum >= 0.25 {
                self.boss_sync_accum = 0.0;
                if ws.role == RelayRole::Host {
                    for bdim in [DimensionId::Nether, DimensionId::End] {
                        if let Some(b) = self.mob_manager.mobs.iter().find(|m| {
                            m.dimension == bdim && m.kind == NativeMobKind::EnderDragon
                        }) {
                            ws.send_boss_state(
                                bdim,
                                b.kind.entity_name(),
                                b.hp,
                                b.max_hp,
                                b.pos,
                                b.yaw,
                                b.dragon_phase,
                                false,
                            );
                        }
                        let snaps = self.mob_manager.collect_sync_snapshots(bdim);
                        if !snaps.is_empty() {
                            ws.send_mob_snapshot(bdim, snaps);
                        }
                    }
                }
            }
        }

        // Auto-save every 25s
        if self.last_save_instant.elapsed().as_secs() >= 25 {
            self.last_save_instant = Instant::now();
            self.save_current_world();
        }
    }

    fn render_and_step(&mut self) {
        // Consume completed async WebGPU/WebGL2 initialization
        if self.renderer.is_none() && !self.renderer_failed {
            let pending_res = self.pending_renderer.borrow_mut().take();
            if let Some(res) = pending_res {
                match res {
                    Ok(mut r) => {
                        let info = r.adapter_info();
                        self.optimus.set_adapter_info(&info);
                        r.set_optimus_config(self.optimus.frame_config());
                        let backend_lbl = match info.backend {
                            wgpu::Backend::BrowserWebGpu => {
                                format!("WebGPU ({})", info.name)
                            }
                            _ => format!("WebGL2 ({})", info.name),
                        };
                        js_set_backend(&backend_lbl);
                        self.renderer = Some(r);
                        js_set_progress(0.85, "Generating 3D panorama...");
                        self.build_panorama_preview();
                        self.sync_settings_and_skin();
                        js_set_progress(1.0, "Ready");
                    }
                    Err(e) => {
                        self.renderer_failed = true;
                        js_set_backend("GPU Unavailable");
                        web_sys::console::error_1(&JsValue::from_str(&format!(
                            "Cubex-rs renderer init failed: {e}"
                        )));
                    }
                }
            }
        }

        let now = Instant::now();
        let dt = now
            .duration_since(self.last_frame_instant)
            .as_secs_f32()
            .clamp(0.0005, 0.1);
        self.last_frame_instant = now;
        self.optimus.update_frame(dt);
        let inst_fps = 1.0 / dt.max(0.0001);
        self.fps_smooth = self.fps_smooth * 0.9 + inst_fps * 0.1;
        self.frame_ms_smooth = self.frame_ms_smooth * 0.9 + (dt * 1000.0) * 0.1;

        self.poll_ws_relay();
        self.step_gameplay(dt);

        if self.renderer.is_none() || self.egui_ctx.is_none() || self.egui_state.is_none() {
            return;
        }
        let Some(ref win) = self.window else {
            return;
        };

        // Ensure swapchain size matches live browser canvas size
        let size = win.inner_size();
        let w = size.width.max(1);
        let h = size.height.max(1);
        let ppp = win.scale_factor() as f32;
        if let Some(ref mut r) = self.renderer {
            if r.surface_config.width != w || r.surface_config.height != h {
                r.resize(w, h, self.settings.vsync);
            }
            r.set_optimus_config(self.optimus.frame_config());
        }

        // Build UI pass
        let Some(ref win) = self.window else {
            return;
        };
        let raw_input = self.egui_state.as_mut().unwrap().take_egui_input(win);
        let ctx = self.egui_ctx.as_ref().unwrap().clone();
        let theme_opt = self.theme.take();
        let mut pending_title_act = TitleAction::None;
        let mut pending_death_act = DeathScreenAction::None;
        let mut pending_pause_act = PauseAction::None;
        let mut resume_from_inv = false;

        let full_output = ctx.run(raw_input, |ctx| {
            let Some(ref theme) = theme_opt else {
                return;
            };
            match self.mode {
                WebMode::Title => {
                    let t_sec = self.start_instant.elapsed().as_secs_f32();
                    pending_title_act = render_title_screen_with_atlas(
                        ctx,
                        theme,
                        &mut self.title_state,
                        &mut self.settings,
                        &self.paths.worlds_dir,
                        &self.servers_file,
                        &self.packs,
                        &self.tunnel,
                        &self.relay_info,
                        Some(&self.atlas),
                        t_sec,
                    );
                }
                WebMode::Playing | WebMode::Paused | WebMode::Inventory | WebMode::Chat => {
                    if self.player.is_dead {
                        pending_death_act = render_death_screen(
                            ctx,
                            theme,
                            ctx.screen_rect(),
                            1,
                            &self.settings.player_name,
                            &self.player.death_cause,
                            0,
                            true,
                            false,
                        );
                    }

                    let active_world = Self::world_for_parts(&self.world, &self.nether_world, &self.end_world, self.player.dimension);
                    let chunks_loaded = active_world.chunks.read().len();
                    let (vis_chunks, draw_calls, adapter_name) = self
                        .renderer
                        .as_ref()
                        .map(|r| (r.last_visible_chunks, r.last_draw_calls, r.adapter_name.as_str()))
                        .unwrap_or((0, 0, "WebGPU"));
                    let opt_line = self.optimus.f3_telemetry_line(self.fps_smooth);
                    let chat_opt = if self.mode == WebMode::Chat {
                        Some(self.chat_draft.as_str())
                    } else {
                        None
                    };
                    let reg_guard = self.registries.read();
                    render_hud_full(
                        ctx,
                        &self.player,
                        &self.player_state,
                        &self.settings,
                        &reg_guard,
                        self.targeted.as_ref(),
                        self.fps_smooth,
                        self.frame_ms_smooth,
                        chunks_loaded,
                        vis_chunks,
                        draw_calls,
                        adapter_name,
                        &self.chat_messages,
                        chat_opt,
                        HudTelemetry {
                            atlas: Some(&self.atlas),
                            icon_cache: Some(&mut self.icon_cache),
                            world: Some(active_world),
                            dig_progress: self.dig.dig_progress,
                            biome_name: None,
                            targeted_param2: None,
                            armor_points: 0,
                            xp_level: 0,
                            xp_progress: 0.0,
                            player_badge: None,
                            hurt_flash: 0.0,
                            dimension: self.player.dimension,
                            portal_warp_alpha: self.player.portal_warp_flash,
                            optimus_summary: Some(&opt_line),
                            boss_bar: self
                                .mob_manager
                                .active_boss_for(self.player.dimension)
                                .map(boss_bar_to_hud),
                        },
                    );
                    drop(reg_guard);

                    if self.mode == WebMode::Inventory {
                        if let Some(ref fs) = self.active_formspec {
                            let reg_guard = self.registries.read();
                            let (_sub, close) = render_formspec_interactive(
                                ctx,
                                theme,
                                &fs.formname,
                                &fs.parsed,
                                &self.player_state,
                                &mut self.formspec_fields,
                                FormspecContext {
                                    world: Some(active_world),
                                    context_pos: fs.context_pos,
                                    registries: Some(&reg_guard),
                                    atlas: Some(&self.atlas),
                                    icon_cache: Some(&mut self.icon_cache),
                                    cursor: Some(&mut self.inv_cursor),
                                    lua_rt: None,
                                    viewport: Some(ctx.screen_rect()),
                                    id_salt: 1,
                                    controller_input: None,
                                    controller_slot: None,
                                },
                            );
                            if close {
                                resume_from_inv = true;
                            }
                        } else {
                            let reg_guard = self.registries.read();
                            let close = render_creative_inventory(
                                ctx,
                                theme,
                                &mut self.creative_state,
                                &self.player_state,
                                self.player.selected_slot,
                                &reg_guard,
                                &self.atlas,
                                &mut self.icon_cache,
                                &mut self.inv_cursor,
                                ctx.screen_rect(),
                                1,
                                None,
                            );
                            if close {
                                resume_from_inv = true;
                            }
                        }
                    } else if self.mode == WebMode::Paused {
                        pending_pause_act = render_pause_menu(
                            ctx,
                            theme,
                            &mut self.pause_state,
                            &mut self.settings,
                            &mut self.config,
                            self.player.gamemode,
                            &self.tunnel,
                            &self.relay_info,
                            &self.packs,
                            chunks_loaded,
                        );
                    }
                }
            }
        });
        self.theme = theme_opt;

        match pending_title_act {
            TitleAction::LaunchSingleplayer(w) => {
                self.enter_world(w, None);
            }
            TitleAction::ApplySettings => {
                self.sync_settings_and_skin();
            }
            TitleAction::PrivateServer(ps) => {
                self.handle_private_server_action(ps);
            }
            TitleAction::QuitGame => {
                self.push_chat("Use browser tab close to exit Cubex-rs Web.");
            }
            _ => {}
        }

        match pending_death_act {
            DeathScreenAction::Respawn => {
                self.player.is_dead = false;
                self.player.hp = 20;
                self.player.hunger = 20;
                let sp = find_spawn_pos(self.world.seed, *self.world.world_type.read());
                let sy = {
                    let reg = self.registries.read();
                    find_surface_y(&self.world, &reg, sp.x, sp.z)
                };
                self.player.pos = Vec3::new(sp.x as f32 + 0.5, sy + 0.5, sp.z as f32 + 0.5);
                self.player.vel = Vec3::ZERO;
                self.player.reset_fall_state();
                if let Some(ref win) = self.window {
                    request_canvas_pointer_lock(self.canvas.as_ref(), win);
                }
            }
            DeathScreenAction::MainMenu => {
                self.return_to_title();
                return;
            }
            DeathScreenAction::None => {}
        }

        if resume_from_inv {
            self.active_formspec = None;
            self.mode = WebMode::Playing;
            if let Some(ref win) = self.window {
                request_canvas_pointer_lock(self.canvas.as_ref(), win);
            }
        }

        match pending_pause_act {
            PauseAction::Resume => {
                self.mode = WebMode::Playing;
                if let Some(ref win) = self.window {
                    request_canvas_pointer_lock(self.canvas.as_ref(), win);
                }
            }
            PauseAction::SaveAndQuit => {
                self.return_to_title();
            }
            PauseAction::SetGameMode(gm) => {
                self.player.gamemode = gm;
                if gm != GameMode::Creative && gm != GameMode::Spectator {
                    self.player.flying = false;
                }
            }
            PauseAction::SetTime(t) => {
                self.time_of_day = t;
            }
            PauseAction::ApplySettings => {
                self.sync_settings_and_skin();
            }
            PauseAction::PrivateServer(ps) => {
                self.handle_private_server_action(ps);
            }
            _ => {}
        }

        let aspect = w as f32 / h as f32;
        let (cam_pos, vp, dim, tod) = if self.mode == WebMode::Title {
            let t_sec = self.start_instant.elapsed().as_secs_f32();
            let (cp, mat) = WgpuRenderer::compute_panorama_camera(t_sec, aspect, self.panorama_center);
            (cp, mat, DimensionId::Overworld, 0.36f32)
        } else {
            let (cp, look_vp) = match self.third_person {
                1 => {
                    let eye = self.player.eye_pos();
                    let back = eye - self.player.look_dir() * 4.0 + Vec3::Y * 0.4;
                    let proj = Mat4::perspective_rh(
                        self.player.current_fov.to_radians(),
                        aspect,
                        0.08,
                        600.0,
                    );
                    (back, proj * Mat4::look_at_rh(back, eye, Vec3::Y))
                }
                2 => {
                    let eye = self.player.eye_pos();
                    let front = eye + self.player.look_dir() * 4.0 + Vec3::Y * 0.4;
                    let proj = Mat4::perspective_rh(
                        self.player.current_fov.to_radians(),
                        aspect,
                        0.08,
                        600.0,
                    );
                    (front, proj * Mat4::look_at_rh(front, eye, Vec3::Y))
                }
                _ => (self.player.eye_pos(), self.player.view_proj(aspect, &self.settings)),
            };
            (cp, look_vp, self.player.dimension, self.time_of_day)
        };

        if let Some(ref mut r) = self.renderer {
            let _ = r.render_frame_in_dimension(
                cam_pos,
                vp,
                dim,
                tod,
                &self.settings,
                Some(&ctx),
                Some(full_output),
                ppp,
            );
        }
    }
}

impl ApplicationHandler for WebApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let doc = web_sys::window().and_then(|w| w.document());
        let canvas = doc
            .as_ref()
            .and_then(|d| d.get_element_by_id("cubex-canvas"))
            .and_then(|el| el.dyn_into::<web_sys::HtmlCanvasElement>().ok());

        let attrs = Window::default_attributes()
            .with_title("Cubex-rs Web")
            .with_canvas(canvas.clone());
        let win = Arc::new(event_loop.create_window(attrs).expect("create web window"));

        let egui_ctx = egui::Context::default();
        let egui_state = egui_winit::State::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &win,
            Some(win.scale_factor() as f32),
            None,
            None,
        );
        let theme = McTheme::load(&egui_ctx);

        let pending = self.pending_renderer.clone();
        let win_clone = win.clone();
        let atlas_clone = self.atlas.clone();
        js_set_progress(0.45, "Initializing WebGPU / WebGL2 renderer...");
        wasm_bindgen_futures::spawn_local(async move {
            let res = WgpuRenderer::new_web_canvas(win_clone, &atlas_clone)
                .await
                .map_err(|e| format!("{e:#}"));
            *pending.borrow_mut() = Some(res);
        });

        self.canvas = canvas;
        self.window = Some(win);
        self.egui_ctx = Some(egui_ctx);
        self.egui_state = Some(egui_state);
        self.theme = Some(theme);
    }

    fn window_event(&mut self, _event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let (Some(ref win), Some(ref mut es)) = (&self.window, &mut self.egui_state) {
            let consumed = es.on_window_event(win, &event).consumed;
            if consumed && self.mode != WebMode::Playing {
                return;
            }
        }

        match event {
            WindowEvent::RedrawRequested => {
                self.render_and_step();
            }
            WindowEvent::Resized(new_size) => {
                if let Some(ref mut r) = self.renderer {
                    r.resize(new_size.width.max(1), new_size.height.max(1), self.settings.vsync);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if self.mode == WebMode::Playing {
                    if state == ElementState::Pressed && !pointer_locked() {
                        if let Some(ref win) = self.window {
                            request_canvas_pointer_lock(self.canvas.as_ref(), win);
                        }
                    }
                    match button {
                        MouseButton::Left => {
                            self.lmb_down = state == ElementState::Pressed;
                        }
                        MouseButton::Right if state == ElementState::Pressed => {
                            self.rmb_just_pressed = true;
                        }
                        _ => {}
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } if self.mode == WebMode::Playing => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y.round() as isize,
                    MouseScrollDelta::PixelDelta(p) => -(p.y / 24.0).round() as isize,
                };
                if steps != 0 {
                    let next = (self.player.selected_slot as isize + steps).rem_euclid(9) as usize;
                    self.player.selected_slot = next;
                }
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        repeat,
                        ..
                    },
                ..
            } => {
                let pressed = state == ElementState::Pressed;
                if pressed {
                    self.keys_down.insert(code);
                } else {
                    self.keys_down.remove(&code);
                }
                if !pressed || repeat {
                    return;
                }
                match code {
                    KeyCode::Escape => match self.mode {
                        WebMode::Playing => {
                            self.mode = WebMode::Paused;
                            self.keys_down.clear();
                            self.lmb_down = false;
                            if let Some(ref win) = self.window {
                                exit_pointer_lock(win);
                            }
                        }
                        WebMode::Paused | WebMode::Inventory | WebMode::Chat => {
                            self.active_formspec = None;
                            self.mode = WebMode::Playing;
                            if let Some(ref win) = self.window {
                                request_canvas_pointer_lock(self.canvas.as_ref(), win);
                            }
                        }
                        WebMode::Title => {}
                    },
                    KeyCode::KeyE => match self.mode {
                        WebMode::Playing => self.open_inventory_ui(),
                        WebMode::Inventory => {
                            self.active_formspec = None;
                            self.mode = WebMode::Playing;
                            if let Some(ref win) = self.window {
                                request_canvas_pointer_lock(self.canvas.as_ref(), win);
                            }
                        }
                        _ => {}
                    },
                    KeyCode::KeyT if self.mode == WebMode::Playing => {
                        self.chat_draft.clear();
                        self.mode = WebMode::Chat;
                        self.keys_down.clear();
                        if let Some(ref win) = self.window {
                            exit_pointer_lock(win);
                        }
                    }
                    KeyCode::Enter if self.mode == WebMode::Chat => {
                        let msg = self.chat_draft.trim().to_string();
                        self.chat_draft.clear();
                        if let Some(arg) = msg.strip_prefix("/dim ").map(|s| s.trim().to_ascii_lowercase()) {
                            match arg.as_str() {
                                "overworld" | "ow" => {
                                    let sp = find_spawn_pos(self.world.seed, *self.world.world_type.read());
                                    self.generate_column_sync(sp.x.div_euclid(16), sp.z.div_euclid(16), DimensionId::Overworld);
                                    let sy = find_surface_y(&self.world, &self.registries.read(), sp.x, sp.z);
                                    self.player.dimension = DimensionId::Overworld;
                                    self.player.pos = Vec3::new(sp.x as f32 + 0.5, sy + 0.5, sp.z as f32 + 0.5);
                                    self.push_chat("§aWarped to Overworld.");
                                }
                                "nether" => {
                                    for dz in -1..=1 {
                                        for dx in -1..=1 {
                                            self.generate_column_sync(dx, dz, DimensionId::Nether);
                                        }
                                    }
                                    self.player.dimension = DimensionId::Nether;
                                    self.player.pos = Vec3::new(0.5, 52.0, 0.5);
                                    self.push_chat("§cWarped to The Nether.");
                                }
                                "end" | "the_end" => {
                                    for dz in -2..=2 {
                                        for dx in -2..=2 {
                                            self.generate_column_sync(dx, 2 + dz, DimensionId::End);
                                        }
                                    }
                                    self.player.dimension = DimensionId::End;
                                    self.player.pos = Vec3::new(0.5, 57.5, 42.5);
                                    self.push_chat("§dWarped to The End.");
                                }
                                _ => self.push_chat("§eUsage: /dim <overworld|nether|end>"),
                            }
                        } else if !msg.is_empty() {
                            self.push_chat(format!("<{}> {msg}", self.settings.player_name));
                            if let Some(ref ws) = self.ws_relay {
                                ws.send_chat(&self.settings.player_name, &msg);
                            }
                        }
                        self.mode = WebMode::Playing;
                        if let Some(ref win) = self.window {
                            request_canvas_pointer_lock(self.canvas.as_ref(), win);
                        }
                    }
                    KeyCode::Backspace if self.mode == WebMode::Chat => {
                        self.chat_draft.pop();
                    }
                    KeyCode::F3 if self.mode == WebMode::Playing => {
                        self.settings.f3_enabled = !self.settings.f3_enabled;
                    }
                    KeyCode::F5 if self.mode == WebMode::Playing => {
                        self.third_person = (self.third_person + 1) % 3;
                    }
                    KeyCode::Digit1 => self.player.selected_slot = 0,
                    KeyCode::Digit2 => self.player.selected_slot = 1,
                    KeyCode::Digit3 => self.player.selected_slot = 2,
                    KeyCode::Digit4 => self.player.selected_slot = 3,
                    KeyCode::Digit5 => self.player.selected_slot = 4,
                    KeyCode::Digit6 => self.player.selected_slot = 5,
                    KeyCode::Digit7 => self.player.selected_slot = 6,
                    KeyCode::Digit8 => self.player.selected_slot = 7,
                    KeyCode::Digit9 => self.player.selected_slot = 8,
                    _ => {}
                }
            }
            _ => {}
        }

        if self.mode == WebMode::Chat {
            if let Some(ref ctx) = self.egui_ctx {
                ctx.input(|i| {
                    for ev in &i.events {
                        if let egui::Event::Text(t) = ev {
                            self.chat_draft.push_str(t);
                        }
                    }
                });
            }
        }
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if self.mode != WebMode::Playing || self.player.is_dead {
            return;
        }
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            if pointer_locked() || self.lmb_down {
                self.player.apply_mouse_look(dx, dy, &self.settings);
            }
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(ref win) = self.window {
            win.request_redraw();
        }
    }
}

#[wasm_bindgen(start)]
pub fn wasm_main() {
    console_error_panic_hook::set_once();
    tracing_wasm::set_as_global_default();
    let event_loop = EventLoop::new().expect("create wasm EventLoop");
    event_loop.spawn_app(WebApp::new());
}
