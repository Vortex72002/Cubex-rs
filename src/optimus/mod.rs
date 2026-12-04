pub mod cpu;
pub mod gpu;

use glam::IVec3;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

use crate::render::mesher::ChunkMeshData;
use crate::world::DimensionId;

pub use self::cpu::{
    classify_cpu, detect_host_cpu, profile_for_cpu_override, CpuHardwareInfo, CpuProfileId,
    CpuSiliconProfile,
};
pub use self::gpu::{
    build_gpu_profile, classify_gpu, classify_gpu_from_info, profile_for_gpu_override,
    FakeFrameMode, GpuProfileId, GpuSiliconProfile,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CpuAssistMode {
    #[default]
    Auto,
    ForceOn,
    Off,
}

impl CpuAssistMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::ForceOn => "on",
            Self::Off => "off",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::ForceOn => "ON",
            Self::Off => "OFF",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "on" | "force_on" | "true" => Self::ForceOn,
            "off" | "false" => Self::Off,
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OptimusFrameConfig {
    pub render_scale: f32,
    pub shadow_map_size: u32,
    pub cpu_assist_active: bool,
    pub fake_frame_active: bool,
    pub lod_start_chunks: u32,
    pub vram_budget_bytes: usize,
}

impl Default for OptimusFrameConfig {
    fn default() -> Self {
        Self {
            render_scale: 1.0,
            shadow_map_size: 2048,
            cpu_assist_active: false,
            fake_frame_active: false,
            lod_start_chunks: 16,
            vram_budget_bytes: 2 * 1024 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FrameTimeGovernor {
    pub ema_frame_ms: f32,
    pub target_frame_ms: f32,
    pub window_accum_secs: f32,
    pub base_render_scale: f32,
    pub min_render_scale: f32,
    pub current_render_scale: f32,
    pub max_uploads: usize,
    pub min_uploads: usize,
    pub current_max_uploads: usize,
    consecutive_fast_windows: u8,
}

impl FrameTimeGovernor {
    pub fn from_gpu(gpu: &GpuSiliconProfile) -> Self {
        let target_fps = gpu.target_fps.max(30.0);
        let min_scale = gpu.min_render_scale.clamp(0.70, gpu.base_render_scale.max(0.70));
        Self {
            ema_frame_ms: 1000.0 / target_fps,
            target_frame_ms: 1000.0 / target_fps,
            window_accum_secs: 0.0,
            base_render_scale: gpu.base_render_scale.clamp(0.70, 1.25),
            min_render_scale: min_scale,
            current_render_scale: gpu.base_render_scale.clamp(0.70, 1.25),
            max_uploads: gpu.max_chunk_uploads_per_frame.max(2),
            min_uploads: gpu.min_chunk_uploads_per_frame.clamp(1, gpu.max_chunk_uploads_per_frame.max(2)),
            current_max_uploads: gpu.max_chunk_uploads_per_frame.max(2),
            consecutive_fast_windows: 0,
        }
    }

    pub fn reconfigure(&mut self, gpu: &GpuSiliconProfile) {
        let target_fps = gpu.target_fps.max(30.0);
        self.target_frame_ms = 1000.0 / target_fps;
        self.base_render_scale = gpu.base_render_scale.clamp(0.70, 1.25);
        self.min_render_scale = gpu.min_render_scale.clamp(0.70, self.base_render_scale.max(0.70));
        self.current_render_scale = self.base_render_scale;
        self.max_uploads = gpu.max_chunk_uploads_per_frame.max(2);
        self.min_uploads = gpu.min_chunk_uploads_per_frame.clamp(1, self.max_uploads);
        self.current_max_uploads = self.max_uploads;
        self.window_accum_secs = 0.0;
        self.consecutive_fast_windows = 0;
    }

    pub fn record_frame(&mut self, real_dt_secs: f32) {
        let dt_clamped = real_dt_secs.clamp(0.001, 0.25);
        let frame_ms = dt_clamped * 1000.0;
        self.ema_frame_ms = self.ema_frame_ms * 0.88 + frame_ms * 0.12;
        self.window_accum_secs += dt_clamped;

        while self.window_accum_secs >= 0.5 {
            self.window_accum_secs -= 0.5;
            if self.ema_frame_ms > self.target_frame_ms * 1.12 {
                self.consecutive_fast_windows = 0;
                let stepped = ((self.current_render_scale - 0.05) * 100.0).round() / 100.0;
                self.current_render_scale = stepped.max(self.min_render_scale.max(0.70));
                if self.current_max_uploads > self.min_uploads {
                    let drop = ((self.max_uploads - self.min_uploads) / 2).max(1);
                    self.current_max_uploads =
                        self.current_max_uploads.saturating_sub(drop).max(self.min_uploads);
                }
            } else if self.ema_frame_ms < self.target_frame_ms * 0.85 {
                self.consecutive_fast_windows = self.consecutive_fast_windows.saturating_add(1);
                if self.consecutive_fast_windows >= 2 {
                    let stepped = ((self.current_render_scale + 0.05) * 100.0).round() / 100.0;
                    self.current_render_scale = stepped.min(self.base_render_scale);
                    if self.current_max_uploads < self.max_uploads {
                        self.current_max_uploads = (self.current_max_uploads + 2).min(self.max_uploads);
                    }
                }
            } else {
                self.consecutive_fast_windows = 0;
            }
        }
    }
}

/// System RAM cache of pre-meshed `ChunkMeshData` spilled over from GPU VRAM.
pub struct ChunkRamCache {
    capacity_bytes: usize,
    used_bytes: usize,
    entries: HashMap<(DimensionId, IVec3), (ChunkMeshData, usize)>,
    order: VecDeque<(DimensionId, IVec3)>,
}

impl ChunkRamCache {
    pub fn new(capacity_mb: usize) -> Self {
        Self {
            capacity_bytes: capacity_mb.max(128) * 1024 * 1024,
            used_bytes: 0,
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn set_capacity_mb(&mut self, capacity_mb: usize) {
        self.capacity_bytes = capacity_mb.max(128) * 1024 * 1024;
        self.evict_to_budget();
    }

    pub fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.used_bytes = 0;
    }

    pub fn invalidate(&mut self, dim: DimensionId, pos: IVec3) {
        let _ = self.take(dim, pos);
    }

    fn estimate_bytes(mesh: &ChunkMeshData) -> usize {
        (mesh.opaque_verts.len() + mesh.trans_verts.len())
            * std::mem::size_of::<crate::render::mesher::VoxelVertex>()
            + (mesh.opaque_indices.len() + mesh.trans_indices.len()) * std::mem::size_of::<u32>()
            + 64
    }

    pub fn insert(&mut self, dim: DimensionId, mesh: ChunkMeshData) {
        let key = (dim, mesh.chunk_pos);
        let bytes = Self::estimate_bytes(&mesh);
        if bytes >= self.capacity_bytes {
            return;
        }
        if let Some((_, old_bytes)) = self.entries.remove(&key) {
            self.used_bytes = self.used_bytes.saturating_sub(old_bytes);
        }
        self.order.retain(|k| k != &key);
        self.order.push_back(key);
        self.entries.insert(key, (mesh, bytes));
        self.used_bytes += bytes;
        self.evict_to_budget();
    }

    pub fn take(&mut self, dim: DimensionId, pos: IVec3) -> Option<ChunkMeshData> {
        let key = (dim, pos);
        if let Some((mesh, bytes)) = self.entries.remove(&key) {
            self.used_bytes = self.used_bytes.saturating_sub(bytes);
            self.order.retain(|k| k != &key);
            Some(mesh)
        } else {
            None
        }
    }

    fn evict_to_budget(&mut self) {
        while self.used_bytes > self.capacity_bytes {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some((_, bytes)) = self.entries.remove(&oldest) {
                self.used_bytes = self.used_bytes.saturating_sub(bytes);
            }
        }
    }
}

/// CPU pre-pass occlusion check: returns `true` when all 6 adjacent chunk neighbors
/// exist and are completely filled with opaque blocks.
#[inline]
pub fn is_chunk_occluded_by_solid_neighbors<F>(
    chunk_pos: IVec3,
    cam_chunk: IVec3,
    mut is_neighbor_solid: F,
) -> bool
where
    F: FnMut(IVec3) -> bool,
{
    if (chunk_pos.x - cam_chunk.x).abs() <= 1
        && (chunk_pos.y - cam_chunk.y).abs() <= 1
        && (chunk_pos.z - cam_chunk.z).abs() <= 1
    {
        return false;
    }
    const DIRS: [IVec3; 6] = [
        IVec3::X,
        IVec3::NEG_X,
        IVec3::Y,
        IVec3::NEG_Y,
        IVec3::Z,
        IVec3::NEG_Z,
    ];
    DIRS.iter().all(|&d| is_neighbor_solid(chunk_pos + d))
}

pub struct OptimusEngine {
    pub cpu_hw: CpuHardwareInfo,
    pub detected_cpu: CpuSiliconProfile,
    pub detected_gpu: GpuSiliconProfile,
    pub cpu: CpuSiliconProfile,
    pub gpu: GpuSiliconProfile,
    pub governor: FrameTimeGovernor,
    pub cpu_profile_override: CpuProfileId,
    pub gpu_profile_override: GpuProfileId,
    pub cpu_assist_mode: CpuAssistMode,
    pub fake_frame_mode: FakeFrameMode,
    pub fake_frame_active_now: bool,
    pub real_fps: f32,
    pub ram_chunk_cache: ChunkRamCache,
}

impl OptimusEngine {
    pub fn initialize_host(
        cpu_hw: CpuHardwareInfo,
        cpu_override: CpuProfileId,
        gpu_override: GpuProfileId,
        cpu_assist_mode: CpuAssistMode,
        fake_frame_mode: FakeFrameMode,
    ) -> Self {
        let detected_cpu = classify_cpu(&cpu_hw);
        let cpu = profile_for_cpu_override(cpu_override, &cpu_hw);
        let detected_gpu = build_gpu_profile(GpuProfileId::Gtx1050);
        let gpu = profile_for_gpu_override(gpu_override, &detected_gpu);
        let governor = FrameTimeGovernor::from_gpu(&gpu);
        let ram_chunk_cache = ChunkRamCache::new(cpu.ram_chunk_cache_mb);
        Self {
            cpu_hw,
            detected_cpu,
            detected_gpu,
            cpu,
            gpu,
            governor,
            cpu_profile_override: cpu_override,
            gpu_profile_override: gpu_override,
            cpu_assist_mode,
            fake_frame_mode,
            fake_frame_active_now: false,
            real_fps: 60.0,
            ram_chunk_cache,
        }
    }

    pub fn set_adapter_info(&mut self, info: &wgpu::AdapterInfo) {
        self.detected_gpu = classify_gpu(info);
        self.gpu = profile_for_gpu_override(self.gpu_profile_override, &self.detected_gpu);
        self.governor.reconfigure(&self.gpu);
    }

    pub fn apply_overrides(
        &mut self,
        cpu_override: CpuProfileId,
        gpu_override: GpuProfileId,
        cpu_assist_mode: CpuAssistMode,
        fake_frame_mode: FakeFrameMode,
    ) {
        let gpu_changed = self.gpu_profile_override != gpu_override;
        let cpu_changed = self.cpu_profile_override != cpu_override;
        self.cpu_profile_override = cpu_override;
        self.gpu_profile_override = gpu_override;
        self.cpu_assist_mode = cpu_assist_mode;
        self.fake_frame_mode = fake_frame_mode;
        if cpu_changed {
            self.cpu = profile_for_cpu_override(cpu_override, &self.cpu_hw);
            self.ram_chunk_cache.set_capacity_mb(self.cpu.ram_chunk_cache_mb);
        }
        if gpu_changed {
            self.gpu = profile_for_gpu_override(gpu_override, &self.detected_gpu);
            self.governor.reconfigure(&self.gpu);
        }
    }

    pub fn cpu_assist_active(&self) -> bool {
        match self.cpu_assist_mode {
            CpuAssistMode::Auto => self.cpu.cpu_score > self.gpu.gpu_score,
            CpuAssistMode::ForceOn => true,
            CpuAssistMode::Off => false,
        }
    }

    pub fn update_frame(&mut self, real_dt_secs: f32) {
        let dt = real_dt_secs.clamp(0.001, 0.25);
        let inst_fps = 1.0 / dt;
        self.real_fps = self.real_fps * 0.88 + inst_fps * 0.12;
        self.governor.record_frame(dt);

        self.fake_frame_active_now = match self.fake_frame_mode {
            FakeFrameMode::Off => false,
            FakeFrameMode::ForceOn => true,
            FakeFrameMode::Auto => {
                if self.gpu.default_fake_frame == FakeFrameMode::Off
                    || self.gpu.gpu_score >= 500
                    || self.real_fps >= 58.0
                    || self.real_fps < 28.0
                {
                    false
                } else {
                    true
                }
            }
        };
    }

    pub fn current_render_scale(&self) -> f32 {
        self.governor.current_render_scale
    }

    pub fn current_max_uploads(&self) -> usize {
        self.governor.current_max_uploads
    }

    pub fn frame_config(&self) -> OptimusFrameConfig {
        OptimusFrameConfig {
            render_scale: self.governor.current_render_scale,
            shadow_map_size: self.gpu.shadow_map_size,
            cpu_assist_active: self.cpu_assist_active(),
            fake_frame_active: self.fake_frame_active_now,
            lod_start_chunks: self.gpu.lod_start_chunks,
            vram_budget_bytes: self.gpu.vram_budget_mb * 1024 * 1024,
        }
    }

    pub fn f3_telemetry_line(&self, shown_fps: f32) -> String {
        let scale_pct = (self.governor.current_render_scale * 100.0).round() as u32;
        let assist_str = if self.cpu_assist_active() { "ON" } else { "OFF" };
        let ff_state = if self.fake_frame_active_now { "ON" } else { "OFF" };
        format!(
            "Optimus: CPU {} ({}) + GPU {} | Scale {}% | CPU-Assist: {} | Fake Frame: {} ({} @ {:.0} FPS)",
            self.cpu.short_name,
            self.cpu_hw.short_model,
            self.gpu.short_name,
            scale_pct,
            assist_str,
            self.fake_frame_mode.short_label(),
            ff_state,
            shown_fps.max(1.0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i7_6700_plus_gtx_745_enables_cpu_assist_and_formats_f3() {
        let hw = CpuHardwareInfo {
            brand: "Intel(R) Core(TM) i7-6700 CPU @ 3.40GHz".into(),
            short_model: "i7-6700".into(),
            logical_cores: 8,
            physical_cores: 4,
            total_ram_bytes: 32 * 1024 * 1024 * 1024,
        };
        let mut opt = OptimusEngine::initialize_host(
            hw,
            CpuProfileId::Auto,
            GpuProfileId::Auto,
            CpuAssistMode::Auto,
            FakeFrameMode::Auto,
        );
        opt.detected_gpu = classify_gpu_from_info(
            "NVIDIA GeForce GTX 745",
            0x10DE,
            wgpu::DeviceType::DiscreteGpu,
            wgpu::Backend::Vulkan,
        );
        opt.gpu = opt.detected_gpu.clone();
        opt.governor.reconfigure(&opt.gpu);

        assert!(opt.cpu.cpu_score > opt.gpu.gpu_score);
        assert!(opt.cpu_assist_active());
        assert_eq!(opt.frame_config().shadow_map_size, 1024);
        assert!((opt.current_render_scale() - 0.82).abs() < 0.001);

        // At 45 real FPS -> Fake Frame Auto activates
        opt.real_fps = 45.0;
        for _ in 0..20 {
            opt.update_frame(1.0 / 45.0);
        }
        assert!(opt.fake_frame_active_now);

        // Above 75 real FPS -> Fake Frame Auto bypasses to protect input latency
        opt.real_fps = 95.0;
        for _ in 0..30 {
            opt.update_frame(1.0 / 95.0);
        }
        assert!(!opt.fake_frame_active_now);

        // At 60 real FPS (display refresh met) -> Auto disables Fake Frame
        opt.real_fps = 62.0;
        for _ in 0..30 {
            opt.update_frame(1.0 / 62.0);
        }
        assert!(!opt.fake_frame_active_now);

        // High-tier GPU (Apple Silicon / WebGPU Metal) -> Auto stays OFF even at 45 FPS
        let mut apple_opt = OptimusEngine::initialize_host(
            CpuHardwareInfo::default(),
            CpuProfileId::Auto,
            GpuProfileId::AppleMGpu,
            CpuAssistMode::Auto,
            FakeFrameMode::Auto,
        );
        apple_opt.real_fps = 45.0;
        for _ in 0..20 {
            apple_opt.update_frame(1.0 / 45.0);
        }
        assert!(!apple_opt.fake_frame_active_now);

        let mut webgpu_opt = OptimusEngine::initialize_host(
            CpuHardwareInfo::default(),
            CpuProfileId::Auto,
            GpuProfileId::WebMetalWebGpu,
            CpuAssistMode::Auto,
            FakeFrameMode::Auto,
        );
        webgpu_opt.real_fps = 45.0;
        for _ in 0..20 {
            webgpu_opt.update_frame(1.0 / 45.0);
        }
        assert!(!webgpu_opt.fake_frame_active_now);

        let line = opt.f3_telemetry_line(95.0);
        assert!(line.contains("i7-6700"));
        assert!(line.contains("GTX 745"));
        assert!(line.contains("CPU-Assist: ON"));
        assert!(line.contains("Fake Frame: Auto (OFF @ 95 FPS)"));
    }

    #[test]
    fn closed_loop_governor_steps_down_and_recovers() {
        let gtx745 = build_gpu_profile(GpuProfileId::Gtx745);
        let mut gov = FrameTimeGovernor::from_gpu(&gtx745);
        assert!((gov.current_render_scale - 0.82).abs() < 0.001);

        // Simulate heavy 28ms frames -> should drop down to 0.70 floor
        for _ in 0..60 {
            gov.record_frame(0.028);
        }
        assert!(gov.current_render_scale >= 0.70);
        assert!(gov.current_render_scale < 0.82);
        assert_eq!(gov.current_max_uploads, gtx745.min_chunk_uploads_per_frame);

        // Simulate fast 8ms frames (~2.5s) -> should step back up to 0.82 baseline
        for _ in 0..320 {
            gov.record_frame(0.008);
        }
        assert!((gov.current_render_scale - 0.82).abs() < 0.001);
        assert_eq!(gov.current_max_uploads, gtx745.max_chunk_uploads_per_frame);
    }

    #[test]
    fn fake_frame_auto_bypasses_below_30fps_and_cpu_occlusion_works() {
        let hw = CpuHardwareInfo::default();
        let mut opt = OptimusEngine::initialize_host(
            hw,
            CpuProfileId::CoreLegacy,
            GpuProfileId::Gtx745,
            CpuAssistMode::ForceOn,
            FakeFrameMode::Auto,
        );
        opt.real_fps = 20.0;
        for _ in 0..40 {
            opt.update_frame(1.0 / 20.0);
        }
        assert!(!opt.fake_frame_active_now);

        assert!(is_chunk_occluded_by_solid_neighbors(
            IVec3::new(4, 2, 4),
            IVec3::ZERO,
            |_| true,
        ));
        assert!(!is_chunk_occluded_by_solid_neighbors(
            IVec3::new(1, 0, 0),
            IVec3::ZERO,
            |_| true,
        ));

        let mut cache = ChunkRamCache::new(128);
        cache.insert(
            DimensionId::Overworld,
            ChunkMeshData {
                chunk_pos: IVec3::new(2, 1, 3),
                opaque_verts: Vec::new(),
                opaque_indices: Vec::new(),
                trans_verts: Vec::new(),
                trans_indices: Vec::new(),
                opaque_full_chunk: true,
            },
        );
        assert_eq!(cache.len(), 1);
        let popped = cache.take(DimensionId::Overworld, IVec3::new(2, 1, 3));
        assert!(popped.is_some());
        assert!(cache.is_empty());
    }
}
