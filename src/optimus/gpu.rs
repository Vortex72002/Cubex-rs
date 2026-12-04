use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FakeFrameMode {
    #[default]
    Auto,
    ForceOn,
    Off,
}

impl FakeFrameMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::ForceOn => "force_on",
            Self::Off => "off",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (Optimus)",
            Self::ForceOn => "Force ON (2x)",
            Self::Off => "OFF",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::ForceOn => "Force ON",
            Self::Off => "OFF",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "force_on" | "on" | "true" | "2x" => Self::ForceOn,
            "off" | "false" | "disabled" => Self::Off,
            _ => Self::Auto,
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            Self::Auto => Self::ForceOn,
            Self::ForceOn => Self::Off,
            Self::Off => Self::Auto,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GpuProfileId {
    #[default]
    Auto,
    Gtx745,
    Gtx1050,
    Gtx1060Or1650,
    Gtx1660,
    Rx560Or580,
    Rtx2060Or3050,
    Rtx3060,
    Rtx4060,
    Rtx5060,
    Rx6600Or7600Or9060,
    RtxHighEnd,
    Rtx50HighEnd,
    RxHighEnd,
    AppleMGpu,
    IntelIgpu,
    AmdIgpu,
    WebMetalWebGpu,
}

impl GpuProfileId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Gtx745 => "gtx_745",
            Self::Gtx1050 => "gtx_1050",
            Self::Gtx1060Or1650 => "gtx_1060_1650",
            Self::Gtx1660 => "gtx_1660",
            Self::Rx560Or580 => "rx_560_580",
            Self::Rtx2060Or3050 => "rtx_2060_3050",
            Self::Rtx3060 => "rtx_3060",
            Self::Rtx4060 => "rtx_4060",
            Self::Rtx5060 => "rtx_5060",
            Self::Rx6600Or7600Or9060 => "rx_6600_7600_9060",
            Self::RtxHighEnd => "rtx_high_end",
            Self::Rtx50HighEnd => "rtx_50_high_end",
            Self::RxHighEnd => "rx_high_end",
            Self::AppleMGpu => "apple_m_gpu",
            Self::IntelIgpu => "intel_igpu",
            Self::AmdIgpu => "amd_igpu",
            Self::WebMetalWebGpu => "web_metal_webgpu",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (Detected)",
            Self::Gtx745 => "Optimus GTX 745",
            Self::Gtx1050 => "Optimus GTX 1050 / 1050 Ti",
            Self::Gtx1060Or1650 => "Optimus GTX 1060 / 1650",
            Self::Gtx1660 => "Optimus GTX 1660 / Super",
            Self::Rx560Or580 => "Optimus RX 560 / RX 580",
            Self::Rtx2060Or3050 => "Optimus RTX 2060 / 3050",
            Self::Rtx3060 => "Optimus RTX 3060 / Ti",
            Self::Rtx4060 => "Optimus RTX 4060 / Ti",
            Self::Rtx5060 => "Optimus RTX 5060 / Ti",
            Self::Rx6600Or7600Or9060 => "Optimus RX 6600 / 7600 / 9060 XT",
            Self::RtxHighEnd => "Optimus RTX 3080-4090",
            Self::Rtx50HighEnd => "Optimus RTX 5070-5090",
            Self::RxHighEnd => "Optimus RX 7900 XTX / 9070 XT",
            Self::AppleMGpu => "Optimus Apple M-GPU (Metal UMA)",
            Self::IntelIgpu => "Optimus Intel UHD / Iris Xe / Arc iGPU",
            Self::AmdIgpu => "Optimus AMD Radeon Vega / 780M / 890M iGPU",
            Self::WebMetalWebGpu => "Optimus Web Metal/WebGPU",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Gtx745 => "GTX 745",
            Self::Gtx1050 => "GTX 1050",
            Self::Gtx1060Or1650 => "GTX 1060/1650",
            Self::Gtx1660 => "GTX 1660",
            Self::Rx560Or580 => "RX 560/580",
            Self::Rtx2060Or3050 => "RTX 2060/3050",
            Self::Rtx3060 => "RTX 3060",
            Self::Rtx4060 => "RTX 4060",
            Self::Rtx5060 => "RTX 5060",
            Self::Rx6600Or7600Or9060 => "RX 6600/7600",
            Self::RtxHighEnd => "RTX High-End",
            Self::Rtx50HighEnd => "RTX 5080/5090",
            Self::RxHighEnd => "RX 7900/9070",
            Self::AppleMGpu => "Apple M-GPU",
            Self::IntelIgpu => "Intel iGPU",
            Self::AmdIgpu => "AMD iGPU",
            Self::WebMetalWebGpu => "WebGPU/Metal",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "gtx_745" | "gtx745" => Self::Gtx745,
            "gtx_1050" | "gtx1050" => Self::Gtx1050,
            "gtx_1060_1650" | "gtx1060" | "gtx1650" => Self::Gtx1060Or1650,
            "gtx_1660" | "gtx1660" => Self::Gtx1660,
            "rx_560_580" | "rx580" => Self::Rx560Or580,
            "rtx_2060_3050" | "rtx2060" | "rtx3050" => Self::Rtx2060Or3050,
            "rtx_3060" | "rtx3060" => Self::Rtx3060,
            "rtx_4060" | "rtx4060" => Self::Rtx4060,
            "rtx_5060" | "rtx5060" => Self::Rtx5060,
            "rx_6600_7600_9060" | "rx6600" | "rx7600" => Self::Rx6600Or7600Or9060,
            "rtx_high_end" | "rtx4090" | "rtx4080" => Self::RtxHighEnd,
            "rtx_50_high_end" | "rtx5090" | "rtx5080" => Self::Rtx50HighEnd,
            "rx_high_end" | "rx7900xtx" | "rx9070xt" => Self::RxHighEnd,
            "apple_m_gpu" | "apple_m" | "metal" => Self::AppleMGpu,
            "intel_igpu" | "uhd" | "iris" => Self::IntelIgpu,
            "amd_igpu" | "vega" | "780m" | "890m" => Self::AmdIgpu,
            "web_metal_webgpu" | "webgpu" | "webgl" => Self::WebMetalWebGpu,
            _ => Self::Auto,
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            Self::Auto => Self::Gtx745,
            Self::Gtx745 => Self::Gtx1050,
            Self::Gtx1050 => Self::Gtx1060Or1650,
            Self::Gtx1060Or1650 => Self::Gtx1660,
            Self::Gtx1660 => Self::Rx560Or580,
            Self::Rx560Or580 => Self::Rtx2060Or3050,
            Self::Rtx2060Or3050 => Self::Rtx3060,
            Self::Rtx3060 => Self::Rtx4060,
            Self::Rtx4060 => Self::Rtx5060,
            Self::Rtx5060 => Self::Rx6600Or7600Or9060,
            Self::Rx6600Or7600Or9060 => Self::RtxHighEnd,
            Self::RtxHighEnd => Self::Rtx50HighEnd,
            Self::Rtx50HighEnd => Self::RxHighEnd,
            Self::RxHighEnd => Self::AppleMGpu,
            Self::AppleMGpu => Self::IntelIgpu,
            Self::IntelIgpu => Self::AmdIgpu,
            Self::AmdIgpu => Self::WebMetalWebGpu,
            Self::WebMetalWebGpu => Self::Auto,
        }
    }
}

#[derive(Debug, Clone)]
pub struct GpuSiliconProfile {
    pub id: GpuProfileId,
    pub name: &'static str,
    pub short_name: &'static str,
    pub gpu_score: u32,
    pub base_render_scale: f32,
    pub min_render_scale: f32,
    pub shadow_map_size: u32,
    pub vram_budget_mb: usize,
    pub lod_start_chunks: u32,
    pub max_chunk_uploads_per_frame: usize,
    pub min_chunk_uploads_per_frame: usize,
    pub target_fps: f32,
    pub default_fake_frame: FakeFrameMode,
    pub zero_copy_uma: bool,
    pub recommended_view_distance: u32,
}

pub fn build_gpu_profile(id: GpuProfileId) -> GpuSiliconProfile {
    match id {
        GpuProfileId::Gtx745 => GpuSiliconProfile {
            id,
            name: id.label(),
            short_name: id.short_label(),
            gpu_score: 160,
            base_render_scale: 0.82,
            min_render_scale: 0.70,
            shadow_map_size: 1024,
            vram_budget_mb: 1536,
            lod_start_chunks: 8,
            max_chunk_uploads_per_frame: 4,
            min_chunk_uploads_per_frame: 2,
            target_fps: 60.0,
            default_fake_frame: FakeFrameMode::Auto,
            zero_copy_uma: false,
            recommended_view_distance: 10,
        },
        GpuProfileId::Gtx1050 => GpuSiliconProfile {
            id,
            name: id.label(),
            short_name: id.short_label(),
            gpu_score: 240,
            base_render_scale: 0.85,
            min_render_scale: 0.70,
            shadow_map_size: 1024,
            vram_budget_mb: 2048,
            lod_start_chunks: 10,
            max_chunk_uploads_per_frame: 6,
            min_chunk_uploads_per_frame: 3,
            target_fps: 60.0,
            default_fake_frame: FakeFrameMode::Auto,
            zero_copy_uma: false,
            recommended_view_distance: 10,
        },
        GpuProfileId::Gtx1060Or1650 => GpuSiliconProfile {
            id,
            name: id.label(),
            short_name: id.short_label(),
            gpu_score: 330,
            base_render_scale: 0.90,
            min_render_scale: 0.70,
            shadow_map_size: 1536,
            vram_budget_mb: 3072,
            lod_start_chunks: 12,
            max_chunk_uploads_per_frame: 8,
            min_chunk_uploads_per_frame: 4,
            target_fps: 60.0,
            default_fake_frame: FakeFrameMode::Auto,
            zero_copy_uma: false,
            recommended_view_distance: 12,
        },
        GpuProfileId::Gtx1660 => GpuSiliconProfile {
            id,
            name: id.label(),
            short_name: id.short_label(),
            gpu_score: 410,
            base_render_scale: 0.95,
            min_render_scale: 0.75,
            shadow_map_size: 1536,
            vram_budget_mb: 4096,
            lod_start_chunks: 14,
            max_chunk_uploads_per_frame: 12,
            min_chunk_uploads_per_frame: 4,
            target_fps: 60.0,
            default_fake_frame: FakeFrameMode::Auto,
            zero_copy_uma: false,
            recommended_view_distance: 14,
        },
        GpuProfileId::Rx560Or580 => GpuSiliconProfile {
            id,
            name: id.label(),
            short_name: id.short_label(),
            gpu_score: 310,
            base_render_scale: 0.88,
            min_render_scale: 0.70,
            shadow_map_size: 1536,
            vram_budget_mb: 3072,
            lod_start_chunks: 12,
            max_chunk_uploads_per_frame: 8,
            min_chunk_uploads_per_frame: 4,
            target_fps: 60.0,
            default_fake_frame: FakeFrameMode::Auto,
            zero_copy_uma: false,
            recommended_view_distance: 12,
        },
        GpuProfileId::Rtx2060Or3050 => GpuSiliconProfile {
            id,
            name: id.label(),
            short_name: id.short_label(),
            gpu_score: 520,
            base_render_scale: 1.00,
            min_render_scale: 0.75,
            shadow_map_size: 2048,
            vram_budget_mb: 5120,
            lod_start_chunks: 16,
            max_chunk_uploads_per_frame: 16,
            min_chunk_uploads_per_frame: 6,
            target_fps: 60.0,
            default_fake_frame: FakeFrameMode::Auto,
            zero_copy_uma: false,
            recommended_view_distance: 16,
        },
        GpuProfileId::Rtx3060 => GpuSiliconProfile {
            id,
            name: id.label(),
            short_name: id.short_label(),
            gpu_score: 620,
            base_render_scale: 1.00,
            min_render_scale: 0.80,
            shadow_map_size: 2048,
            vram_budget_mb: 6144,
            lod_start_chunks: 18,
            max_chunk_uploads_per_frame: 20,
            min_chunk_uploads_per_frame: 8,
            target_fps: 120.0,
            default_fake_frame: FakeFrameMode::Off,
            zero_copy_uma: false,
            recommended_view_distance: 16,
        },
        GpuProfileId::Rtx4060 => GpuSiliconProfile {
            id,
            name: id.label(),
            short_name: id.short_label(),
            gpu_score: 670,
            base_render_scale: 1.00,
            min_render_scale: 0.85,
            shadow_map_size: 3072,
            vram_budget_mb: 6144,
            lod_start_chunks: 20,
            max_chunk_uploads_per_frame: 24,
            min_chunk_uploads_per_frame: 8,
            target_fps: 120.0,
            default_fake_frame: FakeFrameMode::Off,
            zero_copy_uma: false,
            recommended_view_distance: 18,
        },
        GpuProfileId::Rtx5060 => GpuSiliconProfile {
            id,
            name: id.label(),
            short_name: id.short_label(),
            gpu_score: 720,
            base_render_scale: 1.00,
            min_render_scale: 0.85,
            shadow_map_size: 3072,
            vram_budget_mb: 8192,
            lod_start_chunks: 20,
            max_chunk_uploads_per_frame: 28,
            min_chunk_uploads_per_frame: 10,
            target_fps: 120.0,
            default_fake_frame: FakeFrameMode::Off,
            zero_copy_uma: false,
            recommended_view_distance: 20,
        },
        GpuProfileId::Rx6600Or7600Or9060 => GpuSiliconProfile {
            id,
            name: id.label(),
            short_name: id.short_label(),
            gpu_score: 640,
            base_render_scale: 1.00,
            min_render_scale: 0.80,
            shadow_map_size: 2048,
            vram_budget_mb: 6144,
            lod_start_chunks: 18,
            max_chunk_uploads_per_frame: 20,
            min_chunk_uploads_per_frame: 8,
            target_fps: 120.0,
            default_fake_frame: FakeFrameMode::Off,
            zero_copy_uma: false,
            recommended_view_distance: 16,
        },
        GpuProfileId::RtxHighEnd => GpuSiliconProfile {
            id,
            name: id.label(),
            short_name: id.short_label(),
            gpu_score: 880,
            base_render_scale: 1.10,
            min_render_scale: 0.90,
            shadow_map_size: 4096,
            vram_budget_mb: 10240,
            lod_start_chunks: 24,
            max_chunk_uploads_per_frame: 36,
            min_chunk_uploads_per_frame: 16,
            target_fps: 120.0,
            default_fake_frame: FakeFrameMode::Off,
            zero_copy_uma: false,
            recommended_view_distance: 24,
        },
        GpuProfileId::Rtx50HighEnd => GpuSiliconProfile {
            id,
            name: id.label(),
            short_name: id.short_label(),
            gpu_score: 960,
            base_render_scale: 1.25,
            min_render_scale: 0.95,
            shadow_map_size: 4096,
            vram_budget_mb: 14336,
            lod_start_chunks: 28,
            max_chunk_uploads_per_frame: 48,
            min_chunk_uploads_per_frame: 20,
            target_fps: 120.0,
            default_fake_frame: FakeFrameMode::Off,
            zero_copy_uma: false,
            recommended_view_distance: 24,
        },
        GpuProfileId::RxHighEnd => GpuSiliconProfile {
            id,
            name: id.label(),
            short_name: id.short_label(),
            gpu_score: 900,
            base_render_scale: 1.15,
            min_render_scale: 0.90,
            shadow_map_size: 4096,
            vram_budget_mb: 12288,
            lod_start_chunks: 24,
            max_chunk_uploads_per_frame: 40,
            min_chunk_uploads_per_frame: 16,
            target_fps: 120.0,
            default_fake_frame: FakeFrameMode::Off,
            zero_copy_uma: false,
            recommended_view_distance: 24,
        },
        GpuProfileId::AppleMGpu => GpuSiliconProfile {
            id,
            name: id.label(),
            short_name: id.short_label(),
            gpu_score: 820,
            base_render_scale: 1.00,
            min_render_scale: 0.85,
            shadow_map_size: 4096,
            vram_budget_mb: 6144,
            lod_start_chunks: 24,
            max_chunk_uploads_per_frame: 36,
            min_chunk_uploads_per_frame: 12,
            target_fps: 120.0,
            default_fake_frame: FakeFrameMode::Off,
            zero_copy_uma: true,
            recommended_view_distance: 24,
        },
        GpuProfileId::IntelIgpu => GpuSiliconProfile {
            id,
            name: id.label(),
            short_name: id.short_label(),
            gpu_score: 150,
            base_render_scale: 0.72,
            min_render_scale: 0.70,
            shadow_map_size: 1024,
            vram_budget_mb: 1024,
            lod_start_chunks: 8,
            max_chunk_uploads_per_frame: 4,
            min_chunk_uploads_per_frame: 2,
            target_fps: 60.0,
            default_fake_frame: FakeFrameMode::Auto,
            zero_copy_uma: true,
            recommended_view_distance: 8,
        },
        GpuProfileId::WebMetalWebGpu => GpuSiliconProfile {
            id,
            name: id.label(),
            short_name: id.short_label(),
            gpu_score: 520,
            base_render_scale: 1.00,
            min_render_scale: 0.75,
            shadow_map_size: 2048,
            vram_budget_mb: 2048,
            lod_start_chunks: 12,
            max_chunk_uploads_per_frame: 10,
            min_chunk_uploads_per_frame: 3,
            target_fps: 60.0,
            default_fake_frame: FakeFrameMode::Off,
            zero_copy_uma: true,
            recommended_view_distance: 12,
        },
        GpuProfileId::AmdIgpu | GpuProfileId::Auto => GpuSiliconProfile {
            id: GpuProfileId::AmdIgpu,
            name: GpuProfileId::AmdIgpu.label(),
            short_name: GpuProfileId::AmdIgpu.short_label(),
            gpu_score: 220,
            base_render_scale: 0.80,
            min_render_scale: 0.70,
            shadow_map_size: 1024,
            vram_budget_mb: 1536,
            lod_start_chunks: 8,
            max_chunk_uploads_per_frame: 5,
            min_chunk_uploads_per_frame: 2,
            target_fps: 60.0,
            default_fake_frame: FakeFrameMode::Auto,
            zero_copy_uma: true,
            recommended_view_distance: 8,
        },
    }
}

pub fn classify_gpu_from_info(
    name: &str,
    vendor: u32,
    device_type: wgpu::DeviceType,
    backend: wgpu::Backend,
) -> GpuSiliconProfile {
    let l = name.to_ascii_lowercase();

    if backend == wgpu::Backend::BrowserWebGpu
        || (cfg!(target_arch = "wasm32") && backend == wgpu::Backend::Gl)
    {
        return build_gpu_profile(GpuProfileId::WebMetalWebGpu);
    }

    // Apple Silicon Metal UMA
    if l.contains("apple") || (backend == wgpu::Backend::Metal && vendor == 0x106B) {
        return build_gpu_profile(GpuProfileId::AppleMGpu);
    }

    // NVIDIA GeForce / GTX / RTX tiers
    if l.contains("5090") || l.contains("5080") || l.contains("5070") {
        return build_gpu_profile(GpuProfileId::Rtx50HighEnd);
    }
    if l.contains("5060") || l.contains("5050") {
        return build_gpu_profile(GpuProfileId::Rtx5060);
    }
    if l.contains("4090")
        || l.contains("4080")
        || l.contains("4070")
        || l.contains("3090")
        || l.contains("3080")
        || l.contains("3070")
    {
        return build_gpu_profile(GpuProfileId::RtxHighEnd);
    }
    if l.contains("4060") || l.contains("4050") {
        return build_gpu_profile(GpuProfileId::Rtx4060);
    }
    if l.contains("3060") {
        return build_gpu_profile(GpuProfileId::Rtx3060);
    }
    if l.contains("2060") || l.contains("2070") || l.contains("2080") || l.contains("3050") {
        return build_gpu_profile(GpuProfileId::Rtx2060Or3050);
    }
    if l.contains("1660") || l.contains("1070") || l.contains("1080") {
        return build_gpu_profile(GpuProfileId::Gtx1660);
    }
    if l.contains("1650") || l.contains("1060") || l.contains("970") || l.contains("980") {
        return build_gpu_profile(GpuProfileId::Gtx1060Or1650);
    }
    if l.contains("1050") || l.contains("950") || l.contains("960") {
        return build_gpu_profile(GpuProfileId::Gtx1050);
    }
    if l.contains("745") || l.contains("750") || l.contains("730") || l.contains("710") {
        return build_gpu_profile(GpuProfileId::Gtx745);
    }

    // AMD Radeon discrete & iGPU tiers
    if l.contains("7900") || l.contains("9070") || l.contains("7800") {
        return build_gpu_profile(GpuProfileId::RxHighEnd);
    }
    if l.contains("6600")
        || l.contains("6700")
        || l.contains("7600")
        || l.contains("7700")
        || l.contains("9060")
    {
        return build_gpu_profile(GpuProfileId::Rx6600Or7600Or9060);
    }
    if l.contains("560") || l.contains("570") || l.contains("580") || l.contains("590") {
        return build_gpu_profile(GpuProfileId::Rx560Or580);
    }
    if l.contains("780m")
        || l.contains("890m")
        || l.contains("vega")
        || (vendor == 0x1002 && device_type == wgpu::DeviceType::IntegratedGpu)
    {
        return build_gpu_profile(GpuProfileId::AmdIgpu);
    }

    // Intel UHD / Iris Xe / Arc
    if l.contains("uhd")
        || l.contains("iris")
        || l.contains("arc")
        || l.contains("intel")
        || vendor == 0x8086
    {
        return build_gpu_profile(GpuProfileId::IntelIgpu);
    }

    // Fallback by device_type / vendor
    match device_type {
        wgpu::DeviceType::IntegratedGpu => build_gpu_profile(GpuProfileId::IntelIgpu),
        wgpu::DeviceType::DiscreteGpu => build_gpu_profile(GpuProfileId::Rtx2060Or3050),
        _ => build_gpu_profile(GpuProfileId::Gtx1050),
    }
}

pub fn classify_gpu(info: &wgpu::AdapterInfo) -> GpuSiliconProfile {
    classify_gpu_from_info(&info.name, info.vendor, info.device_type, info.backend)
}

pub fn profile_for_gpu_override(
    id: GpuProfileId,
    detected: &GpuSiliconProfile,
) -> GpuSiliconProfile {
    if id == GpuProfileId::Auto {
        detected.clone()
    } else {
        build_gpu_profile(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_all_target_gpu_tiers() {
        let gtx745 = classify_gpu_from_info(
            "NVIDIA GeForce GTX 745",
            0x10DE,
            wgpu::DeviceType::DiscreteGpu,
            wgpu::Backend::Vulkan,
        );
        assert_eq!(gtx745.id, GpuProfileId::Gtx745);
        assert!((gtx745.base_render_scale - 0.82).abs() < 0.001);
        assert_eq!(gtx745.shadow_map_size, 1024);
        assert_eq!(gtx745.vram_budget_mb, 1536);
        assert_eq!(gtx745.lod_start_chunks, 8);
        assert_eq!(gtx745.default_fake_frame, FakeFrameMode::Auto);

        let rtx4060 = classify_gpu_from_info(
            "NVIDIA GeForce RTX 4060",
            0x10DE,
            wgpu::DeviceType::DiscreteGpu,
            wgpu::Backend::Vulkan,
        );
        assert_eq!(rtx4060.id, GpuProfileId::Rtx4060);
        assert_eq!(rtx4060.default_fake_frame, FakeFrameMode::Off);
        assert_eq!(rtx4060.shadow_map_size, 3072);

        let rtx5090 = classify_gpu_from_info(
            "NVIDIA GeForce RTX 5090",
            0x10DE,
            wgpu::DeviceType::DiscreteGpu,
            wgpu::Backend::Dx12,
        );
        assert_eq!(rtx5090.id, GpuProfileId::Rtx50HighEnd);
        assert!(rtx5090.base_render_scale >= 1.2);
        assert_eq!(rtx5090.shadow_map_size, 4096);

        let rx9070 = classify_gpu_from_info(
            "AMD Radeon RX 9070 XT",
            0x1002,
            wgpu::DeviceType::DiscreteGpu,
            wgpu::Backend::Vulkan,
        );
        assert_eq!(rx9070.id, GpuProfileId::RxHighEnd);

        let apple_m = classify_gpu_from_info(
            "Apple M6 Max",
            0x106B,
            wgpu::DeviceType::IntegratedGpu,
            wgpu::Backend::Metal,
        );
        assert_eq!(apple_m.id, GpuProfileId::AppleMGpu);
        assert!(apple_m.zero_copy_uma);
        assert_eq!(apple_m.shadow_map_size, 4096);

        let intel_igpu = classify_gpu_from_info(
            "Intel(R) Iris(R) Xe Graphics",
            0x8086,
            wgpu::DeviceType::IntegratedGpu,
            wgpu::Backend::Vulkan,
        );
        assert_eq!(intel_igpu.id, GpuProfileId::IntelIgpu);
        assert!((intel_igpu.base_render_scale - 0.72).abs() < 0.001);

        let amd_igpu = classify_gpu_from_info(
            "AMD Radeon 780M Graphics",
            0x1002,
            wgpu::DeviceType::IntegratedGpu,
            wgpu::Backend::Vulkan,
        );
        assert_eq!(amd_igpu.id, GpuProfileId::AmdIgpu);
        assert!((amd_igpu.base_render_scale - 0.80).abs() < 0.001);

        let webgpu = classify_gpu_from_info(
            "WebGPU Adapter",
            0,
            wgpu::DeviceType::IntegratedGpu,
            wgpu::Backend::BrowserWebGpu,
        );
        assert_eq!(webgpu.id, GpuProfileId::WebMetalWebGpu);
        assert_eq!(webgpu.name, "Optimus Web Metal/WebGPU");
    }
}
