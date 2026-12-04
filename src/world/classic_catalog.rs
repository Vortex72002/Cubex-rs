use crate::registry::{
    CraftRecipe, DrawType, EngineRegistries, ItemDef, NodeDef, NodeDrop, TileSpec,
    ToolCapabilities, ToolGroupCap, CONTENT_UNKNOWN,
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

fn tex_bricks(brick: [u8; 3], mortar: [u8; 3], seed: u32) -> RgbaImage {
    let mut img = RgbaImage::new(TILE_SIZE, TILE_SIZE);
    for y in 0..TILE_SIZE {
        let gy = y / 2;
        for x in 0..TILE_SIZE {
            let gx = x / 2;
            let row_off = if (gy / 4) % 2 == 0 { 0 } else { 4 };
            let seam = gy % 4 == 0 || (gx + row_off) % 8 == 0;
            let base = if seam { mortar } else { brick };
            let d = (hash2(gx, gy, seed) % 13) as i32 - 6;
            img.put_pixel(x, y, shade(base, d));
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

fn ensure_block(
    reg: &mut EngineRegistries,
    name: &str,
    desc: &str,
    tex: &str,
    light_source: u8,
    damage_per_second: i32,
    groups: &[(&str, i32)],
    drop: NodeDrop,
) {
    if reg.get_content_id(name) == CONTENT_UNKNOWN {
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
            groups: grp,
            drop,
            inventory_image: tex.into(),
            wield_image: tex.into(),
            stack_max: 64,
            ..Default::default()
        });
    }
    if reg.get_item_def(name).is_none() {
        reg.register_item(ItemDef {
            name: name.into(),
            item_type: "node".into(),
            description: desc.into(),
            inventory_image: tex.into(),
            wield_image: tex.into(),
            stack_max: 64,
            groups: groups_map(groups),
            is_node: true,
            ..Default::default()
        });
    }
}

fn ensure_portal_node(
    reg: &mut EngineRegistries,
    name: &str,
    desc: &str,
    tex: &str,
    light_source: u8,
    group_tag: &str,
) {
    if reg.get_content_id(name) != CONTENT_UNKNOWN {
        return;
    }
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

fn ensure_craft_item(
    reg: &mut EngineRegistries,
    name: &str,
    desc: &str,
    tex: &str,
    groups: &[(&str, i32)],
) {
    if reg.get_item_def(name).is_some() {
        return;
    }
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

#[allow(clippy::too_many_arguments)]
fn ensure_tool(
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
    if reg.get_item_def(name).is_some() {
        return;
    }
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
            ..Default::default()
        }),
        ..Default::default()
    });
}

fn push_recipe_if_missing(reg: &mut EngineRegistries, output: &str, grid: &[&[&str]]) {
    let out_item = output.split_whitespace().next().unwrap_or(output);
    if reg.crafts.iter().any(|r| {
        r.output.split_whitespace().next().unwrap_or(&r.output) == out_item
    }) {
        return;
    }
    let recipe: Vec<Vec<String>> = grid
        .iter()
        .map(|row| row.iter().map(|s| (*s).to_string()).collect())
        .collect();
    reg.crafts.push(CraftRecipe {
        recipe_type: "normal".into(),
        output: output.into(),
        recipe,
        replacements: Vec::new(),
        cooktime: 0.0,
        burntime: 0.0,
    });
}

/// Register classic Overworld, Nether, and End blocks, ores, tools, armor, and crafting recipes
/// without overwriting existing Mineclonia Lua definitions.
pub fn register_classic_catalog(reg: &mut EngineRegistries) {
    // Classic Overworld core & ores (covers Copper + standard Mineclonia fallback nodes)
    ensure_block(
        reg,
        "mcl_core:stone",
        "Stone",
        "mcl_stone.png",
        0,
        0,
        &[("pickaxey", 1), ("material_stone", 1), ("stone", 1)],
        NodeDrop::Single("mcl_core:cobble".into()),
    );
    ensure_block(
        reg,
        "mcl_core:cobble",
        "Cobblestone",
        "mcl_cobble.png",
        0,
        0,
        &[("pickaxey", 1), ("material_stone", 1), ("stone", 1)],
        NodeDrop::Default,
    );
    ensure_block(
        reg,
        "mcl_core:bedrock",
        "Bedrock",
        "mcl_bedrock.png",
        0,
        0,
        &[("not_in_creative_inventory", 1)],
        NodeDrop::Empty,
    );
    ensure_block(
        reg,
        "mcl_core:obsidian",
        "Obsidian",
        "mcl_obsidian.png",
        0,
        0,
        &[("pickaxey", 4), ("material_stone", 1)],
        NodeDrop::Default,
    );
    ensure_block(
        reg,
        "mcl_copper:stone_with_copper",
        "Copper Ore",
        "mcl_copper_ore.png",
        0,
        0,
        &[("pickaxey", 2), ("material_stone", 1)],
        NodeDrop::Single("mcl_copper:copper_ingot".into()),
    );
    ensure_block(
        reg,
        "mcl_core:stone_with_coal",
        "Coal Ore",
        "mcl_ore_coal.png",
        0,
        0,
        &[("pickaxey", 1), ("material_stone", 1)],
        NodeDrop::Single("mcl_core:coal_lump".into()),
    );
    ensure_block(
        reg,
        "mcl_core:stone_with_iron",
        "Iron Ore",
        "mcl_ore_iron.png",
        0,
        0,
        &[("pickaxey", 2), ("material_stone", 1)],
        NodeDrop::Single("mcl_core:iron_ingot".into()),
    );
    ensure_block(
        reg,
        "mcl_core:stone_with_gold",
        "Gold Ore",
        "mcl_ore_gold.png",
        0,
        0,
        &[("pickaxey", 3), ("material_stone", 1)],
        NodeDrop::Single("mcl_core:gold_ingot".into()),
    );
    ensure_block(
        reg,
        "mcl_core:stone_with_redstone",
        "Redstone Ore",
        "mcl_ore_redstone.png",
        0,
        0,
        &[("pickaxey", 3), ("material_stone", 1)],
        NodeDrop::Single("mcl_core:redstone".into()),
    );
    ensure_block(
        reg,
        "mcl_core:stone_with_lapis",
        "Lapis Lazuli Ore",
        "mcl_ore_lapis.png",
        0,
        0,
        &[("pickaxey", 2), ("material_stone", 1)],
        NodeDrop::Single("mcl_core:lapis".into()),
    );
    ensure_block(
        reg,
        "mcl_core:stone_with_diamond",
        "Diamond Ore",
        "mcl_ore_diamond.png",
        0,
        0,
        &[("pickaxey", 3), ("material_stone", 1)],
        NodeDrop::Single("mcl_core:diamond".into()),
    );
    ensure_block(
        reg,
        "mcl_core:stone_with_emerald",
        "Emerald Ore",
        "mcl_ore_emerald.png",
        0,
        0,
        &[("pickaxey", 3), ("material_stone", 1)],
        NodeDrop::Single("mcl_core:emerald".into()),
    );

    // Classic Nether blocks & ores
    ensure_block(
        reg,
        "mcl_nether:netherrack",
        "Netherrack",
        "mcl_netherrack.png",
        0,
        0,
        &[("pickaxey", 1), ("material_stone", 1)],
        NodeDrop::Default,
    );
    ensure_block(
        reg,
        "mcl_nether:soul_sand",
        "Soul Sand",
        "mcl_soul_sand.png",
        0,
        0,
        &[("shovely", 1), ("handy", 1)],
        NodeDrop::Default,
    );
    ensure_block(
        reg,
        "mcl_nether:glowstone",
        "Glowstone",
        "mcl_glowstone.png",
        15,
        0,
        &[("pickaxey", 1), ("handy", 1)],
        NodeDrop::Default,
    );
    ensure_block(
        reg,
        "mcl_nether:nether_brick",
        "Nether Bricks",
        "mcl_nether_brick.png",
        0,
        0,
        &[("pickaxey", 1), ("material_stone", 1)],
        NodeDrop::Default,
    );
    ensure_block(
        reg,
        "mcl_nether:magma",
        "Magma Block",
        "mcl_magma.png",
        3,
        1,
        &[("pickaxey", 1), ("material_stone", 1)],
        NodeDrop::Default,
    );
    ensure_block(
        reg,
        "mcl_nether:quartz_ore",
        "Nether Quartz Ore",
        "mcl_quartz_ore.png",
        0,
        0,
        &[("pickaxey", 2), ("material_stone", 1)],
        NodeDrop::Single("mcl_nether:quartz".into()),
    );
    ensure_block(
        reg,
        "mcl_nether:ancient_debris",
        "Ancient Debris",
        "mcl_ancient_debris.png",
        0,
        0,
        &[("pickaxey", 4), ("material_stone", 1)],
        NodeDrop::Single("mcl_nether:netherite_scrap".into()),
    );

    // Classic End blocks & portals
    ensure_block(
        reg,
        "mcl_end:end_stone",
        "End Stone",
        "cubex_end_stone.png",
        0,
        0,
        &[("pickaxey", 1), ("material_stone", 1)],
        NodeDrop::Default,
    );
    ensure_block(
        reg,
        "mcl_end:chorus_plant",
        "Chorus Plant",
        "cubex_chorus_stem.png",
        0,
        0,
        &[("axey", 1), ("handy", 1)],
        NodeDrop::Default,
    );
    ensure_block(
        reg,
        "mcl_end:chorus_flower",
        "Chorus Flower",
        "cubex_chorus_flower.png",
        5,
        0,
        &[("handy", 1), ("dig_immediate", 2)],
        NodeDrop::Default,
    );
    ensure_block(
        reg,
        "mcl_portals:portal_end_frame",
        "End Portal Frame",
        "cubex_end_portal_frame.png",
        2,
        0,
        &[("pickaxey", 3), ("material_stone", 1)],
        NodeDrop::Default,
    );
    ensure_block(
        reg,
        "cubex:dragon_egg",
        "Dragon Egg",
        "cubex_dragon_egg.png",
        8,
        0,
        &[("handy", 1), ("pickaxey", 1)],
        NodeDrop::Default,
    );
    ensure_portal_node(
        reg,
        "cubex:end_portal",
        "End Portal",
        "cubex_end_portal.png",
        14,
        "end_portal",
    );
    ensure_portal_node(
        reg,
        "cubex:end_exit_portal",
        "End Exit Portal",
        "cubex_end_exit_portal.png",
        15,
        "end_exit_portal",
    );

    // Classic aliases for cross-mod compatibility
    reg.register_alias("cubex:end_stone", "mcl_end:end_stone");
    reg.register_alias("cubex:chorus_stem", "mcl_end:chorus_plant");
    reg.register_alias("cubex:chorus_flower", "mcl_end:chorus_flower");
    reg.register_alias("cubex:end_portal_frame", "mcl_portals:portal_end_frame");

    // Classic craft items, ingots, pearls & armor
    ensure_craft_item(reg, "mcl_core:stick", "Stick", "mcl_stick.png", &[("stick", 1)]);
    ensure_craft_item(reg, "mcl_core:coal_lump", "Coal", "mcl_coal_lump.png", &[("coal", 1)]);
    ensure_craft_item(reg, "mcl_copper:copper_ingot", "Copper Ingot", "cubex_copper_ingot.png", &[("ingot", 1)]);
    ensure_craft_item(reg, "mcl_core:iron_ingot", "Iron Ingot", "mcl_iron_ingot.png", &[("ingot", 1)]);
    ensure_craft_item(reg, "mcl_core:gold_ingot", "Gold Ingot", "mcl_gold_ingot.png", &[("ingot", 1)]);
    ensure_craft_item(reg, "mcl_core:redstone", "Redstone Dust", "mcl_redstone_item.png", &[("redstone", 1)]);
    ensure_craft_item(reg, "mcl_core:lapis", "Lapis Lazuli", "mcl_lapis_item.png", &[("gem", 1)]);
    ensure_craft_item(reg, "mcl_core:diamond", "Diamond", "mcl_diamond_item.png", &[("gem", 1)]);
    ensure_craft_item(reg, "mcl_core:emerald", "Emerald", "mcl_emerald_item.png", &[("gem", 1)]);
    ensure_craft_item(reg, "mcl_nether:quartz", "Nether Quartz", "mcl_nether_quartz_item.png", &[("gem", 1)]);
    ensure_craft_item(reg, "mcl_nether:netherite_scrap", "Netherite Scrap", "mcl_netherite_scrap.png", &[("scrap", 1)]);
    ensure_craft_item(reg, "mcl_nether:netherite_ingot", "Netherite Ingot", "mcl_netherite_ingot.png", &[("ingot", 1)]);
    ensure_craft_item(reg, "mcl_mobitems:blaze_rod", "Blaze Rod", "mcl_blaze_rod.png", &[("mob_drop", 1)]);
    ensure_craft_item(reg, "mcl_mobitems:blaze_powder", "Blaze Powder", "mcl_blaze_powder.png", &[("mob_drop", 1)]);
    ensure_craft_item(reg, "mcl_throwing:ender_pearl", "Ender Pearl", "cubex_ender_pearl.png", &[("ender", 1)]);
    ensure_craft_item(reg, "mcl_end:ender_eye", "Eye of Ender", "cubex_eye_of_ender.png", &[("portal_key", 1)]);
    ensure_craft_item(reg, "mcl_fire:flint_and_steel", "Flint and Steel", "mcl_flint_and_steel.png", &[("tool", 1)]);
    ensure_craft_item(reg, "mcl_armor:chestplate_iron", "Iron Chestplate", "mcl_armor_iron.png", &[("armor", 6)]);
    ensure_craft_item(reg, "mcl_armor:chestplate_gold", "Golden Chestplate", "mcl_armor_gold.png", &[("armor", 5)]);
    ensure_craft_item(reg, "mcl_armor:chestplate_diamond", "Diamond Chestplate", "mcl_armor_diamond.png", &[("armor", 8)]);
    ensure_craft_item(reg, "mcl_armor:chestplate_netherite", "Netherite Chestplate", "mcl_armor_netherite.png", &[("armor", 10), ("armor_fire", 1)]);

    reg.register_alias("cubex:ender_pearl", "mcl_throwing:ender_pearl");
    reg.register_alias("cubex:eye_of_ender", "mcl_end:ender_eye");

    // Standard tool tiers
    ensure_tool(reg, "mcl_tools:pick_gold", "Golden Pickaxe", "mcl_pick_gold.png", false, 2, 4.5, 32, 3);
    ensure_tool(reg, "mcl_tools:sword_gold", "Golden Sword", "mcl_sword_gold.png", true, 2, 2.0, 32, 5);
    ensure_tool(reg, "mcl_tools:pick_diamond", "Diamond Pickaxe", "mcl_pick_diamond.png", false, 4, 4.2, 1562, 5);
    ensure_tool(reg, "mcl_tools:sword_diamond", "Diamond Sword", "mcl_sword_diamond.png", true, 4, 3.0, 1562, 7);
    ensure_tool(reg, "mcl_tools:pick_netherite", "Netherite Pickaxe", "mcl_pick_netherite.png", false, 5, 5.2, 2031, 6);
    ensure_tool(reg, "mcl_tools:sword_netherite", "Netherite Sword", "mcl_sword_netherite.png", true, 5, 3.4, 2031, 9);

    // Classic Progression Crafting Recipes
    push_recipe_if_missing(
        reg,
        "mcl_mobitems:blaze_powder 2",
        &[&["mcl_mobitems:blaze_rod"]],
    );
    push_recipe_if_missing(
        reg,
        "mcl_end:ender_eye",
        &[&["mcl_throwing:ender_pearl"], &["mcl_mobitems:blaze_powder"]],
    );
    push_recipe_if_missing(
        reg,
        "mcl_nether:netherite_ingot",
        &[
            &["mcl_nether:netherite_scrap", "mcl_nether:netherite_scrap", "mcl_core:gold_ingot"],
            &["mcl_nether:netherite_scrap", "mcl_nether:netherite_scrap", "mcl_core:gold_ingot"],
            &["mcl_core:gold_ingot", "mcl_core:gold_ingot", ""],
        ],
    );
    push_recipe_if_missing(
        reg,
        "mcl_tools:pick_netherite",
        &[
            &["mcl_nether:netherite_ingot", "mcl_nether:netherite_ingot", "mcl_nether:netherite_ingot"],
            &["", "mcl_core:stick", ""],
            &["", "mcl_core:stick", ""],
        ],
    );
    push_recipe_if_missing(
        reg,
        "mcl_tools:sword_netherite",
        &[&["mcl_nether:netherite_ingot"], &["mcl_nether:netherite_ingot"], &["mcl_core:stick"]],
    );
    push_recipe_if_missing(
        reg,
        "mcl_armor:chestplate_iron",
        &[
            &["mcl_core:iron_ingot", "", "mcl_core:iron_ingot"],
            &["mcl_core:iron_ingot", "mcl_core:iron_ingot", "mcl_core:iron_ingot"],
            &["mcl_core:iron_ingot", "mcl_core:iron_ingot", "mcl_core:iron_ingot"],
        ],
    );
    push_recipe_if_missing(
        reg,
        "mcl_armor:chestplate_diamond",
        &[
            &["mcl_core:diamond", "", "mcl_core:diamond"],
            &["mcl_core:diamond", "mcl_core:diamond", "mcl_core:diamond"],
            &["mcl_core:diamond", "mcl_core:diamond", "mcl_core:diamond"],
        ],
    );
    push_recipe_if_missing(
        reg,
        "mcl_armor:chestplate_netherite",
        &[&["mcl_armor:chestplate_diamond"], &["mcl_nether:netherite_ingot"]],
    );
}

/// Synthesize crisp 32x32 procedural pixel-art fallback textures for classic Overworld/Nether/End nodes & items.
pub fn build_classic_textures() -> HashMap<String, RgbaImage> {
    let mut t = HashMap::new();
    t.insert("mcl_copper_ore.png".into(), tex_ore([125, 125, 128], [198, 114, 62], [116, 198, 158], 601));
    t.insert("cubex_copper_ingot.png".into(), tex_ingot([216, 124, 68], [148, 76, 34]));
    t.insert("mcl_nether_brick.png".into(), tex_bricks([68, 32, 36], [38, 18, 22], 602));
    t.insert("mcl_nether_quartz_item.png".into(), tex_orb([242, 238, 232], [198, 188, 178]));
    t.insert("mcl_netherite_scrap.png".into(), tex_ingot([104, 72, 62], [62, 42, 36]));
    t.insert("mcl_netherite_ingot.png".into(), tex_ingot([68, 62, 66], [40, 36, 42]));
    t.insert("mcl_blaze_rod.png".into(), tex_tool([252, 192, 46], [232, 120, 22], true));
    t.insert("mcl_blaze_powder.png".into(), tex_orb([252, 168, 38], [218, 86, 18]));
    t.insert("mcl_flint_and_steel.png".into(), tex_orb([188, 192, 200], [64, 66, 74]));
    t.insert("mcl_pick_gold.png".into(), tex_tool([246, 208, 54], [108, 72, 38], false));
    t.insert("mcl_sword_gold.png".into(), tex_tool([246, 208, 54], [108, 72, 38], true));
    t.insert("mcl_pick_netherite.png".into(), tex_tool([78, 70, 76], [108, 72, 38], false));
    t.insert("mcl_sword_netherite.png".into(), tex_tool([78, 70, 76], [108, 72, 38], true));
    t.insert("mcl_armor_iron.png".into(), tex_armor([212, 214, 220], [150, 152, 160]));
    t.insert("mcl_armor_gold.png".into(), tex_armor([246, 206, 54], [192, 148, 24]));
    t.insert("mcl_armor_diamond.png".into(), tex_armor([84, 230, 240], [38, 176, 190]));
    t.insert("mcl_armor_netherite.png".into(), tex_armor([76, 68, 74], [142, 92, 42]));

    // Classic End dimension textures
    t.insert("cubex_end_stone.png".into(), tex_noise([218, 214, 158], 14, 520));
    t.insert("cubex_chorus_stem.png".into(), tex_noise([118, 82, 124], 14, 521));
    t.insert("cubex_chorus_flower.png".into(), tex_frame([164, 118, 186], [238, 222, 250], 522));
    t.insert("cubex_end_portal_frame.png".into(), tex_frame([58, 112, 108], [32, 68, 66], 515));
    t.insert("cubex_end_portal.png".into(), tex_portal([22, 18, 42], [116, 48, 196], 210, 516));
    t.insert("cubex_dragon_egg.png".into(), tex_frame([24, 18, 32], [186, 56, 218], 525));
    t.insert("cubex_end_exit_portal.png".into(), tex_portal([14, 10, 28], [82, 204, 236], 220, 526));
    t.insert("cubex_ender_pearl.png".into(), tex_orb([36, 168, 148], [14, 76, 68]));
    t.insert("cubex_eye_of_ender.png".into(), tex_orb([124, 236, 176], [74, 34, 132]));
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_catalog_registers_overworld_nether_end_ores_and_32x32_textures() {
        let mut reg = EngineRegistries::new();
        register_classic_catalog(&mut reg);

        for name in [
            "mcl_copper:stone_with_copper",
            "mcl_core:stone_with_coal",
            "mcl_core:stone_with_iron",
            "mcl_core:stone_with_gold",
            "mcl_core:stone_with_redstone",
            "mcl_core:stone_with_lapis",
            "mcl_core:stone_with_diamond",
            "mcl_core:stone_with_emerald",
            "mcl_nether:netherrack",
            "mcl_nether:soul_sand",
            "mcl_nether:glowstone",
            "mcl_nether:nether_brick",
            "mcl_nether:magma",
            "mcl_nether:quartz_ore",
            "mcl_nether:ancient_debris",
            "mcl_end:end_stone",
            "mcl_end:chorus_plant",
            "mcl_end:chorus_flower",
            "mcl_portals:portal_end_frame",
            "cubex:dragon_egg",
            "cubex:end_portal",
            "cubex:end_exit_portal",
        ] {
            assert_ne!(
                reg.get_content_id(name),
                CONTENT_UNKNOWN,
                "Expected registered classic node {name}"
            );
        }

        for item in [
            "mcl_copper:copper_ingot",
            "mcl_nether:netherite_ingot",
            "mcl_throwing:ender_pearl",
            "mcl_end:ender_eye",
            "mcl_tools:pick_netherite",
            "mcl_tools:sword_netherite",
            "mcl_armor:chestplate_diamond",
            "mcl_armor:chestplate_netherite",
        ] {
            assert!(
                reg.get_item_def(item).is_some(),
                "Expected registered classic item {item}"
            );
        }

        let textures = build_classic_textures();
        assert!(textures.len() >= 25);
        for (fname, img) in &textures {
            assert_eq!(img.width(), 32, "Expected 32px width for {fname}");
            assert_eq!(img.height(), 32, "Expected 32px height for {fname}");
        }
    }
}
