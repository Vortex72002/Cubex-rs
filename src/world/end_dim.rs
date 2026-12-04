use crate::registry::{EngineRegistries, CONTENT_AIR, CONTENT_UNKNOWN};
use crate::world::light::propagate_world_light;
use crate::world::{Chunk, WorldStore, CHUNK_SIZE};
use glam::IVec3;
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use std::collections::HashSet;

pub const END_CHUNK_Y_RANGE: (i32, i32) = (-2, 6);

/// 8 Obsidian End Pillar coordinates `(world_x, world_z, cap_y)` ringing the central fountain.
pub const END_PILLAR_RING: [(i32, i32, i32); 8] = [
    (32, 0, 76),
    (23, 23, 82),
    (0, 34, 78),
    (-23, 23, 84),
    (-32, 0, 74),
    (-23, -23, 86),
    (0, -34, 80),
    (23, -23, 78),
];

#[derive(Debug, Clone)]
pub struct EndPalette {
    pub end_stone: u16,
    pub obsidian: u16,
    pub bedrock: u16,
    pub chorus_stem: u16,
    pub chorus_flower: u16,
    pub voidite_ore: u16,
    pub ender_crystal_ore: u16,
    pub dragon_egg: u16,
    pub end_exit_portal: u16,
}

impl EndPalette {
    pub fn from_registries(reg: &EngineRegistries) -> Self {
        let resolve = |names: &[&str], fallback: u16| -> u16 {
            for &nm in names {
                let id = reg.get_content_id(nm);
                if id != CONTENT_UNKNOWN {
                    return id;
                }
            }
            fallback
        };
        let base_stone = resolve(&["cubex:end_stone", "mcl_core:stone"], CONTENT_AIR);
        let obsidian = resolve(&["mcl_core:obsidian", "cubex:obsidian_steel_ore"], base_stone);
        let bedrock = resolve(&["mcl_core:bedrock"], obsidian);
        Self {
            end_stone: base_stone,
            obsidian,
            bedrock,
            chorus_stem: resolve(&["cubex:chorus_stem"], base_stone),
            chorus_flower: resolve(&["cubex:chorus_flower"], base_stone),
            voidite_ore: resolve(&["cubex:voidite_ore"], base_stone),
            ender_crystal_ore: resolve(&["cubex:ender_crystal_ore"], base_stone),
            dragon_egg: resolve(&["cubex:dragon_egg"], bedrock),
            end_exit_portal: resolve(&["cubex:end_exit_portal"], CONTENT_AIR),
        }
    }
}

#[inline]
fn end_hash3(x: i32, y: i32, z: i32, seed: u64) -> u64 {
    let mut h = seed
        ^ (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (z as i64 as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^ (h >> 27)
}

#[inline]
fn island_noise(x: f32, z: f32, seed: u64) -> f32 {
    let s = (seed & 0xFFFF) as f32 * 0.017;
    ((x * 0.045 + s).sin() * (z * 0.045 - s).cos() + (x * 0.11 - z * 0.09).sin() * 0.45) * 0.68
}

/// Generate a Dimension 3 (The End) chunk: central Void-stone island, 8 obsidian pillars,
/// central bedrock exit fountain, spawn platform, and outer Void islands with Voidite & Ender-Crystal ores.
pub fn generate_end_chunk(
    cpos: IVec3,
    seed: u64,
    palette: &EndPalette,
    _reg: &EngineRegistries,
) -> Chunk {
    let mut chunk = Chunk::new(cpos);
    let base_x = cpos.x * 16;
    let base_y = cpos.y * 16;
    let base_z = cpos.z * 16;

    for lz in 0..CHUNK_SIZE {
        let wz = base_z + lz as i32;
        for lx in 0..CHUNK_SIZE {
            let wx = base_x + lx as i32;
            let xf = wx as f32;
            let zf = wz as f32;
            let dist = (xf * xf + zf * zf).sqrt();

            // Central island or outer void islands
            let is_central = dist <= 52.0;
            let outer_wave = if dist >= 90.0 {
                let cell_x = (xf / 42.0).round() * 42.0;
                let cell_z = (zf / 42.0).round() * 42.0;
                let ld = ((xf - cell_x).powi(2) + (zf - cell_z).powi(2)).sqrt();
                let rad = 11.0 + ((end_hash3(cell_x as i32, 0, cell_z as i32, seed) % 9) as f32);
                ld <= rad
            } else {
                false
            };

            let (island_top, island_bottom) = if is_central {
                let edge_t = (dist / 52.0).clamp(0.0, 1.0);
                let top = 56 + (island_noise(xf, zf, seed) * 2.5 * (1.0 - edge_t * 0.5)).round() as i32;
                let bottom = 26 + (edge_t.powf(1.6) * 28.0).round() as i32;
                (Some(top), Some(bottom))
            } else if outer_wave {
                let top = 55 + (island_noise(xf, zf, seed ^ 77) * 3.0).round() as i32;
                let bottom = 44 + (island_noise(xf * 1.4, zf * 1.4, seed ^ 19) * 4.0).abs().round() as i32;
                (Some(top), Some(bottom))
            } else {
                (None, None)
            };

            let pillar_opt = END_PILLAR_RING
                .iter()
                .find(|&&(px, pz, _)| (wx - px).abs() <= 2 && (wz - pz).abs() <= 2);

            for ly in 0..CHUNK_SIZE {
                let wy = base_y + ly as i32;
                let mut node_id = CONTENT_AIR;

                if let (Some(top), Some(bot)) = (island_top, island_bottom) {
                    if wy >= bot && wy <= top {
                        let ore_roll = end_hash3(wx / 2, wy / 2, wz / 2, seed ^ 0x4E44) % 96;
                        node_id = if wy <= top - 2 && ore_roll == 0 {
                            palette.voidite_ore
                        } else if wy <= top - 3 && ore_roll == 1 && dist >= 75.0 {
                            palette.ender_crystal_ore
                        } else {
                            palette.end_stone
                        };
                    }
                    // Outer-island chorus plants
                    if outer_wave && wy > top && wy <= top + 6 {
                        if end_hash3(wx, 11, wz, seed ^ 0xC020) % 72 == 0 {
                            node_id = if wy == top + 6 {
                                palette.chorus_flower
                            } else {
                                palette.chorus_stem
                            };
                        }
                    }
                }

                // Obsidian pillars + bedrock crystal base
                if let Some(&(px, pz, cap_y)) = pillar_opt {
                    if wx.abs_diff(px) + wz.abs_diff(pz) <= 3 && wy >= 44 && wy <= cap_y {
                        node_id = if wy == cap_y && wx == px && wz == pz {
                            palette.bedrock
                        } else {
                            palette.obsidian
                        };
                    }
                }

                // Central Bedrock Exit Fountain Pedestal at (0, 56..62, 0)
                let fountain_r2 = wx * wx + wz * wz;
                if fountain_r2 <= 10 && wy == 56 {
                    node_id = palette.bedrock;
                } else if (5..=10).contains(&fountain_r2) && wy == 57 {
                    node_id = palette.bedrock;
                } else if wx == 0 && wz == 0 && (57..=61).contains(&wy) {
                    node_id = palette.bedrock;
                }

                // Safe Obsidian arrival pad near south edge of central island (0, 56..57, 42)
                if wx.abs() <= 2 && (wz - 42).abs() <= 2 && wy == 56 {
                    node_id = palette.obsidian;
                }

                if node_id != CONTENT_AIR {
                    chunk.set(lx, ly, lz, node_id, 15, 0);
                }
            }
        }
    }

    chunk.modified = false;
    chunk
}

/// Fill the central bedrock exit fountain with End Exit Portal blocks and place the Dragon Egg atop the spire.
pub fn activate_end_exit_portal(end_world: &WorldStore, reg: &EngineRegistries) -> Vec<IVec3> {
    let palette = EndPalette::from_registries(reg);
    let mut changed = Vec::new();
    for dz in -2i32..=2 {
        for dx in -2i32..=2 {
            let r2 = dx * dx + dz * dz;
            if r2 <= 4 && !(dx == 0 && dz == 0) {
                let p = IVec3::new(dx, 57, dz);
                end_world.set_node(p, palette.end_exit_portal, 15, 0);
                changed.push(p);
            }
        }
    }
    let egg_pos = IVec3::new(0, 62, 0);
    end_world.set_node(egg_pos, palette.dragon_egg, 15, 0);
    changed.push(egg_pos);
    changed
}

/// Synchronously ensures a square radius of End chunk columns (`y = -2..=6`) exists and is lit.
pub fn ensure_end_columns(
    end_world: &WorldStore,
    center_cx: i32,
    center_cz: i32,
    radius: i32,
    seed: u64,
    pal: &EndPalette,
    reg: &EngineRegistries,
) -> Vec<IVec3> {
    let existing: HashSet<IVec3> = end_world.chunks.read().keys().copied().collect();
    let mut missing = Vec::new();
    for cz in (center_cz - radius)..=(center_cz + radius) {
        for cx in (center_cx - radius)..=(center_cx + radius) {
            for cy in END_CHUNK_Y_RANGE.0..=END_CHUNK_Y_RANGE.1 {
                let cpos = IVec3::new(cx, cy, cz);
                if !existing.contains(&cpos) {
                    missing.push(cpos);
                }
            }
        }
    }
    if missing.is_empty() {
        return Vec::new();
    }
    #[cfg(not(target_arch = "wasm32"))]
    let chunks: Vec<Chunk> = missing
        .into_par_iter()
        .map(|cpos| generate_end_chunk(cpos, seed, pal, reg))
        .collect();
    #[cfg(target_arch = "wasm32")]
    let chunks: Vec<Chunk> = missing
        .into_iter()
        .map(|cpos| generate_end_chunk(cpos, seed, pal, reg))
        .collect();
    let coords: Vec<IVec3> = chunks.iter().map(|c| c.pos).collect();
    for ch in chunks {
        end_world.insert_chunk(ch);
    }
    propagate_world_light(end_world, &coords, reg);
    coords
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::dimension::DimensionId;
    use crate::world::{register_progression_catalog, Difficulty, Gamerules, WorldGenType};

    #[test]
    fn end_dim_generates_pillars_fountain_and_exit_portal() {
        let mut reg = EngineRegistries::new();
        register_progression_catalog(&mut reg);
        let pal = EndPalette::from_registries(&reg);
        let dir = std::env::temp_dir().join("cubex_end_dim_unit_test");
        let _ = std::fs::remove_dir_all(&dir);
        let ew = WorldStore::new_for_dimension(
            &dir,
            4242,
            DimensionId::End,
            WorldGenType::Progression3D,
            Difficulty::Normal,
            Gamerules::default(),
            "Survival",
        );

        let coords = ensure_end_columns(&ew, 0, 0, 2, 4242, &pal, &reg);
        assert!(!coords.is_empty());

        // Central fountain pedestal + obsidian pillars must be present
        assert_eq!(ew.get_node(IVec3::new(0, 56, 0)).0, pal.bedrock);
        let (px, pz, cap_y) = END_PILLAR_RING[0];
        assert_eq!(ew.get_node(IVec3::new(px, cap_y, pz)).0, pal.bedrock);
        assert_eq!(ew.get_node(IVec3::new(px, cap_y - 2, pz)).0, pal.obsidian);

        // Activating exit portal fills fountain with exit portal blocks and places Dragon Egg
        let changed = activate_end_exit_portal(&ew, &reg);
        assert!(!changed.is_empty());
        assert_eq!(ew.get_node(IVec3::new(1, 57, 0)).0, pal.end_exit_portal);
        assert_eq!(ew.get_node(IVec3::new(0, 62, 0)).0, pal.dragon_egg);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
