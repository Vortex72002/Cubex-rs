use crate::registry::{
    CraftRecipe, DrawType, EngineRegistries, ItemDef, NodeDef, NodeDrop, TileSpec,
    ToolCapabilities, ToolGroupCap,
};
use crate::textures::{PreloadedTextures, TextureAtlas, TILE_SIZE};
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
            // 16x16 logical pixel grid scaled cleanly to 32x32 so pixels look crisp
            let gx = x / 2;
            let gy = y / 2;
            let d = (hash2(gx, gy, seed) % span) as i32 - spread;
            img.put_pixel(x, y, shade(base, d));
        }
    }
    img
}

fn tex_top_cap(
    base: [u8; 3],
    cap: [u8; 3],
    depth_rows: u32,
    seed: u32,
) -> RgbaImage {
    let mut img = tex_noise(base, 14, seed);
    for y in 0..TILE_SIZE {
        let gy = y / 2;
        for x in 0..TILE_SIZE {
            let gx = x / 2;
            let overhang = depth_rows + (hash2(gx, 91, seed) % 2);
            if gy < overhang {
                let d = (hash2(gx, gy, seed ^ 0x9e37) % 19) as i32 - 9;
                img.put_pixel(x, y, shade(cap, d));
            }
        }
    }
    img
}

fn tex_ore(stone: [u8; 3], ore: [u8; 3], ore_hi: [u8; 3], seed: u32) -> RgbaImage {
    let mut img = tex_noise(stone, 12, seed);
    let specs: [(u32, u32); 7] = [
        (3, 3),
        (4, 3),
        (10, 4),
        (11, 5),
        (6, 9),
        (7, 10),
        (11, 12),
    ];
    for &(ox, oy) in &specs {
        let sx = (ox + (hash2(ox, oy, seed) % 2)) % 14 + 1;
        let sy = (oy + (hash2(oy, ox, seed ^ 55) % 2)) % 14 + 1;
        for dy in 0..2 {
            for dx in 0..2 {
                let c = if (dx + dy) == 0 { ore_hi } else { ore };
                let px = sx * 2 + dx;
                let py = sy * 2 + dy;
                if px < TILE_SIZE && py < TILE_SIZE {
                    img.put_pixel(px, py, Rgba([c[0], c[1], c[2], 255]));
                }
            }
        }
    }
    img
}

fn tex_planks(base: [u8; 3], seed: u32) -> RgbaImage {
    let mut img = RgbaImage::new(TILE_SIZE, TILE_SIZE);
    for y in 0..TILE_SIZE {
        let gy = y / 2;
        for x in 0..TILE_SIZE {
            let gx = x / 2;
            let plank_seam = gy % 4 == 0;
            let vert_seam = (gy / 4 % 2 == 0 && gx == 8) || (gy / 4 % 2 == 1 && gx == 2);
            let d = if plank_seam || vert_seam {
                -28
            } else {
                (hash2(gx / 2, gy, seed) % 15) as i32 - 7
            };
            img.put_pixel(x, y, shade(base, d));
        }
    }
    img
}

fn tex_log_side(bark: [u8; 3], streak: [u8; 3], seed: u32) -> RgbaImage {
    let mut img = RgbaImage::new(TILE_SIZE, TILE_SIZE);
    for y in 0..TILE_SIZE {
        let gy = y / 2;
        for x in 0..TILE_SIZE {
            let gx = x / 2;
            let use_streak = gx % 3 == 0 && hash2(gx, gy, seed) % 3 != 0;
            let base = if use_streak { streak } else { bark };
            let d = (hash2(gx, gy, seed ^ 17) % 13) as i32 - 6;
            img.put_pixel(x, y, shade(base, d));
        }
    }
    img
}

fn tex_log_top(bark: [u8; 3], ring: [u8; 3], _seed: u32) -> RgbaImage {
    let mut img = RgbaImage::new(TILE_SIZE, TILE_SIZE);
    for y in 0..TILE_SIZE {
        let gy = y as i32 / 2;
        for x in 0..TILE_SIZE {
            let gx = x as i32 / 2;
            let edge = gx <= 1 || gx >= 14 || gy <= 1 || gy >= 14;
            let inner = ((gx - 7).abs().max((gy - 7).abs())) % 2 == 1;
            let col = if edge {
                shade(bark, -8)
            } else if inner {
                shade(ring, -10)
            } else {
                shade(ring, 8)
            };
            img.put_pixel(x, y, col);
        }
    }
    img
}

fn tex_leaves(foliage: [u8; 3], seed: u32) -> RgbaImage {
    let mut img = RgbaImage::new(TILE_SIZE, TILE_SIZE);
    for y in 0..TILE_SIZE {
        let gy = y / 2;
        for x in 0..TILE_SIZE {
            let gx = x / 2;
            let h = hash2(gx, gy, seed);
            if h % 4 == 0 {
                img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
            } else {
                let d = (h % 29) as i32 - 14;
                img.put_pixel(x, y, shade(foliage, d));
            }
        }
    }
    img
}

fn tex_bordered(fill: [u8; 3], rim: [u8; 3], seed: u32) -> RgbaImage {
    let mut img = tex_noise(fill, 8, seed);
    for y in 0..TILE_SIZE {
        let gy = y / 2;
        for x in 0..TILE_SIZE {
            let gx = x / 2;
            if gx == 0 || gx == 15 || gy == 0 || gy == 15 {
                img.put_pixel(x, y, shade(rim, 0));
            }
        }
    }
    img
}

fn tex_alpha(base: [u8; 3], alpha: u8, spread: i32, seed: u32) -> RgbaImage {
    let mut img = tex_noise(base, spread, seed);
    for p in img.pixels_mut() {
        p.0[3] = alpha;
    }
    img
}

fn tex_torch() -> RgbaImage {
    let mut img = RgbaImage::from_pixel(TILE_SIZE, TILE_SIZE, Rgba([0, 0, 0, 0]));
    for y in 12..32 {
        for x in 13..19 {
            img.put_pixel(x, y, Rgba([130, 88, 44, 255]));
        }
    }
    for y in 5..12 {
        for x in 12..20 {
            let c = if y < 8 { [255, 240, 120, 255] } else { [255, 145, 25, 255] };
            img.put_pixel(x, y, Rgba(c));
        }
    }
    img
}

fn tex_plant(stem: [u8; 3], top: [u8; 3], seed: u32) -> RgbaImage {
    let mut img = RgbaImage::from_pixel(TILE_SIZE, TILE_SIZE, Rgba([0, 0, 0, 0]));
    for y in 14..32 {
        for x in 14..18 {
            img.put_pixel(x, y, shade(stem, ((x + y) % 5) as i32));
        }
    }
    for y in 6..16 {
        for x in 10..22 {
            let dx = x as i32 - 16;
            let dy = y as i32 - 11;
            if dx * dx + dy * dy <= 28 {
                let d = (hash2(x / 2, y / 2, seed) % 13) as i32 - 6;
                img.put_pixel(x, y, shade(top, d));
            }
        }
    }
    img
}

fn tex_tallgrass() -> RgbaImage {
    let mut img = RgbaImage::from_pixel(TILE_SIZE, TILE_SIZE, Rgba([0, 0, 0, 0]));
    let blades = [6u32, 11, 15, 20, 25];
    for (i, &bx) in blades.iter().enumerate() {
        let top = 6 + ((i as u32 * 5) % 8);
        for y in top..32 {
            let lean = if y < 14 { (i as i32 % 3) - 1 } else { 0 };
            let px = (bx as i32 + lean).clamp(0, 30) as u32;
            img.put_pixel(px, y, Rgba([72, 152, 48, 255]));
            img.put_pixel(px + 1, y, Rgba([58, 128, 38, 255]));
        }
    }
    img
}

fn tex_tool(head: [u8; 3], hilt: [u8; 3], kind: &str) -> RgbaImage {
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
    match kind {
        "pick" => {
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
        "axe" => {
            for i in 2..13 {
                put(i, 15 - i, hilt);
            }
            for y in 2..7 {
                for x in 8..13 {
                    put(x, y, head);
                }
            }
        }
        "shovel" => {
            for i in 2..11 {
                put(i, 15 - i, hilt);
            }
            for y in 2..6 {
                for x in 10..14 {
                    put(x, y, head);
                }
            }
        }
        "sword" => {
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
        }
        _ => {
            for i in 2..14 {
                put(i, 15 - i, hilt);
            }
        }
    }
    img
}

fn tex_item_orb(col: [u8; 3], rim: [u8; 3]) -> RgbaImage {
    let mut img = RgbaImage::from_pixel(TILE_SIZE, TILE_SIZE, Rgba([0, 0, 0, 0]));
    for y in 6..26 {
        for x in 6..26 {
            let dx = x as i32 - 16;
            let dy = y as i32 - 16;
            let r2 = dx * dx + dy * dy;
            if r2 <= 82 {
                let c = if r2 > 54 { rim } else { col };
                img.put_pixel(x, y, Rgba([c[0], c[1], c[2], 255]));
            }
        }
    }
    img
}

fn default_character_skin() -> RgbaImage {
    let mut img = RgbaImage::from_pixel(64, 64, Rgba([0, 0, 0, 0]));
    // Classic clean voxel explorer skin (64x64 layout)
    let fill = |im: &mut RgbaImage, rx: u32, ry: u32, rw: u32, rh: u32, c: [u8; 3]| {
        for y in ry..(ry + rh).min(64) {
            for x in rx..(rx + rw).min(64) {
                im.put_pixel(x, y, Rgba([c[0], c[1], c[2], 255]));
            }
        }
    };
    fill(&mut img, 0, 0, 32, 16, [215, 168, 130]); // head skin
    fill(&mut img, 0, 0, 32, 10, [68, 44, 28]); // hair cap
    fill(&mut img, 8, 8, 8, 8, [220, 174, 136]); // face
    // eyes
    fill(&mut img, 9, 11, 1, 1, [255, 255, 255]);
    fill(&mut img, 10, 11, 1, 1, [45, 110, 175]);
    fill(&mut img, 13, 11, 1, 1, [45, 110, 175]);
    fill(&mut img, 14, 11, 1, 1, [255, 255, 255]);
    // torso & limbs
    fill(&mut img, 16, 16, 24, 16, [44, 148, 166]); // shirt
    fill(&mut img, 40, 16, 16, 16, [44, 148, 166]); // sleeve
    fill(&mut img, 40, 24, 16, 8, [215, 168, 130]); // forearm
    fill(&mut img, 0, 16, 16, 16, [52, 68, 138]); // pants
    fill(&mut img, 32, 48, 16, 16, [44, 148, 166]); // left arm
    fill(&mut img, 16, 48, 16, 16, [52, 68, 138]); // left leg
    img
}

fn groups_map(pairs: &[(&str, i32)]) -> HashMap<String, i32> {
    pairs.iter().map(|&(k, v)| (k.to_string(), v)).collect()
}

fn reg_solid_node(
    reg: &mut EngineRegistries,
    name: &str,
    desc: &str,
    tiles: &[&str],
    groups: &[(&str, i32)],
    drop: NodeDrop,
) {
    let tile_specs: Vec<TileSpec> = tiles
        .iter()
        .map(|&t| TileSpec {
            name: t.to_string(),
            color: None,
        })
        .collect();
    let inv_tex = tiles.first().copied().unwrap_or("unknown_node.png").to_string();
    let grp = groups_map(groups);
    reg.register_node(NodeDef {
        name: name.into(),
        description: desc.into(),
        drawtype: DrawType::Normal,
        walkable: true,
        pointable: true,
        diggable: true,
        tiles: tile_specs,
        groups: grp.clone(),
        drop,
        inventory_image: inv_tex.clone(),
        wield_image: inv_tex.clone(),
        stack_max: 64,
        ..Default::default()
    });
    reg.register_item(ItemDef {
        name: name.into(),
        item_type: "node".into(),
        description: desc.into(),
        inventory_image: inv_tex.clone(),
        wield_image: inv_tex,
        stack_max: 64,
        groups: grp,
        is_node: true,
        ..Default::default()
    });
}

fn reg_tool(
    reg: &mut EngineRegistries,
    name: &str,
    desc: &str,
    tex: &str,
    kind: &str,
    level: i32,
    speed: f32,
    uses: i32,
    damage: i32,
) {
    let mut groupcaps = HashMap::new();
    let cap_group = match kind {
        "pick" => "pickaxey",
        "axe" => "axey",
        "shovel" => "shovely",
        _ => "swordy",
    };
    let mut times = HashMap::new();
    times.insert(1, (2.2 / speed).max(0.12));
    times.insert(2, (1.4 / speed).max(0.10));
    times.insert(3, (0.9 / speed).max(0.08));
    times.insert(4, (0.65 / speed).max(0.07));
    times.insert(5, (0.5 / speed).max(0.06));
    groupcaps.insert(
        cap_group.to_string(),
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
        groups: groups_map(&[(cap_group, level), ("tool", 1)]),
        is_node: false,
        tool_capabilities: Some(ToolCapabilities {
            full_punch_interval: 0.45,
            max_drop_level: level,
            groupcaps,
            damage_groups,
            punch_attack_uses: uses,
        }),
        range: Some(4.5),
        liquids_pointable: false,
    });
}

fn add_craft(reg: &mut EngineRegistries, output: &str, rows: &[&[&str]]) {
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

pub fn build_web_registries_and_atlas() -> (EngineRegistries, TextureAtlas) {
    let mut reg = EngineRegistries::new();
    reg.register_cubex_builtin_items();

    // Core Overworld blocks
    reg_solid_node(
        &mut reg,
        "mcl_core:stone",
        "Stone",
        &["mcl_stone.png"],
        &[("pickaxey", 1), ("material_stone", 1), ("stone", 1)],
        NodeDrop::Single("mcl_core:cobble".into()),
    );
    reg_solid_node(
        &mut reg,
        "mcl_core:cobble",
        "Cobblestone",
        &["mcl_cobble.png"],
        &[("pickaxey", 1), ("material_stone", 1), ("stone", 1)],
        NodeDrop::Default,
    );
    reg_solid_node(
        &mut reg,
        "mcl_core:dirt",
        "Dirt",
        &["mcl_dirt.png"],
        &[("shovely", 1), ("handy", 1), ("dirt", 1)],
        NodeDrop::Default,
    );
    reg_solid_node(
        &mut reg,
        "mcl_core:dirt_with_grass",
        "Grass Block",
        &[
            "mcl_grass_top.png",
            "mcl_dirt.png",
            "mcl_grass_side.png",
            "mcl_grass_side.png",
            "mcl_grass_side.png",
            "mcl_grass_side.png",
        ],
        &[("shovely", 1), ("handy", 1), ("dirt", 1)],
        NodeDrop::Single("mcl_core:dirt".into()),
    );
    reg_solid_node(
        &mut reg,
        "mcl_core:dirt_with_grass_snow",
        "Snowy Grass Block",
        &[
            "mcl_snow.png",
            "mcl_dirt.png",
            "mcl_snow_side.png",
            "mcl_snow_side.png",
            "mcl_snow_side.png",
            "mcl_snow_side.png",
        ],
        &[("shovely", 1), ("handy", 1), ("dirt", 1)],
        NodeDrop::Single("mcl_core:dirt".into()),
    );
    reg_solid_node(
        &mut reg,
        "mcl_core:podzol",
        "Podzol",
        &[
            "mcl_podzol_top.png",
            "mcl_dirt.png",
            "mcl_podzol_side.png",
            "mcl_podzol_side.png",
            "mcl_podzol_side.png",
            "mcl_podzol_side.png",
        ],
        &[("shovely", 1), ("handy", 1), ("dirt", 1)],
        NodeDrop::Single("mcl_core:dirt".into()),
    );
    reg_solid_node(
        &mut reg,
        "mcl_core:sand",
        "Sand",
        &["mcl_sand.png"],
        &[("shovely", 1), ("handy", 1), ("sand", 1)],
        NodeDrop::Default,
    );
    reg_solid_node(
        &mut reg,
        "mcl_core:sandstone",
        "Sandstone",
        &["mcl_sandstone.png"],
        &[("pickaxey", 1), ("material_stone", 1)],
        NodeDrop::Default,
    );
    reg_solid_node(
        &mut reg,
        "mcl_core:gravel",
        "Gravel",
        &["mcl_gravel.png"],
        &[("shovely", 1), ("handy", 1)],
        NodeDrop::Default,
    );
    reg_solid_node(
        &mut reg,
        "mcl_core:clay",
        "Clay",
        &["mcl_clay.png"],
        &[("shovely", 1), ("handy", 1)],
        NodeDrop::Default,
    );
    reg_solid_node(
        &mut reg,
        "mcl_core:bedrock",
        "Bedrock",
        &["mcl_bedrock.png"],
        &[("unbreakable", 1)],
        NodeDrop::Empty,
    );
    reg_solid_node(
        &mut reg,
        "mcl_deepslate:deepslate",
        "Deepslate",
        &["mcl_deepslate.png"],
        &[("pickaxey", 1), ("material_stone", 1)],
        NodeDrop::Default,
    );
    reg_solid_node(
        &mut reg,
        "mcl_core:snowblock",
        "Snow Block",
        &["mcl_snow.png"],
        &[("shovely", 1), ("handy", 1)],
        NodeDrop::Default,
    );
    reg_solid_node(
        &mut reg,
        "mcl_core:snow",
        "Snow",
        &["mcl_snow.png"],
        &[("shovely", 1), ("handy", 1)],
        NodeDrop::Default,
    );
    reg_solid_node(
        &mut reg,
        "mcl_core:obsidian",
        "Obsidian",
        &["mcl_obsidian.png"],
        &[("pickaxey", 4), ("material_stone", 1)],
        NodeDrop::Default,
    );
    reg_solid_node(
        &mut reg,
        "mcl_core:brick_block",
        "Bricks",
        &["mcl_brick.png"],
        &[("pickaxey", 1), ("material_stone", 1)],
        NodeDrop::Default,
    );
    reg_solid_node(
        &mut reg,
        "mcl_core:bookshelf",
        "Bookshelf",
        &[
            "mcl_oak_planks.png",
            "mcl_oak_planks.png",
            "mcl_bookshelf.png",
            "mcl_bookshelf.png",
            "mcl_bookshelf.png",
            "mcl_bookshelf.png",
        ],
        &[("axey", 1), ("handy", 1), ("wood", 1)],
        NodeDrop::Default,
    );
    reg_solid_node(
        &mut reg,
        "mcl_core:cactus",
        "Cactus",
        &["mcl_cactus_top.png", "mcl_cactus_top.png", "mcl_cactus_side.png"],
        &[("handy", 1)],
        NodeDrop::Default,
    );

    // Transparent / liquids
    reg.register_node(NodeDef {
        name: "mcl_core:ice".into(),
        description: "Ice".into(),
        drawtype: DrawType::Glasslike,
        sunlight_propagates: true,
        use_texture_alpha: "blend".into(),
        tiles: vec![TileSpec { name: "mcl_ice.png".into(), color: None }],
        groups: groups_map(&[("pickaxey", 1), ("handy", 1)]),
        inventory_image: "mcl_ice.png".into(),
        wield_image: "mcl_ice.png".into(),
        ..Default::default()
    });
    reg.register_item(ItemDef {
        name: "mcl_core:ice".into(),
        item_type: "node".into(),
        description: "Ice".into(),
        inventory_image: "mcl_ice.png".into(),
        wield_image: "mcl_ice.png".into(),
        is_node: true,
        ..Default::default()
    });
    reg.register_node(NodeDef {
        name: "mcl_core:glass".into(),
        description: "Glass".into(),
        drawtype: DrawType::Glasslike,
        sunlight_propagates: true,
        use_texture_alpha: "clip".into(),
        tiles: vec![TileSpec { name: "mcl_glass.png".into(), color: None }],
        groups: groups_map(&[("handy", 1), ("pickaxey", 1)]),
        inventory_image: "mcl_glass.png".into(),
        wield_image: "mcl_glass.png".into(),
        ..Default::default()
    });
    reg.register_item(ItemDef {
        name: "mcl_core:glass".into(),
        item_type: "node".into(),
        description: "Glass".into(),
        inventory_image: "mcl_glass.png".into(),
        wield_image: "mcl_glass.png".into(),
        is_node: true,
        ..Default::default()
    });

    reg.register_node(NodeDef {
        name: "mcl_core:water_source".into(),
        description: "Water Source".into(),
        drawtype: DrawType::Liquid,
        walkable: false,
        pointable: false,
        diggable: false,
        buildable_to: true,
        floodable: true,
        sunlight_propagates: true,
        use_texture_alpha: "blend".into(),
        liquidtype: "source".into(),
        liquid_viscosity: 1,
        liquid_alternative_source: "mcl_core:water_source".into(),
        liquid_alternative_flowing: "mcl_core:water_source".into(),
        tiles: vec![TileSpec { name: "mcl_water.png".into(), color: None }],
        groups: groups_map(&[("water", 1), ("liquid", 1)]),
        waving: 3,
        ..Default::default()
    });
    for &(nm, desc) in &[
        ("mcl_core:lava_source", "Lava Source"),
        ("mcl_nether:nether_lava_source", "Nether Lava Source"),
    ] {
        reg.register_node(NodeDef {
            name: nm.into(),
            description: desc.into(),
            drawtype: DrawType::Liquid,
            walkable: false,
            pointable: false,
            diggable: false,
            buildable_to: true,
            light_source: 15,
            damage_per_second: 4,
            liquidtype: "source".into(),
            liquid_viscosity: 7,
            liquid_alternative_source: nm.into(),
            liquid_alternative_flowing: nm.into(),
            tiles: vec![TileSpec { name: "mcl_lava.png".into(), color: None }],
            groups: groups_map(&[("lava", 1), ("liquid", 1)]),
            ..Default::default()
        });
    }

    // Ores & storage blocks
    let ores = [
        ("mcl_core:stone_with_coal", "Coal Ore", "mcl_ore_coal.png", "mcl_core:coal_lump", 1),
        ("mcl_core:stone_with_iron", "Iron Ore", "mcl_ore_iron.png", "mcl_core:iron_ingot", 2),
        ("mcl_core:stone_with_gold", "Gold Ore", "mcl_ore_gold.png", "mcl_core:gold_ingot", 3),
        ("mcl_core:stone_with_diamond", "Diamond Ore", "mcl_ore_diamond.png", "mcl_core:diamond", 3),
        ("mcl_core:stone_with_redstone", "Redstone Ore", "mcl_ore_redstone.png", "mcl_core:redstone", 3),
        ("mcl_core:stone_with_lapis", "Lapis Ore", "mcl_ore_lapis.png", "mcl_core:lapis", 2),
        ("mcl_core:stone_with_emerald", "Emerald Ore", "mcl_ore_emerald.png", "mcl_core:emerald", 3),
    ];
    for &(nm, desc, tex, drop_item, tier) in &ores {
        reg_solid_node(
            &mut reg,
            nm,
            desc,
            &[tex],
            &[("pickaxey", tier), ("material_stone", 1)],
            NodeDrop::Single(drop_item.into()),
        );
    }
    for &(nm, desc, tex) in &[
        ("mcl_core:coalblock", "Block of Coal", "mcl_block_coal.png"),
        ("mcl_core:ironblock", "Block of Iron", "mcl_block_iron.png"),
        ("mcl_core:goldblock", "Block of Gold", "mcl_block_gold.png"),
        ("mcl_core:diamondblock", "Block of Diamond", "mcl_block_diamond.png"),
    ] {
        reg_solid_node(
            &mut reg,
            nm,
            desc,
            &[tex],
            &[("pickaxey", 2), ("material_stone", 1)],
            NodeDrop::Default,
        );
    }

    // Trees & wood
    let trees = [
        ("mcl_trees:tree_oak", "Oak Log", "mcl_oak_log_top.png", "mcl_oak_log_side.png"),
        ("mcl_trees:tree_birch", "Birch Log", "mcl_birch_log_top.png", "mcl_birch_log_side.png"),
        ("mcl_trees:tree_spruce", "Spruce Log", "mcl_spruce_log_top.png", "mcl_spruce_log_side.png"),
        ("mcl_trees:tree_jungle", "Jungle Log", "mcl_oak_log_top.png", "mcl_jungle_log_side.png"),
        ("mcl_trees:tree_acacia", "Acacia Log", "mcl_acacia_log_top.png", "mcl_acacia_log_side.png"),
        ("mcl_trees:tree_dark_oak", "Dark Oak Log", "mcl_spruce_log_top.png", "mcl_spruce_log_side.png"),
    ];
    for &(nm, desc, top_t, side_t) in &trees {
        reg_solid_node(
            &mut reg,
            nm,
            desc,
            &[top_t, top_t, side_t, side_t, side_t, side_t],
            &[("tree", 1), ("wood", 1), ("axey", 1), ("handy", 1)],
            NodeDrop::Default,
        );
    }
    let leaves = [
        ("mcl_trees:leaves_oak", "Oak Leaves", "mcl_leaves_oak.png"),
        ("mcl_trees:leaves_birch", "Birch Leaves", "mcl_leaves_birch.png"),
        ("mcl_trees:leaves_spruce", "Spruce Leaves", "mcl_leaves_spruce.png"),
        ("mcl_trees:leaves_jungle", "Jungle Leaves", "mcl_leaves_oak.png"),
        ("mcl_trees:leaves_acacia", "Acacia Leaves", "mcl_leaves_birch.png"),
        ("mcl_trees:leaves_dark_oak", "Dark Oak Leaves", "mcl_leaves_spruce.png"),
    ];
    for &(nm, desc, tex) in &leaves {
        reg.register_node(NodeDef {
            name: nm.into(),
            description: desc.into(),
            drawtype: DrawType::AllfacesOptional,
            walkable: true,
            sunlight_propagates: true,
            use_texture_alpha: "clip".into(),
            tiles: vec![TileSpec { name: tex.into(), color: None }],
            groups: groups_map(&[("leaves", 1), ("handy", 1), ("shearsy", 1)]),
            waving: 1,
            inventory_image: tex.into(),
            wield_image: tex.into(),
            ..Default::default()
        });
        reg.register_item(ItemDef {
            name: nm.into(),
            item_type: "node".into(),
            description: desc.into(),
            inventory_image: tex.into(),
            wield_image: tex.into(),
            groups: groups_map(&[("leaves", 1)]),
            is_node: true,
            ..Default::default()
        });
    }
    for &(nm, desc, tex) in &[
        ("mcl_trees:wood_oak", "Oak Planks", "mcl_oak_planks.png"),
        ("mcl_trees:wood_birch", "Birch Planks", "mcl_birch_planks.png"),
        ("mcl_trees:wood_spruce", "Spruce Planks", "mcl_spruce_planks.png"),
    ] {
        reg_solid_node(
            &mut reg,
            nm,
            desc,
            &[tex],
            &[("wood", 1), ("axey", 1), ("handy", 1)],
            NodeDrop::Default,
        );
    }

    // Utility, lighting & plants
    reg.register_node(NodeDef {
        name: "mcl_torches:torch".into(),
        description: "Torch".into(),
        drawtype: DrawType::Torchlike,
        walkable: false,
        sunlight_propagates: true,
        light_source: 14,
        paramtype: "light".into(),
        paramtype2: "wallmounted".into(),
        use_texture_alpha: "clip".into(),
        tiles: vec![TileSpec { name: "mcl_torch.png".into(), color: None }],
        groups: groups_map(&[("dig_immediate", 3), ("torch", 1)]),
        inventory_image: "mcl_torch.png".into(),
        wield_image: "mcl_torch.png".into(),
        ..Default::default()
    });
    reg.register_item(ItemDef {
        name: "mcl_torches:torch".into(),
        item_type: "node".into(),
        description: "Torch".into(),
        inventory_image: "mcl_torch.png".into(),
        wield_image: "mcl_torch.png".into(),
        is_node: true,
        ..Default::default()
    });
    reg.register_node(NodeDef {
        name: "mcl_core:lantern".into(),
        description: "Lantern".into(),
        drawtype: DrawType::Normal,
        light_source: 15,
        tiles: vec![TileSpec { name: "mcl_lantern.png".into(), color: None }],
        groups: groups_map(&[("pickaxey", 1), ("handy", 1)]),
        inventory_image: "mcl_lantern.png".into(),
        wield_image: "mcl_lantern.png".into(),
        ..Default::default()
    });
    reg.register_item(ItemDef {
        name: "mcl_core:lantern".into(),
        item_type: "node".into(),
        description: "Lantern".into(),
        inventory_image: "mcl_lantern.png".into(),
        wield_image: "mcl_lantern.png".into(),
        is_node: true,
        ..Default::default()
    });
    reg_solid_node(
        &mut reg,
        "mcl_crafting_table:crafting_table",
        "Crafting Table",
        &[
            "mcl_craft_top.png",
            "mcl_oak_planks.png",
            "mcl_craft_side.png",
            "mcl_craft_side.png",
            "mcl_craft_side.png",
            "mcl_craft_side.png",
        ],
        &[("axey", 1), ("handy", 1), ("wood", 1)],
        NodeDrop::Default,
    );
    reg_solid_node(
        &mut reg,
        "mcl_chests:chest",
        "Chest",
        &[
            "mcl_chest_top.png",
            "mcl_chest_top.png",
            "mcl_chest_side.png",
            "mcl_chest_side.png",
            "mcl_chest_side.png",
            "mcl_chest_front.png",
        ],
        &[("axey", 1), ("handy", 1), ("chest", 1)],
        NodeDrop::Default,
    );
    reg_solid_node(
        &mut reg,
        "mcl_furnaces:furnace",
        "Furnace",
        &[
            "mcl_furnace_top.png",
            "mcl_furnace_top.png",
            "mcl_cobble.png",
            "mcl_cobble.png",
            "mcl_cobble.png",
            "mcl_furnace_front.png",
        ],
        &[("pickaxey", 1), ("material_stone", 1)],
        NodeDrop::Default,
    );
    for &(nm, desc, tex) in &[
        ("mcl_flowers:tallgrass", "Tall Grass", "mcl_tallgrass.png"),
        ("mcl_flowers:dandelion", "Dandelion", "mcl_dandelion.png"),
        ("mcl_flowers:poppy", "Poppy", "mcl_poppy.png"),
    ] {
        reg.register_node(NodeDef {
            name: nm.into(),
            description: desc.into(),
            drawtype: DrawType::Plantlike,
            walkable: false,
            buildable_to: true,
            sunlight_propagates: true,
            use_texture_alpha: "clip".into(),
            tiles: vec![TileSpec { name: tex.into(), color: None }],
            groups: groups_map(&[("dig_immediate", 3), ("flora", 1)]),
            waving: 1,
            inventory_image: tex.into(),
            wield_image: tex.into(),
            ..Default::default()
        });
        reg.register_item(ItemDef {
            name: nm.into(),
            item_type: "node".into(),
            description: desc.into(),
            inventory_image: tex.into(),
            wield_image: tex.into(),
            is_node: true,
            ..Default::default()
        });
    }

    // Nether blocks & portals
    let nether_solids: &[(&str, &str, &str, u8)] = &[
        ("mcl_nether:netherrack", "Netherrack", "mcl_netherrack.png", 0),
        ("mcl_nether:glowstone", "Glowstone", "mcl_glowstone.png", 15),
        ("mcl_nether:magma", "Magma Block", "mcl_magma.png", 3),
        ("mcl_nether:quartz_ore", "Nether Quartz Ore", "mcl_quartz_ore.png", 0),
        ("mcl_blackstone:nether_gold", "Nether Gold Ore", "mcl_nether_gold.png", 0),
        ("mcl_nether:ancient_debris", "Ancient Debris", "mcl_ancient_debris.png", 0),
        ("mcl_nether:soul_sand", "Soul Sand", "mcl_soul_sand.png", 0),
        ("mcl_blackstone:soul_soil", "Soul Soil", "mcl_soul_soil.png", 0),
        ("mcl_crimson:crimson_nylium", "Crimson Nylium", "mcl_crimson_nylium.png", 0),
        ("mcl_crimson:warped_nylium", "Warped Nylium", "mcl_warped_nylium.png", 0),
        ("mcl_nether:nether_wart_block", "Nether Wart Block", "mcl_crimson_wart.png", 0),
        ("mcl_crimson:warped_wart_block", "Warped Wart Block", "mcl_warped_wart.png", 0),
        ("mcl_crimson:shroomlight", "Shroomlight", "mcl_shroomlight.png", 15),
        ("mcl_crimson:crimson_hyphae", "Crimson Stem", "mcl_crimson_hyphae.png", 0),
        ("mcl_crimson:warped_hyphae", "Warped Stem", "mcl_warped_hyphae.png", 0),
        ("mcl_blackstone:blackstone", "Blackstone", "mcl_blackstone.png", 0),
        ("mcl_blackstone:basalt", "Basalt", "mcl_basalt.png", 0),
        ("mcl_blackstone:basalt_smooth", "Smooth Basalt", "mcl_basalt_smooth.png", 0),
    ];
    for &(nm, desc, tex, glow) in nether_solids {
        reg.register_node(NodeDef {
            name: nm.into(),
            description: desc.into(),
            drawtype: DrawType::Normal,
            light_source: glow,
            tiles: vec![TileSpec { name: tex.into(), color: None }],
            groups: groups_map(&[("pickaxey", 1), ("handy", 1)]),
            inventory_image: tex.into(),
            wield_image: tex.into(),
            ..Default::default()
        });
        reg.register_item(ItemDef {
            name: nm.into(),
            item_type: "node".into(),
            description: desc.into(),
            inventory_image: tex.into(),
            wield_image: tex.into(),
            is_node: true,
            ..Default::default()
        });
    }
    reg.register_node(NodeDef {
        name: "mcl_nether:portal".into(),
        description: "Nether Portal".into(),
        drawtype: DrawType::Glasslike,
        walkable: false,
        pointable: false,
        diggable: false,
        sunlight_propagates: true,
        use_texture_alpha: "blend".into(),
        light_source: 11,
        tiles: vec![TileSpec { name: "mcl_portal.png".into(), color: None }],
        ..Default::default()
    });
    for &(nm, desc, tex, ls) in &[
        ("mcl_fire:fire", "Fire", "mcl_fire.png", 15u8),
        ("mcl_fire:soul_fire", "Soul Fire", "mcl_soul_fire.png", 10u8),
        ("mcl_crimson:crimson_roots", "Crimson Roots", "mcl_poppy.png", 0u8),
        ("mcl_crimson:crimson_fungus", "Crimson Fungus", "mcl_poppy.png", 0u8),
        ("mcl_crimson:warped_roots", "Warped Roots", "mcl_tallgrass.png", 0u8),
        ("mcl_crimson:nether_sprouts", "Nether Sprouts", "mcl_tallgrass.png", 0u8),
        ("mcl_crimson:warped_fungus", "Warped Fungus", "mcl_dandelion.png", 0u8),
    ] {
        reg.register_node(NodeDef {
            name: nm.into(),
            description: desc.into(),
            drawtype: DrawType::Plantlike,
            walkable: false,
            buildable_to: true,
            sunlight_propagates: true,
            light_source: ls,
            use_texture_alpha: "clip".into(),
            tiles: vec![TileSpec { name: tex.into(), color: None }],
            groups: groups_map(&[("dig_immediate", 3)]),
            ..Default::default()
        });
    }

    // Aliases
    reg.register_alias("default:stone", "mcl_core:stone");
    reg.register_alias("default:dirt", "mcl_core:dirt");
    reg.register_alias("default:dirt_with_grass", "mcl_core:dirt_with_grass");
    reg.register_alias("default:sand", "mcl_core:sand");
    reg.register_alias("default:water_source", "mcl_core:water_source");
    reg.register_alias("mcl_core:tree", "mcl_trees:tree_oak");
    reg.register_alias("mcl_core:wood", "mcl_trees:wood_oak");
    reg.register_alias("mcl_core:leaves", "mcl_trees:leaves_oak");

    // Craft items & Foods
    for &(nm, desc, tex, eat) in &[
        ("mcl_core:stick", "Stick", "mcl_stick.png", 0),
        ("mcl_core:coal_lump", "Coal", "mcl_coal_lump.png", 0),
        ("mcl_core:iron_ingot", "Iron Ingot", "mcl_iron_ingot.png", 0),
        ("mcl_core:gold_ingot", "Gold Ingot", "mcl_gold_ingot.png", 0),
        ("mcl_core:diamond", "Diamond", "mcl_diamond_item.png", 0),
        ("mcl_core:redstone", "Redstone Dust", "mcl_redstone_item.png", 0),
        ("mcl_core:lapis", "Lapis Lazuli", "mcl_lapis_item.png", 0),
        ("mcl_core:emerald", "Emerald", "mcl_emerald_item.png", 0),
        ("mcl_core:apple", "Apple", "mcl_apple.png", 4),
        ("mcl_farming:bread", "Bread", "mcl_bread.png", 5),
        ("mcl_mobitems:cooked_beef", "Steak", "mcl_steak.png", 8),
    ] {
        let mut grp = HashMap::new();
        if eat > 0 {
            grp.insert("food".into(), 2);
            grp.insert("eatable".into(), eat);
        }
        reg.register_item(ItemDef {
            name: nm.into(),
            item_type: "craft".into(),
            description: desc.into(),
            inventory_image: tex.into(),
            wield_image: tex.into(),
            stack_max: 64,
            groups: grp,
            is_node: false,
            ..Default::default()
        });
    }

    // Tools (Wood / Stone / Iron / Diamond)
    reg_tool(&mut reg, "mcl_tools:pick_wood", "Wooden Pickaxe", "mcl_pick_wood.png", "pick", 1, 1.0, 60, 2);
    reg_tool(&mut reg, "mcl_tools:pick_stone", "Stone Pickaxe", "mcl_pick_stone.png", "pick", 2, 1.8, 132, 3);
    reg_tool(&mut reg, "mcl_tools:pick_iron", "Iron Pickaxe", "mcl_pick_iron.png", "pick", 3, 2.8, 251, 4);
    reg_tool(&mut reg, "mcl_tools:pick_diamond", "Diamond Pickaxe", "mcl_pick_diamond.png", "pick", 4, 4.2, 1562, 5);
    reg_tool(&mut reg, "mcl_tools:axe_wood", "Wooden Axe", "mcl_axe_wood.png", "axe", 1, 1.1, 60, 4);
    reg_tool(&mut reg, "mcl_tools:axe_iron", "Iron Axe", "mcl_axe_iron.png", "axe", 3, 2.8, 251, 6);
    reg_tool(&mut reg, "mcl_tools:shovel_wood", "Wooden Shovel", "mcl_shovel_wood.png", "shovel", 1, 1.1, 60, 2);
    reg_tool(&mut reg, "mcl_tools:shovel_iron", "Iron Shovel", "mcl_shovel_iron.png", "shovel", 3, 2.8, 251, 3);
    reg_tool(&mut reg, "mcl_tools:sword_wood", "Wooden Sword", "mcl_sword_wood.png", "sword", 1, 1.2, 60, 4);
    reg_tool(&mut reg, "mcl_tools:sword_iron", "Iron Sword", "mcl_sword_iron.png", "sword", 3, 2.2, 251, 6);
    reg_tool(&mut reg, "mcl_tools:sword_diamond", "Diamond Sword", "mcl_sword_diamond.png", "sword", 4, 3.0, 1562, 7);

    // Core survival recipes
    add_craft(&mut reg, "mcl_trees:wood_oak 4", &[&["group:tree"]]);
    add_craft(&mut reg, "mcl_core:stick 4", &[&["group:wood"], &["group:wood"]]);
    add_craft(
        &mut reg,
        "mcl_crafting_table:crafting_table",
        &[&["group:wood", "group:wood"], &["group:wood", "group:wood"]],
    );
    add_craft(
        &mut reg,
        "mcl_torches:torch 4",
        &[&["mcl_core:coal_lump"], &["mcl_core:stick"]],
    );
    add_craft(
        &mut reg,
        "mcl_furnaces:furnace",
        &[
            &["mcl_core:cobble", "mcl_core:cobble", "mcl_core:cobble"],
            &["mcl_core:cobble", "", "mcl_core:cobble"],
            &["mcl_core:cobble", "mcl_core:cobble", "mcl_core:cobble"],
        ],
    );
    add_craft(
        &mut reg,
        "mcl_chests:chest",
        &[
            &["group:wood", "group:wood", "group:wood"],
            &["group:wood", "", "group:wood"],
            &["group:wood", "group:wood", "group:wood"],
        ],
    );
    for &(mat, tier) in &[
        ("group:wood", "wood"),
        ("mcl_core:cobble", "stone"),
        ("mcl_core:iron_ingot", "iron"),
        ("mcl_core:diamond", "diamond"),
    ] {
        add_craft(
            &mut reg,
            &format!("mcl_tools:pick_{tier}"),
            &[
                &[mat, mat, mat],
                &["", "mcl_core:stick", ""],
                &["", "mcl_core:stick", ""],
            ],
        );
    }
    for &(mat, tier) in &[("group:wood", "wood"), ("mcl_core:iron_ingot", "iron")] {
        add_craft(
            &mut reg,
            &format!("mcl_tools:axe_{tier}"),
            &[
                &[mat, mat, ""],
                &[mat, "mcl_core:stick", ""],
                &["", "mcl_core:stick", ""],
            ],
        );
        add_craft(
            &mut reg,
            &format!("mcl_tools:shovel_{tier}"),
            &[
                &[mat],
                &["mcl_core:stick"],
                &["mcl_core:stick"],
            ],
        );
    }
    for &(mat, tier) in &[
        ("group:wood", "wood"),
        ("mcl_core:iron_ingot", "iron"),
        ("mcl_core:diamond", "diamond"),
    ] {
        add_craft(
            &mut reg,
            &format!("mcl_tools:sword_{tier}"),
            &[&[mat], &[mat], &["mcl_core:stick"]],
        );
    }

    // Procedural 32x32 pixel-art texture map
    let mut raw: HashMap<String, RgbaImage> = HashMap::new();
    raw.insert("mcl_stone.png".into(), tex_noise([125, 125, 128], 13, 1));
    raw.insert("mcl_cobble.png".into(), tex_bordered([112, 112, 116], [78, 78, 82], 2));
    raw.insert("mcl_dirt.png".into(), tex_noise([134, 96, 67], 14, 3));
    raw.insert("mcl_grass_top.png".into(), tex_noise([94, 162, 66], 16, 4));
    raw.insert("mcl_grass_side.png".into(), tex_top_cap([134, 96, 67], [94, 162, 66], 3, 5));
    raw.insert("mcl_snow.png".into(), tex_noise([238, 245, 250], 7, 6));
    raw.insert("mcl_snow_side.png".into(), tex_top_cap([134, 96, 67], [238, 245, 250], 3, 7));
    raw.insert("mcl_podzol_top.png".into(), tex_noise([104, 72, 42], 14, 8));
    raw.insert("mcl_podzol_side.png".into(), tex_top_cap([134, 96, 67], [104, 72, 42], 3, 9));
    raw.insert("mcl_sand.png".into(), tex_noise([222, 208, 152], 11, 10));
    raw.insert("mcl_sandstone.png".into(), tex_top_cap([214, 198, 142], [226, 212, 158], 4, 11));
    raw.insert("mcl_gravel.png".into(), tex_noise([132, 128, 126], 24, 12));
    raw.insert("mcl_clay.png".into(), tex_noise([156, 162, 174], 10, 13));
    raw.insert("mcl_bedrock.png".into(), tex_noise([54, 54, 58], 26, 14));
    raw.insert("mcl_deepslate.png".into(), tex_noise([76, 78, 86], 14, 15));
    raw.insert("mcl_obsidian.png".into(), tex_noise([28, 18, 42], 16, 16));
    raw.insert("mcl_brick.png".into(), tex_planks([152, 74, 58], 17));
    raw.insert("mcl_bookshelf.png".into(), tex_planks([146, 98, 56], 18));
    raw.insert("mcl_cactus_top.png".into(), tex_log_top([48, 112, 42], [72, 146, 62], 19));
    raw.insert("mcl_cactus_side.png".into(), tex_log_side([52, 122, 46], [36, 92, 32], 20));
    raw.insert("mcl_ice.png".into(), tex_alpha([148, 202, 248], 210, 9, 21));
    raw.insert("mcl_glass.png".into(), tex_alpha([208, 236, 248], 80, 5, 22));
    raw.insert("mcl_water.png".into(), tex_alpha([48, 116, 216], 195, 14, 23));
    raw.insert("mcl_lava.png".into(), tex_noise([232, 92, 22], 30, 24));

    // Ores & blocks
    raw.insert("mcl_ore_coal.png".into(), tex_ore([125, 125, 128], [32, 32, 36], [48, 48, 54], 30));
    raw.insert("mcl_ore_iron.png".into(), tex_ore([125, 125, 128], [186, 142, 114], [224, 186, 154], 31));
    raw.insert("mcl_ore_gold.png".into(), tex_ore([125, 125, 128], [234, 194, 52], [255, 232, 110], 32));
    raw.insert("mcl_ore_diamond.png".into(), tex_ore([125, 125, 128], [72, 224, 232], [160, 250, 255], 33));
    raw.insert("mcl_ore_redstone.png".into(), tex_ore([125, 125, 128], [214, 34, 34], [255, 92, 92], 34));
    raw.insert("mcl_ore_lapis.png".into(), tex_ore([125, 125, 128], [36, 74, 198], [84, 124, 245], 35));
    raw.insert("mcl_ore_emerald.png".into(), tex_ore([125, 125, 128], [40, 202, 86], [116, 246, 148], 36));
    raw.insert("mcl_block_coal.png".into(), tex_bordered([28, 28, 32], [18, 18, 22], 37));
    raw.insert("mcl_block_iron.png".into(), tex_bordered([212, 214, 218], [164, 166, 172], 38));
    raw.insert("mcl_block_gold.png".into(), tex_bordered([244, 204, 54], [198, 152, 28], 39));
    raw.insert("mcl_block_diamond.png".into(), tex_bordered([86, 228, 232], [44, 178, 188], 40));

    // Wood & leaves
    raw.insert("mcl_oak_log_side.png".into(), tex_log_side([104, 82, 52], [74, 56, 34], 41));
    raw.insert("mcl_oak_log_top.png".into(), tex_log_top([96, 74, 46], [176, 142, 92], 42));
    raw.insert("mcl_birch_log_side.png".into(), tex_log_side([226, 222, 214], [54, 52, 48], 43));
    raw.insert("mcl_birch_log_top.png".into(), tex_log_top([218, 214, 206], [196, 172, 128], 44));
    raw.insert("mcl_spruce_log_side.png".into(), tex_log_side([62, 44, 28], [44, 30, 18], 45));
    raw.insert("mcl_spruce_log_top.png".into(), tex_log_top([58, 40, 26], [134, 98, 62], 46));
    raw.insert("mcl_jungle_log_side.png".into(), tex_log_side([92, 74, 44], [64, 54, 30], 47));
    raw.insert("mcl_acacia_log_side.png".into(), tex_log_side([106, 98, 90], [82, 74, 68], 48));
    raw.insert("mcl_acacia_log_top.png".into(), tex_log_top([96, 90, 82], [176, 94, 54], 49));
    raw.insert("mcl_leaves_oak.png".into(), tex_leaves([68, 138, 42], 50));
    raw.insert("mcl_leaves_birch.png".into(), tex_leaves([94, 148, 62], 51));
    raw.insert("mcl_leaves_spruce.png".into(), tex_leaves([48, 98, 56], 52));
    raw.insert("mcl_oak_planks.png".into(), tex_planks([162, 124, 72], 53));
    raw.insert("mcl_birch_planks.png".into(), tex_planks([208, 192, 138], 54));
    raw.insert("mcl_spruce_planks.png".into(), tex_planks([114, 82, 48], 55));

    // Utility, lights, flora
    raw.insert("mcl_torch.png".into(), tex_torch());
    raw.insert("mcl_lantern.png".into(), tex_bordered([252, 208, 92], [58, 62, 72], 56));
    raw.insert("mcl_craft_top.png".into(), tex_bordered([148, 104, 62], [72, 46, 26], 57));
    raw.insert("mcl_craft_side.png".into(), tex_planks([152, 110, 66], 58));
    raw.insert("mcl_chest_top.png".into(), tex_bordered([156, 112, 54], [92, 62, 28], 59));
    raw.insert("mcl_chest_side.png".into(), tex_bordered([146, 102, 48], [86, 58, 24], 60));
    raw.insert("mcl_chest_front.png".into(), tex_bordered([166, 122, 58], [202, 198, 182], 61));
    raw.insert("mcl_furnace_top.png".into(), tex_bordered([126, 126, 130], [72, 72, 76], 62));
    raw.insert("mcl_furnace_front.png".into(), tex_bordered([96, 96, 102], [44, 44, 48], 63));
    raw.insert("mcl_tallgrass.png".into(), tex_tallgrass());
    raw.insert("mcl_dandelion.png".into(), tex_plant([64, 146, 44], [244, 212, 42], 64));
    raw.insert("mcl_poppy.png".into(), tex_plant([58, 138, 42], [220, 44, 38], 65));

    // Nether
    raw.insert("mcl_netherrack.png".into(), tex_noise([118, 44, 44], 18, 70));
    raw.insert("mcl_glowstone.png".into(), tex_noise([238, 198, 112], 32, 71));
    raw.insert("mcl_magma.png".into(), tex_ore([66, 24, 22], [238, 108, 24], [255, 206, 62], 72));
    raw.insert("mcl_quartz_ore.png".into(), tex_ore([118, 44, 44], [228, 220, 210], [250, 246, 240], 73));
    raw.insert("mcl_nether_gold.png".into(), tex_ore([118, 44, 44], [236, 188, 52], [255, 232, 108], 74));
    raw.insert("mcl_ancient_debris.png".into(), tex_top_cap([96, 68, 58], [134, 98, 84], 4, 75));
    raw.insert("mcl_soul_sand.png".into(), tex_noise([84, 66, 54], 14, 76));
    raw.insert("mcl_soul_soil.png".into(), tex_noise([74, 58, 46], 12, 77));
    raw.insert("mcl_crimson_nylium.png".into(), tex_top_cap([118, 44, 44], [156, 36, 52], 4, 78));
    raw.insert("mcl_warped_nylium.png".into(), tex_top_cap([118, 44, 44], [38, 134, 124], 4, 79));
    raw.insert("mcl_crimson_wart.png".into(), tex_noise([124, 20, 32], 16, 80));
    raw.insert("mcl_warped_wart.png".into(), tex_noise([26, 118, 112], 16, 81));
    raw.insert("mcl_shroomlight.png".into(), tex_noise([246, 172, 74], 24, 82));
    raw.insert("mcl_crimson_hyphae.png".into(), tex_log_side([128, 44, 62], [86, 26, 40], 83));
    raw.insert("mcl_warped_hyphae.png".into(), tex_log_side([42, 116, 114], [26, 74, 80], 84));
    raw.insert("mcl_blackstone.png".into(), tex_noise([44, 40, 48], 12, 85));
    raw.insert("mcl_basalt.png".into(), tex_log_side([78, 78, 84], [54, 54, 60], 86));
    raw.insert("mcl_basalt_smooth.png".into(), tex_noise([68, 68, 74], 8, 87));
    raw.insert("mcl_portal.png".into(), tex_alpha([144, 52, 224], 185, 28, 88));
    raw.insert("mcl_fire.png".into(), tex_plant([240, 96, 18], [255, 214, 68], 89));
    raw.insert("mcl_soul_fire.png".into(), tex_plant([46, 184, 212], [128, 240, 255], 90));

    // Items & tools
    raw.insert("mcl_stick.png".into(), tex_tool([116, 78, 42], [116, 78, 42], "stick"));
    raw.insert("mcl_coal_lump.png".into(), tex_item_orb([42, 42, 46], [24, 24, 28]));
    raw.insert("mcl_iron_ingot.png".into(), tex_item_orb([218, 220, 224], [156, 160, 166]));
    raw.insert("mcl_gold_ingot.png".into(), tex_item_orb([246, 206, 54], [192, 148, 24]));
    raw.insert("mcl_diamond_item.png".into(), tex_item_orb([84, 232, 242], [38, 178, 192]));
    raw.insert("mcl_redstone_item.png".into(), tex_item_orb([220, 34, 34], [148, 18, 18]));
    raw.insert("mcl_lapis_item.png".into(), tex_item_orb([44, 88, 218], [24, 52, 152]));
    raw.insert("mcl_emerald_item.png".into(), tex_item_orb([46, 214, 96], [22, 148, 56]));
    raw.insert("mcl_apple.png".into(), tex_item_orb([218, 42, 42], [152, 22, 22]));
    raw.insert("mcl_bread.png".into(), tex_item_orb([206, 156, 76], [142, 94, 38]));
    raw.insert("mcl_steak.png".into(), tex_item_orb([154, 72, 54], [98, 42, 30]));
    raw.insert("mcl_pick_wood.png".into(), tex_tool([162, 124, 72], [108, 72, 38], "pick"));
    raw.insert("mcl_pick_stone.png".into(), tex_tool([136, 136, 140], [108, 72, 38], "pick"));
    raw.insert("mcl_pick_iron.png".into(), tex_tool([220, 222, 228], [108, 72, 38], "pick"));
    raw.insert("mcl_pick_diamond.png".into(), tex_tool([78, 228, 236], [108, 72, 38], "pick"));
    raw.insert("mcl_axe_wood.png".into(), tex_tool([162, 124, 72], [108, 72, 38], "axe"));
    raw.insert("mcl_axe_iron.png".into(), tex_tool([220, 222, 228], [108, 72, 38], "axe"));
    raw.insert("mcl_shovel_wood.png".into(), tex_tool([162, 124, 72], [108, 72, 38], "shovel"));
    raw.insert("mcl_shovel_iron.png".into(), tex_tool([220, 222, 228], [108, 72, 38], "shovel"));
    raw.insert("mcl_sword_wood.png".into(), tex_tool([162, 124, 72], [108, 72, 38], "sword"));
    raw.insert("mcl_sword_iron.png".into(), tex_tool([220, 222, 228], [108, 72, 38], "sword"));
    raw.insert("mcl_sword_diamond.png".into(), tex_tool([78, 228, 236], [108, 72, 38], "sword"));

    // Skins
    let default_skin = default_character_skin();
    raw.insert("character.png".into(), default_skin.clone());
    raw.insert("mcl_skins_character_1.png".into(), default_skin);
    if let Ok(img) = image::load_from_memory(include_bytes!("../assets/skins/carterpcs.png")) {
        raw.insert("carterpcs.png".into(), img.to_rgba8());
    }

    crate::world::register_classic_catalog(&mut reg);
    for (k, v) in crate::world::build_classic_textures() {
        raw.entry(k).or_insert(v);
    }

    let preloaded = PreloadedTextures {
        files: HashMap::new(),
        raw_cache: raw,
        obj_meshes: HashMap::new(),
    };
    let atlas = TextureAtlas::from_preloaded(preloaded, &reg);
    (reg, atlas)
}
