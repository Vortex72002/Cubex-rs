use glam::IVec3;
use parking_lot::RwLock;
use std::sync::Arc;

pub mod userdata {
    use glam::Vec3;
    use parking_lot::RwLock;
    use std::collections::HashMap;
    use std::sync::Arc;

    pub use crate::world::{ItemStackData, MetaDataState, MetaStore};

    pub const LUA_POS_OFFSET: Vec3 = Vec3::new(0.5, 0.5, 0.5);

    #[inline]
    pub fn cubex_to_lua_pos(p: Vec3) -> Vec3 {
        p - LUA_POS_OFFSET
    }

    #[inline]
    pub fn lua_to_cubex_pos(p: Vec3) -> Vec3 {
        p + LUA_POS_OFFSET
    }

    #[derive(Debug, Clone)]
    pub struct ObjectState {
        pub id: u64,
        pub is_player: bool,
        pub name: String,
        pub entity_name: String,
        pub pos: Vec3,
        pub vel: Vec3,
        pub accel: Vec3,
        pub yaw: f32,
        pub pitch: f32,
        pub rotation: Vec3,
        pub removed: bool,
        pub physical: bool,
        pub collide_with_objects: bool,
        pub collisionbox: [f32; 6],
        pub selectionbox: [f32; 6],
        pub pointable: bool,
        pub stepheight: f32,
        pub visual: String,
        pub visual_size: Vec3,
        pub mesh: String,
        pub textures: Vec<String>,
        pub wield_item: String,
        pub automatic_rotate: f32,
        pub is_visible: bool,
        pub sneak: bool,
        pub hp: i32,
        pub hp_max: i32,
        pub hunger: i32,
        pub xp_level: i32,
        pub xp_progress: f32,
        pub breath: u16,
        pub breath_max: u16,
        pub speed_mult: f32,
        pub jump_mult: f32,
        pub gravity_mult: f32,
        pub fov: f32,
        pub wield_index: usize,
        pub formspec_prepend: String,
        pub inventory_formspec: String,
        pub meta: Arc<RwLock<MetaDataState>>,
        pub hud_elems: HashMap<u64, HashMap<String, String>>,
        pub next_hud_id: u64,
        pub hotbar_count: usize,
        pub properties: HashMap<String, String>,
        pub armor_groups: HashMap<String, i32>,
        pub anim_range: (f32, f32),
        pub anim_speed: f32,
        pub anim_blend: f32,
        pub anim_loop: bool,
        pub hurt_flash: f32,
        pub walk_phase: f32,
        pub walk_blend: f32,
        pub accel_set_by_lua: bool,
        pub is_on_ground: bool,
        pub pending_knockback: Vec3,
        pub hp_dirty_from_lua: bool,
        pub age_sec: f32,
        pub is_dead: bool,
        pub has_dropped_death_items: bool,
        pub spawn_invuln_timer: f32,
        pub last_death_cause: String,
        pub dimension: crate::world::dimension::DimensionId,
    }

    impl ObjectState {
        pub fn new_player(name: impl Into<String>) -> Self {
            let meta = Arc::new(RwLock::new(MetaDataState::default()));
            {
                let mut g = meta.write();
                g.inventories
                    .insert("main".into(), vec![ItemStackData::default(); 36]);
                g.inventories
                    .insert("craft".into(), vec![ItemStackData::default(); 4]);
                g.inventories
                    .insert("craftpreview".into(), vec![ItemStackData::default(); 1]);
                g.inventories
                    .insert("craftresult".into(), vec![ItemStackData::default(); 1]);
                g.inventories
                    .insert("armor".into(), vec![ItemStackData::default(); 4]);
                g.inventories
                    .insert("offhand".into(), vec![ItemStackData::default(); 1]);
                g.inventories
                    .insert("hand".into(), vec![ItemStackData::default(); 1]);
            }
            Self {
                id: 0,
                is_player: true,
                name: name.into(),
                entity_name: String::new(),
                pos: Vec3::new(0.0, 24.0, 0.0),
                vel: Vec3::ZERO,
                accel: Vec3::ZERO,
                yaw: 0.0,
                pitch: 0.0,
                rotation: Vec3::ZERO,
                removed: false,
                physical: true,
                collide_with_objects: true,
                collisionbox: [-0.3, 0.0, -0.3, 0.3, 1.75, 0.3],
                selectionbox: [-0.3, 0.0, -0.3, 0.3, 1.75, 0.3],
                pointable: true,
                stepheight: 0.6,
                visual: "mesh".into(),
                visual_size: Vec3::ONE,
                mesh: String::new(),
                textures: Vec::new(),
                wield_item: String::new(),
                automatic_rotate: 0.0,
                is_visible: true,
                sneak: false,
                hp: 20,
                hp_max: 20,
                hunger: 20,
                xp_level: 0,
                xp_progress: 0.0,
                breath: 10,
                breath_max: 10,
                speed_mult: 1.0,
                jump_mult: 1.0,
                gravity_mult: 1.0,
                fov: 80.0,
                wield_index: 1,
                formspec_prepend: String::new(),
                inventory_formspec: String::new(),
                meta,
                hud_elems: HashMap::new(),
                next_hud_id: 1,
                hotbar_count: 9,
                properties: HashMap::new(),
                armor_groups: HashMap::from([("fleshy".into(), 100)]),
                anim_range: (0.0, 0.0),
                anim_speed: 15.0,
                anim_blend: 0.0,
                anim_loop: true,
                hurt_flash: 0.0,
                walk_phase: 0.0,
                walk_blend: 0.0,
                accel_set_by_lua: false,
                is_on_ground: false,
                pending_knockback: Vec3::ZERO,
                hp_dirty_from_lua: false,
                age_sec: 0.0,
                is_dead: false,
                has_dropped_death_items: false,
                spawn_invuln_timer: 0.0,
                last_death_cause: String::new(),
                dimension: crate::world::dimension::DimensionId::Overworld,
            }
        }

        pub fn populate_creative_starter(&mut self) {
            let mut g = self.meta.write();
            let inv = g
                .inventories
                .entry("main".into())
                .or_insert_with(|| vec![ItemStackData::default(); 36]);
            if inv.len() < 36 {
                inv.resize_with(36, ItemStackData::default);
            }
            inv[0] = ItemStackData::from_spec("mcl_core:dirt_with_grass 64");
            inv[1] = ItemStackData::from_spec("mcl_core:stone 64");
            inv[2] = ItemStackData::from_spec("mcl_trees:wood_oak 64");
            inv[3] = ItemStackData::from_spec("mcl_core:cobble 64");
            inv[4] = ItemStackData::from_spec("mcl_torches:torch 64");
            inv[5] = ItemStackData::from_spec("mcl_core:glass 64");
            inv[6] = ItemStackData::from_spec("mcl_tools:pick_diamond 1");
            inv[7] = ItemStackData::from_spec("mcl_tools:axe_diamond 1");
            inv[8] = ItemStackData::from_spec("mcl_tools:sword_diamond 1");
        }

        pub fn new_entity(id: u64, entity_name: impl Into<String>, pos: Vec3) -> Self {
            let mut e = Self::new_player("");
            e.id = id;
            e.is_player = false;
            e.entity_name = entity_name.into();
            e.pos = pos;
            e.physical = false;
            e.collide_with_objects = false;
            e.collisionbox = [-0.3, -0.3, -0.3, 0.3, 0.3, 0.3];
            e.selectionbox = [-0.3, -0.3, -0.3, 0.3, 0.3, 0.3];
            e.stepheight = 1.05;
            e.visual = "cube".into();
            e.hp = 10;
            e.hp_max = 10;
            e.breath = 0;
            e
        }

        pub fn drain_inventory_for_death_locked(&mut self, keep_inventory: bool) -> Vec<ItemStackData> {
            if self.has_dropped_death_items {
                return Vec::new();
            }
            self.is_dead = true;
            self.has_dropped_death_items = true;
            if keep_inventory {
                return Vec::new();
            }
            let mut dropped = Vec::new();
            let mut meta = self.meta.write();
            for list_name in ["main", "craft", "armor", "offhand"] {
                if let Some(slots) = meta.inventories.get_mut(list_name) {
                    for slot in slots.iter_mut() {
                        if !slot.is_empty() {
                            dropped.push(slot.clone());
                            *slot = ItemStackData::default();
                        }
                    }
                }
            }
            dropped
        }
    }

    pub fn drain_player_inventory_for_death(
        state: &Arc<RwLock<ObjectState>>,
        keep_inventory: bool,
    ) -> Vec<ItemStackData> {
        state.write().drain_inventory_for_death_locked(keep_inventory)
    }

    pub fn format_death_cause(reason_type: &str) -> &'static str {
        match reason_type.trim().to_ascii_lowercase().as_str() {
            "fall" => "Fell from a high place",
            "drown" => "Drowned",
            "in_wall" => "Suffocated in a wall",
            "punch" => "Slain in combat",
            "falling_node" => "Squashed by a falling block",
            "node_damage" => "Killed by hazardous terrain",
            "starve" => "Starved to death",
            _ => "Died",
        }
    }
}

pub mod core_api {
    use glam::Vec3;

    use crate::registry::{EngineRegistries, SoundSpec, CONTENT_UNKNOWN};
    use crate::world::ItemStackData;

    #[derive(Debug, Clone)]
    pub struct PendingSoundEvent {
        pub spec: SoundSpec,
        pub pos: Option<Vec3>,
        pub gain: f32,
    }

    #[derive(Debug, Clone)]
    pub struct FormspecRequest {
        pub player_name: String,
        pub formname: String,
        pub formspec: String,
    }

    #[derive(Debug, Clone)]
    pub struct CraftOutput {
        pub item: ItemStackData,
        pub time: f32,
        pub decrements: Vec<ItemStackData>,
        pub replacements: Vec<ItemStackData>,
    }

    pub fn parse_color_str(s: &str) -> Option<[u8; 4]> {
        let clean = s.trim();
        if let Some(hex) = clean.strip_prefix('#') {
            if hex.len() == 6 {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                return Some([r, g, b, 255]);
            } else if hex.len() == 8 {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
                return Some([r, g, b, a]);
            } else if hex.len() == 3 {
                let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
                let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
                let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
                return Some([r, g, b, 255]);
            }
        }
        match clean.to_ascii_lowercase().as_str() {
            "white" => Some([255, 255, 255, 255]),
            "black" => Some([0, 0, 0, 255]),
            "red" => Some([255, 0, 0, 255]),
            "green" => Some([0, 255, 0, 255]),
            "blue" => Some([0, 0, 255, 255]),
            "yellow" => Some([255, 255, 0, 255]),
            _ => None,
        }
    }

    fn ingredient_matches(pattern: &str, item_name: &str, reg: &EngineRegistries) -> bool {
        let pat = pattern.trim();
        if pat.is_empty() {
            return item_name.is_empty();
        }
        if item_name.is_empty() {
            return false;
        }
        let resolved_item = reg.resolve_alias(item_name);
        if let Some(grp_spec) = pat.strip_prefix("group:") {
            let item_def = reg
                .get_item_def(item_name)
                .or_else(|| reg.get_item_def(resolved_item));
            let node_id = reg.get_content_id(item_name);
            let node_def = (node_id != CONTENT_UNKNOWN)
                .then(|| reg.get_node_def(node_id))
                .flatten();
            if item_def.is_none() && node_def.is_none() {
                return false;
            }
            return grp_spec
                .split(',')
                .map(str::trim)
                .filter(|g| !g.is_empty())
                .all(|g| {
                    item_def.and_then(|d| d.groups.get(g).copied()).unwrap_or(0) > 0
                        || node_def.and_then(|d| d.groups.get(g).copied()).unwrap_or(0) > 0
                });
        }
        let resolved_pat = reg.resolve_alias(pat);
        resolved_pat == resolved_item || pat == item_name
    }

    fn trim_shaped_recipe(rows: &[Vec<String>]) -> (usize, usize, Vec<Vec<&str>>) {
        let raw_h = rows.len();
        let raw_w = rows.iter().map(|r| r.len()).max().unwrap_or(0);
        if raw_h == 0 || raw_w == 0 {
            return (0, 0, Vec::new());
        }
        let mut min_r = raw_h;
        let mut max_r = 0usize;
        let mut min_c = raw_w;
        let mut max_c = 0usize;
        for (r, row) in rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                if !cell.trim().is_empty() {
                    min_r = min_r.min(r);
                    max_r = max_r.max(r);
                    min_c = min_c.min(c);
                    max_c = max_c.max(c);
                }
            }
        }
        if min_r > max_r || min_c > max_c {
            return (0, 0, Vec::new());
        }
        let h = max_r - min_r + 1;
        let w = max_c - min_c + 1;
        let mut trimmed = Vec::with_capacity(h);
        for r in min_r..=max_r {
            let mut row_out = Vec::with_capacity(w);
            for c in min_c..=max_c {
                let s = rows[r].get(c).map(|v| v.trim()).unwrap_or("");
                row_out.push(s);
            }
            trimmed.push(row_out);
        }
        (w, h, trimmed)
    }

    fn match_shapeless_backtrack(
        reqs: &[&str],
        inputs: &[&str],
        used: &mut [bool],
        idx: usize,
        reg: &EngineRegistries,
    ) -> bool {
        if idx >= reqs.len() {
            return true;
        }
        let pat = reqs[idx];
        for (i, &item) in inputs.iter().enumerate() {
            if !used[i] && ingredient_matches(pat, item, reg) {
                used[i] = true;
                if match_shapeless_backtrack(reqs, inputs, used, idx + 1, reg) {
                    return true;
                }
                used[i] = false;
            }
        }
        false
    }

    pub fn resolve_craft_recipe(
        reg: &EngineRegistries,
        grid: &[ItemStackData],
        width: usize,
        method: &str,
    ) -> Option<CraftOutput> {
        if method == "cooking" || method == "fuel" {
            let non_empty_idx = grid.iter().position(|s| !s.is_empty())?;
            let item_name = grid[non_empty_idx].name.as_str();
            for r in &reg.crafts {
                if r.recipe_type != method {
                    continue;
                }
                let Some(pat) = r.recipe.first().and_then(|v| v.first()).map(String::as_str) else {
                    continue;
                };
                if ingredient_matches(pat, item_name, reg) {
                    let mut decrements = grid.to_vec();
                    let mut replacements = Vec::new();
                    if let Some(slot) = decrements.get_mut(non_empty_idx) {
                        let rep_opt = r
                            .replacements
                            .iter()
                            .find(|(from, _)| ingredient_matches(from, &slot.name, reg))
                            .map(|(_, rep)| ItemStackData::from_spec(rep));
                        slot.count = slot.count.saturating_sub(1);
                        if slot.count == 0 {
                            if let Some(ref rep_item) = rep_opt {
                                *slot = rep_item.clone();
                            } else {
                                *slot = ItemStackData::default();
                            }
                        }
                        if let Some(rep_item) = rep_opt {
                            replacements.push(rep_item);
                        }
                    }
                    let out_item = if method == "cooking" {
                        ItemStackData::from_spec(&r.output)
                    } else {
                        ItemStackData::default()
                    };
                    let time = if method == "cooking" {
                        r.cooktime.max(0.1)
                    } else {
                        r.burntime.max(0.1)
                    };
                    return Some(CraftOutput {
                        item: out_item,
                        time,
                        decrements,
                        replacements,
                    });
                }
            }
            return None;
        }

        let w = width.max(1);
        let h = (grid.len() + w - 1) / w;
        let mut min_r = h;
        let mut max_r = 0usize;
        let mut min_c = w;
        let mut max_c = 0usize;
        let mut non_empty_indices = Vec::new();

        for (idx, stack) in grid.iter().enumerate() {
            if !stack.is_empty() {
                let r = idx / w;
                let c = idx % w;
                min_r = min_r.min(r);
                max_r = max_r.max(r);
                min_c = min_c.min(c);
                max_c = max_c.max(c);
                non_empty_indices.push(idx);
            }
        }
        if non_empty_indices.is_empty() {
            return None;
        }

        let sub_w = max_c - min_c + 1;
        let sub_h = max_r - min_r + 1;

        for r in &reg.crafts {
            let is_shaped =
                r.recipe_type == "shaped" || r.recipe_type == "normal" || r.recipe_type.is_empty();
            let matched = if is_shaped {
                let (rw, rh, pat_rows) = trim_shaped_recipe(&r.recipe);
                if rw == sub_w && rh == sub_h && rw > 0 && rh > 0 {
                    let mut ok = true;
                    'row_loop: for rr in 0..rh {
                        for cc in 0..rw {
                            let gi = (min_r + rr) * w + (min_c + cc);
                            let item_name = grid.get(gi).map(|s| s.name.as_str()).unwrap_or("");
                            if !ingredient_matches(pat_rows[rr][cc], item_name, reg) {
                                ok = false;
                                break 'row_loop;
                            }
                        }
                    }
                    ok
                } else {
                    false
                }
            } else if r.recipe_type == "shapeless" {
                let reqs: Vec<&str> = r
                    .recipe
                    .iter()
                    .flat_map(|row| row.iter().map(|s| s.trim()))
                    .filter(|s| !s.is_empty())
                    .collect();
                if reqs.len() == non_empty_indices.len() && !reqs.is_empty() {
                    let inputs: Vec<&str> = non_empty_indices
                        .iter()
                        .map(|&i| grid[i].name.as_str())
                        .collect();
                    let mut used = vec![false; inputs.len()];
                    match_shapeless_backtrack(&reqs, &inputs, &mut used, 0, reg)
                } else {
                    false
                }
            } else {
                false
            };

            if matched {
                let out_item = ItemStackData::from_spec(&r.output);
                if out_item.is_empty() {
                    continue;
                }
                let mut decrements = grid.to_vec();
                let mut replacements = Vec::new();
                for &idx in &non_empty_indices {
                    if let Some(slot) = decrements.get_mut(idx) {
                        if let Some((_, rep)) = r
                            .replacements
                            .iter()
                            .find(|(from, _)| ingredient_matches(from, &slot.name, reg))
                        {
                            replacements.push(ItemStackData::from_spec(rep));
                        }
                        slot.count = slot.count.saturating_sub(1);
                        if slot.count == 0 {
                            *slot = ItemStackData::default();
                        }
                    }
                }
                return Some(CraftOutput {
                    item: out_item,
                    time: 0.0,
                    decrements,
                    replacements,
                });
            }
        }
        None
    }
}

pub use self::core_api::{resolve_craft_recipe, CraftOutput, PendingSoundEvent};
pub use self::userdata::{
    cubex_to_lua_pos, drain_player_inventory_for_death, format_death_cause, lua_to_cubex_pos,
    ItemStackData, ObjectState,
};
pub use crate::registry::{compute_dig_params, compute_dig_params_with_wear, DigParams};

#[derive(Debug, Clone)]
pub struct ModSpec {
    pub name: String,
}

#[derive(Debug, Default)]
pub struct LuaEngineSharedStub {
    pub next_entity_id: RwLock<u64>,
}

/// WebAssembly compatibility shim for optional `LuaRuntime` hooks in shared UI/physics modules.
pub struct LuaRuntime {
    pub shared: Arc<LuaEngineSharedStub>,
}

impl Default for LuaRuntime {
    fn default() -> Self {
        Self {
            shared: Arc::new(LuaEngineSharedStub::default()),
        }
    }
}

impl LuaRuntime {
    pub fn dig_node(&self, _pos: IVec3, _player: &Arc<RwLock<ObjectState>>) -> bool {
        false
    }

    pub fn boost_spawned_item_drops(&self, _eid: u64, _pos: IVec3) -> Vec<String> {
        Vec::new()
    }

    pub fn has_mcl_item_entity(&self) -> bool {
        false
    }

    pub fn get_node_drops(
        &self,
        _name: &str,
        _tool: Option<&str>,
        _player: Option<&Arc<RwLock<ObjectState>>>,
    ) -> Vec<String> {
        Vec::new()
    }

    pub fn spawn_physical_item_drop(&self, _pos: IVec3, _spec: &str) {}

    pub fn take_spawned_item_drops(&self, _eid: u64) -> Vec<String> {
        Vec::new()
    }

    pub fn rightclick_or_place_node_with_sneak(
        &self,
        _under: IVec3,
        _above: IVec3,
        _player: &Arc<RwLock<ObjectState>>,
        _sneak: bool,
    ) -> bool {
        false
    }

    pub fn invoke_on_construct(&self, _pos: IVec3) {}

    pub fn invoke_item_on_use(&self, _player: &Arc<RwLock<ObjectState>>) -> bool {
        false
    }

    pub fn allow_metadata_inventory_put(
        &self,
        _pos: IVec3,
        _list: &str,
        _index_1based: usize,
        stack: &ItemStackData,
        _player: &Arc<RwLock<ObjectState>>,
    ) -> u16 {
        stack.count
    }

    pub fn allow_metadata_inventory_take(
        &self,
        _pos: IVec3,
        _list: &str,
        _index_1based: usize,
        stack: &ItemStackData,
        _player: &Arc<RwLock<ObjectState>>,
    ) -> u16 {
        stack.count
    }

    #[allow(clippy::too_many_arguments)]
    pub fn allow_metadata_inventory_move(
        &self,
        _pos: IVec3,
        _from_list: &str,
        _from_index_1based: usize,
        _to_list: &str,
        _to_index_1based: usize,
        count: u16,
        _player: &Arc<RwLock<ObjectState>>,
    ) -> u16 {
        count
    }

    pub fn on_metadata_inventory_put(
        &self,
        _pos: IVec3,
        _list: &str,
        _index_1based: usize,
        _stack: &ItemStackData,
        _player: &Arc<RwLock<ObjectState>>,
    ) {
    }

    pub fn on_metadata_inventory_take(
        &self,
        _pos: IVec3,
        _list: &str,
        _index_1based: usize,
        _stack: &ItemStackData,
        _player: &Arc<RwLock<ObjectState>>,
    ) {
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_metadata_inventory_move(
        &self,
        _pos: IVec3,
        _from_list: &str,
        _from_index_1based: usize,
        _to_list: &str,
        _to_index_1based: usize,
        _count: u16,
        _player: &Arc<RwLock<ObjectState>>,
    ) {
    }
}
