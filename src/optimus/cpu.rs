use serde::{Deserialize, Serialize};
#[cfg(not(target_arch = "wasm32"))]
use sysinfo::System;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CpuProfileId {
    #[default]
    Auto,
    AppleMBase,
    AppleMPro,
    AppleMMaxUltra,
    Ryzen7000,
    Ryzen9000,
    CoreLegacy,
    CoreModern,
}

impl CpuProfileId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::AppleMBase => "m_base",
            Self::AppleMPro => "m_pro",
            Self::AppleMMaxUltra => "m_max_ultra",
            Self::Ryzen7000 => "ryzen_7000",
            Self::Ryzen9000 => "ryzen_9000",
            Self::CoreLegacy => "core_legacy",
            Self::CoreModern => "core_modern",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (Detected)",
            Self::AppleMBase => "Optimus M-Base",
            Self::AppleMPro => "Optimus M-Pro",
            Self::AppleMMaxUltra => "Optimus M-Max / Ultra",
            Self::Ryzen7000 => "Optimus Ryzen 7000",
            Self::Ryzen9000 => "Optimus Ryzen 9000",
            Self::CoreLegacy => "Optimus Core Legacy (6th-9th)",
            Self::CoreModern => "Optimus Core Modern (10th-Latest)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::AppleMBase => "M-Base",
            Self::AppleMPro => "M-Pro",
            Self::AppleMMaxUltra => "M-Max/Ultra",
            Self::Ryzen7000 => "Ryzen 7000",
            Self::Ryzen9000 => "Ryzen 9000",
            Self::CoreLegacy => "Core Legacy",
            Self::CoreModern => "Core Modern",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "m_base" | "apple_m_base" | "m-base" => Self::AppleMBase,
            "m_pro" | "apple_m_pro" | "m-pro" => Self::AppleMPro,
            "m_max_ultra" | "apple_m_max" | "m-max" | "m-ultra" => Self::AppleMMaxUltra,
            "ryzen_7000" | "ryzen7000" => Self::Ryzen7000,
            "ryzen_9000" | "ryzen9000" => Self::Ryzen9000,
            "core_legacy" | "legacy" | "core6_9" => Self::CoreLegacy,
            "core_modern" | "modern" | "core10_plus" => Self::CoreModern,
            _ => Self::Auto,
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            Self::Auto => Self::CoreLegacy,
            Self::CoreLegacy => Self::CoreModern,
            Self::CoreModern => Self::Ryzen7000,
            Self::Ryzen7000 => Self::Ryzen9000,
            Self::Ryzen9000 => Self::AppleMBase,
            Self::AppleMBase => Self::AppleMPro,
            Self::AppleMPro => Self::AppleMMaxUltra,
            Self::AppleMMaxUltra => Self::Auto,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CpuHardwareInfo {
    pub brand: String,
    pub short_model: String,
    pub logical_cores: usize,
    pub physical_cores: usize,
    pub total_ram_bytes: u64,
}

impl Default for CpuHardwareInfo {
    fn default() -> Self {
        Self {
            brand: "Unknown CPU".into(),
            short_model: "CPU".into(),
            logical_cores: 4,
            physical_cores: 4,
            total_ram_bytes: 8 * 1024 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CpuSiliconProfile {
    pub id: CpuProfileId,
    pub name: &'static str,
    pub short_name: &'static str,
    pub cpu_score: u32,
    pub meshing_threads: usize,
    pub background_threads: usize,
    pub ram_chunk_cache_mb: usize,
    pub max_gen_columns_per_tick: usize,
    pub max_mesh_dispatch_per_tick: usize,
    pub l3_friendly_batching: bool,
    pub unified_memory_zero_copy: bool,
    pub hybrid_p_e_cores: bool,
}

fn extract_short_cpu_model(brand: &str) -> String {
    let clean = brand
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace("CPU", "")
        .replace("Processor", "")
        .replace("with Radeon Graphics", "");
    let tokens: Vec<&str> = clean.split_whitespace().collect();
    for tok in &tokens {
        let lower = tok.to_ascii_lowercase();
        if lower.starts_with("i3-")
            || lower.starts_with("i5-")
            || lower.starts_with("i7-")
            || lower.starts_with("i9-")
        {
            return (*tok).to_string();
        }
    }
    if tokens.iter().any(|t| t.eq_ignore_ascii_case("Apple")) {
        if let Some(pos) = tokens.iter().position(|t| {
            let l = t.to_ascii_lowercase();
            l.starts_with('m') && l.chars().nth(1).is_some_and(|c| c.is_ascii_digit())
        }) {
            return tokens[pos..].iter().take(2).copied().collect::<Vec<_>>().join(" ");
        }
    }
    if let Some(pos) = tokens.iter().position(|t| t.eq_ignore_ascii_case("Ryzen")) {
        return tokens[pos..].iter().take(3).copied().collect::<Vec<_>>().join(" ");
    }
    if let Some(pos) = tokens.iter().position(|t| t.eq_ignore_ascii_case("Ultra")) {
        return format!(
            "Core {}",
            tokens[pos..].iter().take(3).copied().collect::<Vec<_>>().join(" ")
        );
    }
    tokens.into_iter().take(3).collect::<Vec<_>>().join(" ")
}

#[cfg(not(target_arch = "wasm32"))]
pub fn detect_host_cpu() -> CpuHardwareInfo {
    let mut sys = System::new();
    sys.refresh_cpu_all();
    sys.refresh_memory();

    let brand = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
                "Apple Silicon".into()
            } else {
                "Generic x86_64 CPU".into()
            }
        });
    let logical_cores = sys.cpus().len().max(1);
    let physical_cores = System::physical_core_count()
        .unwrap_or(logical_cores)
        .clamp(1, logical_cores);
    let total_ram_bytes = sys.total_memory().max(2 * 1024 * 1024 * 1024);
    let short_model = extract_short_cpu_model(&brand);

    CpuHardwareInfo {
        brand,
        short_model,
        logical_cores,
        physical_cores,
        total_ram_bytes,
    }
}

#[cfg(target_arch = "wasm32")]
pub fn detect_host_cpu() -> CpuHardwareInfo {
    let logical_cores = web_sys::window()
        .map(|w| w.navigator().hardware_concurrency() as usize)
        .unwrap_or(4)
        .clamp(1, 32);
    CpuHardwareInfo {
        brand: format!("WebAssembly ({logical_cores} threads)"),
        short_model: format!("WASM-{logical_cores}C"),
        logical_cores,
        physical_cores: (logical_cores / 2).max(1),
        total_ram_bytes: 4 * 1024 * 1024 * 1024,
    }
}

fn parse_intel_core_gen(lower_brand: &str) -> Option<u32> {
    if lower_brand.contains("core ultra") || lower_brand.contains("ultra ") {
        return Some(15);
    }
    for prefix in ["i3-", "i5-", "i7-", "i9-"] {
        if let Some(pos) = lower_brand.find(prefix) {
            let rest = &lower_brand[pos + prefix.len()..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.len() >= 5 {
                if let Ok(gen_num) = digits[..2].parse::<u32>() {
                    return Some(gen_num);
                }
            } else if digits.len() == 4 {
                if let Ok(gen_num) = digits[..1].parse::<u32>() {
                    return Some(gen_num);
                }
            }
        }
    }
    None
}

fn parse_ryzen_model(lower_brand: &str) -> Option<u32> {
    for word in lower_brand.split(|c: char| !c.is_ascii_alphanumeric()) {
        if word.len() >= 4 {
            let digits: String = word.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.len() == 4 {
                if let Ok(num) = digits.parse::<u32>() {
                    if (1000..=9999).contains(&num) {
                        return Some(num);
                    }
                }
            }
        }
    }
    None
}

fn ram_scaled_cache_mb(total_ram_bytes: u64, base_mb: usize, max_mb: usize) -> usize {
    let total_gb = (total_ram_bytes / (1024 * 1024 * 1024)) as usize;
    if total_gb >= 30 {
        max_mb
    } else if total_gb >= 15 {
        (base_mb * 2).min(max_mb)
    } else {
        base_mb
    }
}

pub fn build_cpu_profile(id: CpuProfileId, hw: &CpuHardwareInfo) -> CpuSiliconProfile {
    let lower = hw.brand.to_ascii_lowercase();
    let x3d_bonus = if lower.contains("x3d") { 60 } else { 0 };
    let logical = hw.logical_cores.max(2);
    let physical = hw.physical_cores.max(2);

    match id {
        CpuProfileId::AppleMBase => CpuSiliconProfile {
            id: CpuProfileId::AppleMBase,
            name: CpuProfileId::AppleMBase.label(),
            short_name: CpuProfileId::AppleMBase.short_label(),
            cpu_score: 580,
            meshing_threads: logical.saturating_sub(4).clamp(4, 6),
            background_threads: 2,
            ram_chunk_cache_mb: ram_scaled_cache_mb(hw.total_ram_bytes, 1024, 1536),
            max_gen_columns_per_tick: 6,
            max_mesh_dispatch_per_tick: 16,
            l3_friendly_batching: false,
            unified_memory_zero_copy: true,
            hybrid_p_e_cores: true,
        },
        CpuProfileId::AppleMPro => CpuSiliconProfile {
            id: CpuProfileId::AppleMPro,
            name: CpuProfileId::AppleMPro.label(),
            short_name: CpuProfileId::AppleMPro.short_label(),
            cpu_score: 740,
            meshing_threads: logical.saturating_sub(2).clamp(8, 10),
            background_threads: 4,
            ram_chunk_cache_mb: 1536,
            max_gen_columns_per_tick: 8,
            max_mesh_dispatch_per_tick: 24,
            l3_friendly_batching: false,
            unified_memory_zero_copy: true,
            hybrid_p_e_cores: true,
        },
        CpuProfileId::AppleMMaxUltra => CpuSiliconProfile {
            id: CpuProfileId::AppleMMaxUltra,
            name: CpuProfileId::AppleMMaxUltra.label(),
            short_name: CpuProfileId::AppleMMaxUltra.short_label(),
            cpu_score: 900,
            meshing_threads: logical.saturating_sub(2).clamp(12, 24),
            background_threads: 6,
            ram_chunk_cache_mb: ram_scaled_cache_mb(hw.total_ram_bytes, 3072, 4096),
            max_gen_columns_per_tick: 12,
            max_mesh_dispatch_per_tick: 32,
            l3_friendly_batching: false,
            unified_memory_zero_copy: true,
            hybrid_p_e_cores: true,
        },
        CpuProfileId::Ryzen7000 => CpuSiliconProfile {
            id: CpuProfileId::Ryzen7000,
            name: CpuProfileId::Ryzen7000.label(),
            short_name: CpuProfileId::Ryzen7000.short_label(),
            cpu_score: 760 + x3d_bonus,
            meshing_threads: physical.saturating_sub(2).clamp(4, 14),
            background_threads: 2,
            ram_chunk_cache_mb: ram_scaled_cache_mb(hw.total_ram_bytes, 1024, 3072),
            max_gen_columns_per_tick: 8,
            max_mesh_dispatch_per_tick: 24,
            l3_friendly_batching: true,
            unified_memory_zero_copy: false,
            hybrid_p_e_cores: false,
        },
        CpuProfileId::Ryzen9000 => CpuSiliconProfile {
            id: CpuProfileId::Ryzen9000,
            name: CpuProfileId::Ryzen9000.label(),
            short_name: CpuProfileId::Ryzen9000.short_label(),
            cpu_score: 820 + x3d_bonus,
            meshing_threads: physical.saturating_sub(2).clamp(4, 16),
            background_threads: 4,
            ram_chunk_cache_mb: ram_scaled_cache_mb(hw.total_ram_bytes, 1536, 4096),
            max_gen_columns_per_tick: 10,
            max_mesh_dispatch_per_tick: 28,
            l3_friendly_batching: true,
            unified_memory_zero_copy: false,
            hybrid_p_e_cores: false,
        },
        CpuProfileId::CoreLegacy => CpuSiliconProfile {
            id: CpuProfileId::CoreLegacy,
            name: CpuProfileId::CoreLegacy.label(),
            short_name: CpuProfileId::CoreLegacy.short_label(),
            cpu_score: 420,
            meshing_threads: logical.saturating_sub(2).clamp(2, 6),
            background_threads: 2,
            ram_chunk_cache_mb: ram_scaled_cache_mb(hw.total_ram_bytes, 1024, 4096),
            max_gen_columns_per_tick: 2,
            max_mesh_dispatch_per_tick: 10,
            l3_friendly_batching: true,
            unified_memory_zero_copy: false,
            hybrid_p_e_cores: false,
        },
        CpuProfileId::CoreModern => CpuSiliconProfile {
            id: CpuProfileId::CoreModern,
            name: CpuProfileId::CoreModern.label(),
            short_name: CpuProfileId::CoreModern.short_label(),
            cpu_score: 700,
            meshing_threads: logical.saturating_sub(4).clamp(6, 16),
            background_threads: 4,
            ram_chunk_cache_mb: ram_scaled_cache_mb(hw.total_ram_bytes, 1024, 3072),
            max_gen_columns_per_tick: 6,
            max_mesh_dispatch_per_tick: 20,
            l3_friendly_batching: false,
            unified_memory_zero_copy: false,
            hybrid_p_e_cores: true,
        },
        CpuProfileId::Auto => classify_cpu(hw),
    }
}

pub fn classify_cpu(hw: &CpuHardwareInfo) -> CpuSiliconProfile {
    let lower = hw.brand.to_ascii_lowercase();

    if lower.contains("apple") || (cfg!(all(target_os = "macos", target_arch = "aarch64")) && !lower.contains("intel")) {
        let id = if lower.contains("max") || lower.contains("ultra") || hw.logical_cores >= 16 {
            CpuProfileId::AppleMMaxUltra
        } else if lower.contains("pro") || hw.logical_cores >= 10 {
            CpuProfileId::AppleMPro
        } else {
            CpuProfileId::AppleMBase
        };
        return build_cpu_profile(id, hw);
    }

    if lower.contains("ryzen") || lower.contains("amd") {
        if let Some(model) = parse_ryzen_model(&lower) {
            if model >= 9000 || lower.contains("ryzen ai 9") {
                return build_cpu_profile(CpuProfileId::Ryzen9000, hw);
            }
            if model >= 7000 {
                return build_cpu_profile(CpuProfileId::Ryzen7000, hw);
            }
        }
        return CpuSiliconProfile {
            id: CpuProfileId::Ryzen7000,
            name: "Optimus AMD Desktop",
            short_name: "AMD Ryzen",
            cpu_score: 610 + if lower.contains("x3d") { 60 } else { 0 },
            meshing_threads: hw.physical_cores.saturating_sub(2).clamp(4, 12),
            background_threads: 2,
            ram_chunk_cache_mb: ram_scaled_cache_mb(hw.total_ram_bytes, 1024, 3072),
            max_gen_columns_per_tick: 6,
            max_mesh_dispatch_per_tick: 16,
            l3_friendly_batching: true,
            unified_memory_zero_copy: false,
            hybrid_p_e_cores: false,
        };
    }

    if let Some(gen_num) = parse_intel_core_gen(&lower) {
        if gen_num >= 10 {
            return build_cpu_profile(CpuProfileId::CoreModern, hw);
        }
        return build_cpu_profile(CpuProfileId::CoreLegacy, hw);
    }

    if hw.logical_cores <= 8 {
        build_cpu_profile(CpuProfileId::CoreLegacy, hw)
    } else {
        build_cpu_profile(CpuProfileId::CoreModern, hw)
    }
}

pub fn profile_for_cpu_override(id: CpuProfileId, hw: &CpuHardwareInfo) -> CpuSiliconProfile {
    if id == CpuProfileId::Auto {
        classify_cpu(hw)
    } else {
        build_cpu_profile(id, hw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_i7_6700_and_scales_ram_cache_on_32gb() {
        let hw = CpuHardwareInfo {
            brand: "Intel(R) Core(TM) i7-6700 CPU @ 3.40GHz".into(),
            short_model: extract_short_cpu_model("Intel(R) Core(TM) i7-6700 CPU @ 3.40GHz"),
            logical_cores: 8,
            physical_cores: 4,
            total_ram_bytes: 32 * 1024 * 1024 * 1024,
        };
        let prof = classify_cpu(&hw);
        assert_eq!(prof.id, CpuProfileId::CoreLegacy);
        assert_eq!(prof.meshing_threads, 6);
        assert_eq!(prof.ram_chunk_cache_mb, 4096);
        assert_eq!(prof.max_gen_columns_per_tick, 2);
        assert_eq!(hw.short_model, "i7-6700");
    }

    #[test]
    fn classifies_apple_silicon_and_ryzen_variants() {
        let m_base = classify_cpu(&CpuHardwareInfo {
            brand: "Apple M6".into(),
            short_model: "M6".into(),
            logical_cores: 10,
            physical_cores: 10,
            total_ram_bytes: 16 * 1024 * 1024 * 1024,
        });
        assert_eq!(m_base.id, CpuProfileId::AppleMPro); // 10 logical cores without "Max"

        let m_base_strict = classify_cpu(&CpuHardwareInfo {
            brand: "Apple M2".into(),
            short_model: "M2".into(),
            logical_cores: 8,
            physical_cores: 8,
            total_ram_bytes: 8 * 1024 * 1024 * 1024,
        });
        assert_eq!(m_base_strict.id, CpuProfileId::AppleMBase);
        assert!(m_base_strict.unified_memory_zero_copy);
        assert!(m_base_strict.meshing_threads >= 4 && m_base_strict.meshing_threads <= 6);

        let m_max = classify_cpu(&CpuHardwareInfo {
            brand: "Apple M6 Max".into(),
            short_model: "M6 Max".into(),
            logical_cores: 16,
            physical_cores: 16,
            total_ram_bytes: 48 * 1024 * 1024 * 1024,
        });
        assert_eq!(m_max.id, CpuProfileId::AppleMMaxUltra);
        assert!(m_max.ram_chunk_cache_mb >= 3072);

        let r7000 = classify_cpu(&CpuHardwareInfo {
            brand: "AMD Ryzen 7 7800X3D 8-Core Processor".into(),
            short_model: "Ryzen 7 7800X3D".into(),
            logical_cores: 16,
            physical_cores: 8,
            total_ram_bytes: 32 * 1024 * 1024 * 1024,
        });
        assert_eq!(r7000.id, CpuProfileId::Ryzen7000);
        assert_eq!(r7000.meshing_threads, 6);
        assert!(r7000.l3_friendly_batching);

        let r9000 = classify_cpu(&CpuHardwareInfo {
            brand: "AMD Ryzen 9 9950X 16-Core Processor".into(),
            short_model: "Ryzen 9 9950X".into(),
            logical_cores: 32,
            physical_cores: 16,
            total_ram_bytes: 64 * 1024 * 1024 * 1024,
        });
        assert_eq!(r9000.id, CpuProfileId::Ryzen9000);
        assert_eq!(r9000.meshing_threads, 14);

        let core_modern = classify_cpu(&CpuHardwareInfo {
            brand: "Intel(R) Core(TM) i7-13700K".into(),
            short_model: "i7-13700K".into(),
            logical_cores: 24,
            physical_cores: 16,
            total_ram_bytes: 32 * 1024 * 1024 * 1024,
        });
        assert_eq!(core_modern.id, CpuProfileId::CoreModern);
        assert!(core_modern.hybrid_p_e_cores);
    }
}
