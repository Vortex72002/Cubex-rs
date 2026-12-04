use crate::registry::{
    CraftRecipe, DrawType, EngineRegistries, ItemDef, NodeDef, NodeDrop, TileSpec,
    ToolCapabilities, ToolGroupCap,
};
use crate::textures::TILE_SIZE;
use image::{Rgba, RgbaImage};
use std::collections::HashMap;

fn hash2(x: u32, y: u32, seed: u32) -> u32 {
    let mut h = x.wrapping_mul(374761393)
        ^ y.wrapping_mul(668265263)
        ^ seed.wrapping_mul(2147483647);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^ (h >> 16)
}

fn shade(rgb: [u8; 3], delta: i32) -> Rgba<u8> {
    Rgba([
        (rgb[0] as i32 + delta).clamp(0, 255) as u8,
        (rgb[1] as i32 + delta).clamp(0, 255) as u8,
        (rgb[2] as i32 + delta).clamp(0, 255) as u8,
        255,
    ])
}

fn tex_noise(base: [u8; 3], spread: i32, seed: u32) -> RgbaImage {
    let mut img = RgbaImage::new(TILE_SIZE, TILE_SIZE);
    let span = (spread * 2 + 1).max(1) as u32;
    for y in 0..TILE_SIZE {
        for x in 0..TILE_SIZE {
            let d = (hash2(x / 2, y / 2, seed) % span) as i32 - spread;
            img.put_pixel(x, y, shade(base, d));
        }
    }
    img
}

fn tex_ore(host: [u8; 3], vein: [u8; 3], hi: [u8; 3], seed: u32) -> RgbaImage {
    let mut img = tex_noise(host, 14, seed);
    let pts = [(3u32, 3u32), (10, 4), (5, 8), (11, 10), (3, 12), (8, 13)];
    for &(ox, oy) in &pts {
        let sx = (ox + (hash2(ox, oy, seed) % 2)) % 14 + 1;
        let sy = (oy + (hash2(oy, ox, seed ^ 19) % 2)) % 14 + 1;
        for dy in 0..2 {
            for dx in 0..2 {
                let c = if dx + dy == 0 { hi } else { vein };
                img.put_pixel(sx * 2 + dx, sy * 2 + dy, Rgba([c[0], c[1], c[2], 255]));
            }
        }
    }
    img
}

fn tex_frame(outer: [u8; 3], inset: [u8; 3], seed: u32) -> RgbaImage {
    let mut img = tex_noise(outer, 10, seed);
    for y in 0..TILE_SIZE {
        for x in 0..TILE_SIZE {
            let gx = x / 2;
            let gy = y / 2;
            if (4..12).contains(&gx) && (4..12).contains(&gy) {
                let d = (hash2(gx, gy, seed ^ 0x55aa) % 15) as i32 - 7;
                img.put_pixel(x, y, shade(inset, d));
            }
        }
    }
    img
}

fn tex_portal(base: [u8; 3], swirl: [u8; 3], alpha: u8, seed: u32) -> RgbaImage {
    let mut img = RgbaImage::new(TILE_SIZE, TILE_SIZE);
    for y in 0..TILE_SIZE {
        for x in 0..TILE_SIZE {
            let gx = x as i32 / 2 - 8;
            let gy = y as i32 / 2 - 8;
            let ring = ((gx * gx + gy * gy) as f32).sqrt() as i32;
            let col = if ring % 3 == 0 { swirl } else { base };
            let d = (hash2(x / 2, y / 2, seed) % 17) as i32 - 8;
            let mut p = shade(col, d);
            p.0[3] = alpha;
            img.put_pixel(x, y, p);
        }
    }
    img
}

fn tex_orb(core: [u8; 3], rim: [u8; 3]) -> RgbaImage {
    let mut img = RgbaImage::from_pixel(TILE_SIZE, TILE_SIZE, Rgba([0, 0, 0, 0]));
    for y in 5..27 {
        for x in 5..27 {
            let dx = x as i32 - 16;
            let dy = y as i32 - 16;
            let r2 = dx * dx + dy * dy;
            if r2 <= 96 {
                let c = if r2 > 60 { rim } else { core };
                img.put_pixel(x, y, Rgba([c[0], c[1], c[2], 255]));
            }
        }
    }
    img
}

fn tex_ingot(body: [u8; 3], edge: [u8; 3]) -> RgbaImage {
    let mut img = RgbaImage::from_pixel(TILE_SIZE, TILE_SIZE, Rgba([0, 0, 0, 0]));
    for y in 10..22 {
        for x in 6..26 {
            let is_edge = y <= 11 || y >= 20 || x <= 7 || x >= 24;
            let c = if is_edge { edge } else { body };
            img.put_pixel(x, y, Rgba([c[0], c[1], c[2], 255]));
        }
    }
    img
}

fn tex_armor(plate: [u8; 3], trim: [u8; 3]) -> RgbaImage {
    let mut img = RgbaImage::from_pixel(TILE_SIZE, TILE_SIZE, Rgba([0, 0, 0, 0]));
    for y in 6..26 {
        for x in 6..26 {
            let in_shoulder = y < 14 && (x < 10 || x >= 22);
            let in_torso = (10..22).contains(&x);
            if in_shoulder || in_torso {
                let is_trim = y == 6 || x == 10 || x == 21 || y == 25;
                let c = if is_trim { trim } else { plate };
                img.put_pixel(x, y, Rgba([c[0], c[1], c[2], 255]));
            }
        }
    }
    img
}

fn tex_tool(head: [u8; 3], hilt: [u8; 3], is_sword: bool) -> RgbaImage {
    let mut img = RgbaImage::from_pixel(TILE_SIZE, TILE_SIZE, Rgba([0, 0, 0, 0]));
    let mut put = |gx: i32, gy: i32, col: [u8; 3]| {
        if (0..16).contains(&gx) && (0..16).contains(&gy) {
            for dy in 0..2 {
                for dx in 0..2 {
                    img.put_pixel(
                        (gx * 2 + dx) as u32,
                        (gy * 2 + dy) as u32,
                        Rgba([col[0], col[1], col[2], 255]),
                    );
                }
            }
        }
    };
    if is_sword {
        for i in 2..5 {
            put(i, 15 - i, hilt);
        }
        put(4, 9, hilt);
        put(6, 11, hilt);
        for i in 5..14 {
            put(i, 15 - i, head);
            if i < 13 {
                put(i + 1, 15 - i, head);
            }
        }
    } else {
        for i in 2..13 {
            put(i, 15 - i, hilt);
        }
        for x in 4..13 {
            put(x, 2, head);
        }
        for y in 3..9 {
            put(13, y, head);
        }
        put(12, 3, head);
    }
    img
}

fn groups_map(pairs: &[(&str, i32)]) -> HashMap<String, i32> {
    pairs.iter().map(|&(k, v)| (k.to_string(), v)).collect()
}

fn reg_block(
    reg: &mut EngineRegistries,
    name: &str,
    desc: &str,
    tex: &str,
    light_source: u8,
    damage_per_second: i32,
    groups: &[(&str, i32)],
    drop: NodeDrop,
) {
    let grp = groups_map(groups);
    reg.register_node(NodeDef {
        name: name.into(),
        description: desc.into(),
        drawtype: DrawType::Normal,
        walkable: true,
        pointable: true,
        diggable: true,
        light_source,
        damage_per_second,
        tiles: vec![TileSpec {
            name: tex.into(),
            color: None,
        }],
        groups: grp.clone(),
        drop,
        inventory_image: tex.into(),
        wield_image: tex.into(),
        stack_max: 64,
        ..Default::default()
    });
    reg.register_item(ItemDef {
        name: name.into(),
        item_type: "node".into(),
        description: desc.into(),
        inventory_image: tex.into(),
        wield_image: tex.into(),
        stack_max: 64,
        groups: grp,
        is_node: true,
        ..Default::default()
    });
}

fn reg_portal_node(reg: &mut EngineRegistries, name: &str, desc: &str, tex: &str, light_source: u8, group_tag: &str) {
    let grp = groups_map(&[("portal", 1), (group_tag, 1), ("not_in_creative_inventory", 1)]);
    reg.register_node(NodeDef {
        name: name.into(),
        description: desc.into(),
        drawtype: DrawType::Glasslike,
        walkable: false,
        pointable: false,
        diggable: false,
        sunlight_propagates: true,
        light_source,
        use_texture_alpha: "blend".into(),
        tiles: vec![TileSpec {
            name: tex.into(),
            color: None,
        }],
        groups: grp,
        drop: NodeDrop::Empty,
        ..Default::default()
    });
}

fn reg_craft_item(
    reg: &mut EngineRegistries,
    name: &str,
    desc: &str,
    tex: &str,
    groups: &[(&str, i32)],
) {
    reg.register_item(ItemDef {
        name: name.into(),
        item_type: "craft".into(),
        description: desc.into(),
        inventory_image: tex.into(),
        wield_image: tex.into(),
        stack_max: 64,
        groups: groups_map(groups),
        is_node: false,
        ..Default::default()
    });
}

fn reg_prog_tool(
    reg: &mut EngineRegistries,
    name: &str,
    desc: &str,
    tex: &str,
    is_sword: bool,
    level: i32,
    speed: f32,
    uses: i32,
    damage: i32,
) {
    let cap_key = if is_sword { "swordy" } else { "pickaxey" };
    let mut times = HashMap::new();
    for lvl in 1..=5 {
        times.insert(lvl, (1.8 / speed).max(0.06));
    }
    let mut groupcaps = HashMap::new();
    groupcaps.insert(
        cap_key.to_string(),
        ToolGroupCap {
            times,
            uses,
            maxlevel: level,
        },
    );
    let mut damage_groups = HashMap::new();
    damage_groups.insert("fleshy".into(), damage);
    reg.register_item(ItemDef {
        name: name.into(),
        item_type: "tool".into(),
        description: desc.into(),
        inventory_image: tex.into(),
        wield_image: tex.into(),
        stack_max: 1,
        groups: groups_map(&[(cap_key, level), ("tool", 1)]),
        is_node: false,
        tool_capabilities: Some(ToolCapabilities {
            full_punch_interval: 0.4,
            max_drop_level: level,
            groupcaps,
            damage_groups,
            punch_attack_uses: uses,
        }),
        range: Some(4.8),
        liquids_pointable: false,
    });
}

fn push_recipe(reg: &mut EngineRegistries, output: &str, rows: &[&[&str]]) {
    reg.crafts.push(CraftRecipe {
        recipe_type: "normal".into(),
        output: output.into(),
        recipe: rows
            .iter()
            .map(|r| r.iter().map(|&c| c.to_string()).collect())
            .collect(),
        replacements: Vec::new(),
        cooktime: 0.0,
        burntime: 0.0,
    });
}

/// Register all Alpha v0.3.0 3-Dimension Progression blocks, ores, tools, items, and recipes.
pub fn register_progression_catalog(reg: &mut EngineRegistries) {
    // Dimension 1 — Overworld Deep Slate, Copper, Rift-Quartz, Amber & Ash Portal
    reg_block(
        reg,
        "cubex:ancient_slate",
        "Ancient Slate",
        "cubex_ancient_slate.png",
        0,
        0,
        &[("pickaxey", 1), ("material_stone", 1), ("stone", 1)],
        NodeDrop::Default,
    );
    reg_block(
        reg,
        "cubex:copper_ore",
        "Copper Ore",
        "cubex_copper_ore.png",
        0,
        0,
        &[("pickaxey", 1), ("material_stone", 1)],
        NodeDrop::Single("cubex:copper_ingot".into()),
    );
    reg_block(
        reg,
        "cubex:rift_quartz_ore",
        "Rift-Quartz Ore",
        "cubex_rift_quartz_ore.png",
        4,
        0,
        &[("pickaxey", 2), ("material_stone", 1)],
        NodeDrop::Single("cubex:rift_quartz".into()),
    );
    reg_block(
        reg,
        "cubex:amber_ore",
        "Amber Ore",
        "cubex_amber_ore.png",
        3,
        0,
        &[("pickaxey", 2), ("material_stone", 1)],
        NodeDrop::Single("cubex:amber_gem".into()),
    );
    reg_block(
        reg,
        "cubex:ash_portal_frame",
        "Ash-Forge Portal Frame",
        "cubex_ash_portal_frame.png",
        2,
        0,
        &[("pickaxey", 2), ("material_stone", 1)],
        NodeDrop::Default,
    );
    reg_portal_node(
        reg,
        "cubex:ash_portal",
        "Ash-Forge Portal",
        "cubex_ash_portal.png",
        12,
        "ash_portal",
    );

    // Dimension 2 — The Ash-Forge / Molten Realm
    reg_block(
        reg,
        "cubex:scorched_basalt",
        "Scorched Basalt",
        "cubex_scorched_basalt.png",
        0,
        0,
        &[("pickaxey", 1), ("material_stone", 1)],
        NodeDrop::Default,
    );
    reg_block(
        reg,
        "cubex:ashstone",
        "Ashstone",
        "cubex_ashstone.png",
        0,
        0,
        &[("pickaxey", 1), ("material_stone", 1)],
        NodeDrop::Default,
    );
    reg_block(
        reg,
        "cubex:magma_vent",
        "Magma Vent",
        "cubex_magma_vent.png",
        12,
        2,
        &[("pickaxey", 2), ("material_stone", 1)],
        NodeDrop::Default,
    );
    reg_block(
        reg,
        "cubex:ignis_ore",
        "Ignis Pyrite Ore",
        "cubex_ignis_ore.png",
        6,
        0,
        &[("pickaxey", 3), ("material_stone", 1)],
        NodeDrop::Single("cubex:ignis_ingot".into()),
    );
    reg_block(
        reg,
        "cubex:obsidian_steel_ore",
        "Obsidian-Steel Ore",
        "cubex_obsidian_steel_ore.png",
        0,
        0,
        &[("pickaxey", 3), ("material_stone", 1)],
        NodeDrop::Single("cubex:obsidian_steel_ingot".into()),
    );
    reg_block(
        reg,
        "cubex:end_portal_frame",
        "End Portal Frame",
        "cubex_end_portal_frame.png",
        4,
        0,
        &[("pickaxey", 3), ("material_stone", 1)],
        NodeDrop::Default,
    );
    reg_portal_node(
        reg,
        "cubex:end_portal",
        "End Portal",
        "cubex_end_portal.png",
        14,
        "end_portal",
    );

    // Dimension 3 — The End
    reg_block(
        reg,
        "cubex:end_stone",
        "Void-Stone",
        "cubex_end_stone.png",
        0,
        0,
        &[("pickaxey", 1), ("material_stone", 1)],
        NodeDrop::Default,
    );
    reg_block(
        reg,
        "cubex:chorus_stem",
        "Chorus Stem",
        "cubex_chorus_stem.png",
        0,
        0,
        &[("axey", 1), ("handy", 1)],
        NodeDrop::Default,
    );
    reg_block(
        reg,
        "cubex:chorus_flower",
        "Chorus Blossom",
        "cubex_chorus_flower.png",
        5,
        0,
        &[("handy", 1), ("dig_immediate", 2)],
        NodeDrop::Default,
    );
    reg_block(
        reg,
        "cubex:voidite_ore",
        "Voidite Ore",
        "cubex_voidite_ore.png",
        7,
        0,
        &[("pickaxey", 4), ("material_stone", 1)],
        NodeDrop::Single("cubex:voidite_ingot".into()),
    );
    reg_block(
        reg,
        "cubex:ender_crystal_ore",
        "Ender-Crystal Ore",
        "cubex_ender_crystal_ore.png",
        9,
        0,
        &[("pickaxey", 4), ("material_stone", 1)],
        NodeDrop::Single("cubex:ender_crystal_shard".into()),
    );
    reg_block(
        reg,
        "cubex:dragon_egg",
        "Dragon Egg",
        "cubex_dragon_egg.png",
        8,
        0,
        &[("handy", 1), ("pickaxey", 1)],
        NodeDrop::Default,
    );
    reg_portal_node(
        reg,
        "cubex:end_exit_portal",
        "End Exit Portal",
        "cubex_end_exit_portal.png",
        15,
        "end_exit_portal",
    );

    // Craft items, progression keys & armors
    reg_craft_item(reg, "cubex:copper_ingot", "Copper Ingot", "cubex_copper_ingot.png", &[("ingot", 1)]);
    reg_craft_item(reg, "cubex:rift_quartz", "Rift-Quartz Shard", "cubex_rift_quartz.png", &[("gem", 1)]);
    reg_craft_item(reg, "cubex:amber_gem", "Ancient Amber", "cubex_amber_gem.png", &[("gem", 1)]);
    reg_craft_item(reg, "cubex:ash_igniter", "Ash-Forge Igniter", "cubex_ash_igniter.png", &[("tool", 1)]);
    reg_craft_item(reg, "cubex:ignis_ingot", "Ignis Pyrite Ingot", "cubex_ignis_ingot.png", &[("ingot", 1)]);
    reg_craft_item(reg, "cubex:obsidian_steel_ingot", "Obsidian-Steel Ingot", "cubex_obsidian_steel_ingot.png", &[("ingot", 1)]);
    reg_craft_item(reg, "cubex:ashen_core", "Ashen Core (Rift Catalyst)", "cubex_ashen_core.png", &[("boss_drop", 1)]);
    reg_craft_item(reg, "cubex:ender_pearl", "Ender Pearl", "cubex_ender_pearl.png", &[("ender", 1)]);
    reg_craft_item(reg, "cubex:eye_of_ender", "Eye of Ender", "cubex_eye_of_ender.png", &[("portal_key", 1)]);
    reg_craft_item(reg, "cubex:voidite_ingot", "Voidite Ingot", "cubex_voidite_ingot.png", &[("ingot", 1)]);
    reg_craft_item(reg, "cubex:ender_crystal_shard", "Ender-Crystal Shard", "cubex_ender_crystal_shard.png", &[("gem", 1)]);
    reg_craft_item(reg, "cubex:armor_ash_plate", "Ash-Forged Heat Armor", "cubex_armor_ash_plate.png", &[("armor", 4), ("armor_fire", 1)]);
    reg_craft_item(reg, "cubex:armor_voidite", "Voidite Plate Armor", "cubex_armor_voidite.png", &[("armor", 8), ("armor_void", 1)]);

    // Tiered Tools & Weapons
    reg_prog_tool(reg, "cubex:pick_copper", "Copper Pickaxe", "cubex_pick_copper.png", false, 2, 2.2, 220, 3);
    reg_prog_tool(reg, "cubex:sword_copper", "Copper Sword", "cubex_sword_copper.png", true, 2, 1.8, 220, 6);
    reg_prog_tool(reg, "cubex:pick_obsidian_steel", "Obsidian-Steel Pickaxe", "cubex_pick_obsidian_steel.png", false, 4, 3.8, 720, 5);
    reg_prog_tool(reg, "cubex:sword_ignis", "Ignis Pyrite Blade", "cubex_sword_ignis.png", true, 4, 2.6, 720, 9);
    reg_prog_tool(reg, "cubex:pick_voidite", "Voidite Pickaxe", "cubex_pick_voidite.png", false, 5, 5.4, 2048, 6);
    reg_prog_tool(reg, "cubex:sword_voidite", "Voidite Greatsword", "cubex_sword_voidite.png", true, 5, 3.4, 2048, 13);

    // Progression Crafting Recipes
    push_recipe(
        reg,
        "cubex:ash_portal_frame 4",
        &[
            &["mcl_core:cobble", "cubex:copper_ingot"],
            &["cubex:copper_ingot", "cubex:rift_quartz"],
        ],
    );
    push_recipe(
        reg,
        "cubex:ash_igniter",
        &[&["cubex:copper_ingot"], &["cubex:amber_gem"]],
    );
    push_recipe(
        reg,
        "cubex:pick_copper",
        &[
            &["cubex:copper_ingot", "cubex:copper_ingot", "cubex:copper_ingot"],
            &["", "mcl_core:stick", ""],
            &["", "mcl_core:stick", ""],
        ],
    );
    push_recipe(
        reg,
        "cubex:sword_copper",
        &[&["cubex:copper_ingot"], &["cubex:copper_ingot"], &["mcl_core:stick"]],
    );
    push_recipe(
        reg,
        "cubex:pick_obsidian_steel",
        &[
            &["cubex:obsidian_steel_ingot", "cubex:obsidian_steel_ingot", "cubex:obsidian_steel_ingot"],
            &["", "mcl_core:stick", ""],
            &["", "mcl_core:stick", ""],
        ],
    );
    push_recipe(
        reg,
        "cubex:sword_ignis",
        &[&["cubex:ignis_ingot"], &["cubex:ignis_ingot"], &["mcl_core:stick"]],
    );
    push_recipe(
        reg,
        "cubex:armor_ash_plate",
        &[
            &["cubex:obsidian_steel_ingot", "", "cubex:obsidian_steel_ingot"],
            &["cubex:obsidian_steel_ingot", "cubex:ignis_ingot", "cubex:obsidian_steel_ingot"],
            &["cubex:obsidian_steel_ingot", "cubex:obsidian_steel_ingot", "cubex:obsidian_steel_ingot"],
        ],
    );
    push_recipe(
        reg,
        "cubex:eye_of_ender",
        &[&["cubex:ashen_core"], &["cubex:rift_quartz"]],
    );
    push_recipe(
        reg,
        "cubex:eye_of_ender",
        &[&["cubex:ashen_core"], &["cubex:ender_pearl"]],
    );
    push_recipe(
        reg,
        "cubex:end_portal_frame 4",
        &[
            &["cubex:obsidian_steel_ingot", "cubex:ashen_core"],
            &["cubex:ashen_core", "cubex:obsidian_steel_ingot"],
        ],
    );
    push_recipe(
        reg,
        "cubex:pick_voidite",
        &[
            &["cubex:voidite_ingot", "cubex:voidite_ingot", "cubex:voidite_ingot"],
            &["", "mcl_core:stick", ""],
            &["", "mcl_core:stick", ""],
        ],
    );
    push_recipe(
        reg,
        "cubex:sword_voidite",
        &[&["cubex:voidite_ingot"], &["cubex:voidite_ingot"], &["mcl_core:stick"]],
    );
    push_recipe(
        reg,
        "cubex:armor_voidite",
        &[
            &["cubex:voidite_ingot", "", "cubex:voidite_ingot"],
            &["cubex:voidite_ingot", "cubex:ender_crystal_shard", "cubex:voidite_ingot"],
            &["cubex:voidite_ingot", "cubex:voidite_ingot", "cubex:voidite_ingot"],
        ],
    );
}

/// Synthesize crisp 32x32 procedural pixel-art textures for every progression item and block.
pub fn build_progression_textures() -> HashMap<String, RgbaImage> {
    let mut t = HashMap::new();
    // D1 Overworld
    t.insert("cubex_ancient_slate.png".into(), tex_noise([66, 72, 84], 12, 501));
    t.insert("cubex_copper_ore.png".into(), tex_ore([116, 118, 124], [198, 114, 62], [238, 156, 98], 502));
    t.insert("cubex_rift_quartz_ore.png".into(), tex_ore([72, 76, 88], [166, 212, 246], [232, 246, 255], 503));
    t.insert("cubex_amber_ore.png".into(), tex_ore([72, 76, 88], [224, 152, 34], [255, 214, 92], 504));
    t.insert("cubex_ash_portal_frame.png".into(), tex_frame([46, 36, 44], [224, 126, 42], 505));
    t.insert("cubex_ash_portal.png".into(), tex_portal([236, 96, 24], [255, 198, 66], 188, 506));

    // D2 Ash-Forge
    t.insert("cubex_scorched_basalt.png".into(), tex_noise([54, 48, 52], 14, 510));
    t.insert("cubex_ashstone.png".into(), tex_noise([98, 86, 82], 15, 511));
    t.insert("cubex_magma_vent.png".into(), tex_ore([48, 22, 18], [244, 108, 22], [255, 226, 86], 512));
    t.insert("cubex_ignis_ore.png".into(), tex_ore([54, 48, 52], [252, 146, 38], [255, 232, 124], 513));
    t.insert("cubex_obsidian_steel_ore.png".into(), tex_ore([44, 38, 52], [116, 138, 168], [178, 202, 232], 514));
    t.insert("cubex_end_portal_frame.png".into(), tex_frame([58, 112, 108], [148, 92, 238], 515));
    t.insert("cubex_end_portal.png".into(), tex_portal([126, 36, 206], [198, 112, 255], 195, 516));

    // D3 The End
    t.insert("cubex_end_stone.png".into(), tex_noise([218, 214, 158], 14, 520));
    t.insert("cubex_chorus_stem.png".into(), tex_noise([118, 82, 124], 14, 521));
    t.insert("cubex_chorus_flower.png".into(), tex_frame([164, 118, 186], [238, 222, 250], 522));
    t.insert("cubex_voidite_ore.png".into(), tex_ore([218, 214, 158], [92, 44, 168], [176, 112, 255], 523));
    t.insert("cubex_ender_crystal_ore.png".into(), tex_ore([218, 214, 158], [224, 72, 212], [255, 178, 248], 524));
    t.insert("cubex_dragon_egg.png".into(), tex_frame([24, 18, 32], [186, 56, 218], 525));
    t.insert("cubex_end_exit_portal.png".into(), tex_portal([18, 12, 34], [92, 214, 244], 215, 526));

    // Items, armors & tools
    t.insert("cubex_copper_ingot.png".into(), tex_ingot([216, 124, 68], [148, 76, 34]));
    t.insert("cubex_rift_quartz.png".into(), tex_orb([188, 232, 255], [98, 156, 212]));
    t.insert("cubex_amber_gem.png".into(), tex_orb([242, 168, 42], [164, 92, 16]));
    t.insert("cubex_ash_igniter.png".into(), tex_orb([255, 136, 38], [168, 48, 16]));
    t.insert("cubex_ignis_ingot.png".into(), tex_ingot([252, 156, 48], [176, 72, 18]));
    t.insert("cubex_obsidian_steel_ingot.png".into(), tex_ingot([132, 152, 182], [62, 68, 88]));
    t.insert("cubex_ashen_core.png".into(), tex_orb([255, 92, 28], [255, 224, 102]));
    t.insert("cubex_ender_pearl.png".into(), tex_orb([36, 168, 148], [14, 76, 68]));
    t.insert("cubex_eye_of_ender.png".into(), tex_orb([124, 236, 176], [74, 34, 132]));
    t.insert("cubex_voidite_ingot.png".into(), tex_ingot([144, 82, 232], [68, 32, 128]));
    t.insert("cubex_ender_crystal_shard.png".into(), tex_orb([244, 118, 248], [146, 32, 178]));
    t.insert("cubex_armor_ash_plate.png".into(), tex_armor([132, 146, 172], [244, 124, 34]));
    t.insert("cubex_armor_voidite.png".into(), tex_armor([112, 62, 188], [224, 128, 255]));
    t.insert("cubex_pick_copper.png".into(), tex_tool([222, 128, 72], [116, 78, 42], false));
    t.insert("cubex_sword_copper.png".into(), tex_tool([222, 128, 72], [116, 78, 42], true));
    t.insert("cubex_pick_obsidian_steel.png".into(), tex_tool([146, 168, 202], [86, 64, 92], false));
    t.insert("cubex_sword_ignis.png".into(), tex_tool([255, 148, 46], [96, 48, 42], true));
    t.insert("cubex_pick_voidite.png".into(), tex_tool([166, 104, 248], [64, 38, 92], false));
    t.insert("cubex_sword_voidite.png".into(), tex_tool([188, 124, 255], [64, 38, 92], true));
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::CONTENT_UNKNOWN;

    #[test]
    fn progression_catalog_registers_blocks_tools_recipes_and_32x32_textures() {
        let mut reg = EngineRegistries::new();
        register_progression_catalog(&mut reg);

        for name in [
            "cubex:ancient_slate",
            "cubex:copper_ore",
            "cubex:rift_quartz_ore",
            "cubex:amber_ore",
            "cubex:ash_portal_frame",
            "cubex:ash_portal",
            "cubex:scorched_basalt",
            "cubex:ashstone",
            "cubex:magma_vent",
            "cubex:ignis_ore",
            "cubex:obsidian_steel_ore",
            "cubex:end_portal_frame",
            "cubex:end_portal",
            "cubex:end_stone",
            "cubex:chorus_stem",
            "cubex:chorus_flower",
            "cubex:voidite_ore",
            "cubex:ender_crystal_ore",
            "cubex:dragon_egg",
            "cubex:end_exit_portal",
        ] {
            assert_ne!(
                reg.get_content_id(name),
                CONTENT_UNKNOWN,
                "Expected registered node {name}"
            );
        }

        for item in [
            "cubex:copper_ingot",
            "cubex:ash_igniter",
            "cubex:ignis_ingot",
            "cubex:obsidian_steel_ingot",
            "cubex:ashen_core",
            "cubex:ender_pearl",
            "cubex:eye_of_ender",
            "cubex:voidite_ingot",
            "cubex:armor_ash_plate",
            "cubex:armor_voidite",
            "cubex:pick_voidite",
            "cubex:sword_voidite",
        ] {
            assert!(
                reg.get_item_def(item).is_some(),
                "Expected registered item {item}"
            );
        }

        let textures = build_progression_textures();
        assert!(textures.len() >= 38);
        for (fname, img) in &textures {
            assert_eq!(img.width(), 32, "Expected 32px width for {fname}");
            assert_eq!(img.height(), 32, "Expected 32px height for {fname}");
        }
    }
}
