use serde::{Deserialize, Serialize};

/// Constant-buffer layout shared with assets/shaders/glass.hlsl. 64 bytes,
/// 16-byte aligned as HLSL packing requires. Keep field order in sync.
#[repr(C)]
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GlassParams {
    pub refraction: f32,
    pub opacity: f32,
    pub saturation: f32,
    pub dispersion: f32,
    pub highlight: f32,
    pub time: f32,
    pub resolution: [f32; 2],
    pub tint: [f32; 4],
    /// 0 = fully dismissed, 1 = fully revealed. Driven by a spring in the shell.
    pub reveal: f32,
    pub blur: f32,
    pub _pad: [f32; 2],
}

impl Default for GlassParams {
    fn default() -> Self {
        Self {
            refraction: 0.035,
            opacity: 0.86,
            saturation: 1.08,
            dispersion: 0.003,
            highlight: 0.22,
            time: 0.0,
            resolution: [960.0, 600.0],
            tint: [0.045, 0.07, 0.11, 0.16],
            reveal: 1.0,
            blur: 0.0,
            _pad: [0.0; 2],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GlassPreset {
    CrystalClear,
    LiquidGlass,
    FrostedGlass,
    DarkObsidian,
    Graphite,
    Aurora,
    PearlWhite,
    MidnightBlue,
    Titanium,
    TransparentMinimal,
    CyberGlass,
    Custom,
}

impl GlassPreset {
    /// All presets in menu order (spec section 4).
    pub const ALL: [GlassPreset; 12] = [
        GlassPreset::CrystalClear,
        GlassPreset::LiquidGlass,
        GlassPreset::FrostedGlass,
        GlassPreset::DarkObsidian,
        GlassPreset::Graphite,
        GlassPreset::Aurora,
        GlassPreset::PearlWhite,
        GlassPreset::MidnightBlue,
        GlassPreset::Titanium,
        GlassPreset::TransparentMinimal,
        GlassPreset::CyberGlass,
        GlassPreset::Custom,
    ];

    pub fn name(self) -> &'static str {
        match self {
            GlassPreset::CrystalClear => "Crystal Clear",
            GlassPreset::LiquidGlass => "Liquid Glass",
            GlassPreset::FrostedGlass => "Frosted Glass",
            GlassPreset::DarkObsidian => "Dark Obsidian",
            GlassPreset::Graphite => "Graphite",
            GlassPreset::Aurora => "Aurora",
            GlassPreset::PearlWhite => "Pearl White",
            GlassPreset::MidnightBlue => "Midnight Blue",
            GlassPreset::Titanium => "Titanium",
            GlassPreset::TransparentMinimal => "Transparent Minimal",
            GlassPreset::CyberGlass => "Cyber Glass",
            GlassPreset::Custom => "Custom",
        }
    }

    pub fn next(self) -> GlassPreset {
        let i = Self::ALL.iter().position(|p| *p == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    pub fn previous(self) -> GlassPreset {
        let i = Self::ALL.iter().position(|p| *p == self).unwrap_or(0);
        Self::ALL[(i + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

/// Critically damped spring used for reveal, hover and morph animations.
/// Frame-rate independent: pass the real elapsed seconds each step.
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    /// Angular frequency in rad/s; higher is snappier.
    pub omega: f32,
}

impl Spring {
    pub fn new(value: f32, omega: f32) -> Self {
        Self { value, velocity: 0.0, target: value, omega }
    }

    pub fn step(&mut self, dt: f32) -> f32 {
        let dt = dt.clamp(0.0, 0.05);
        let x = self.value - self.target;
        let k = self.omega;
        let e = (-k * dt).exp();
        let c1 = x;
        let c2 = self.velocity + k * x;
        self.value = self.target + (c1 + c2 * dt) * e;
        self.velocity = (self.velocity - k * c2 * dt) * e;
        self.value
    }

    pub fn settled(&self) -> bool {
        (self.value - self.target).abs() < 0.002 && self.velocity.abs() < 0.01
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_are_64_bytes_for_hlsl_packing() {
        assert_eq!(std::mem::size_of::<GlassParams>(), 64);
    }

    #[test]
    fn preset_cycle_covers_all_twelve() {
        let mut p = GlassPreset::LiquidGlass;
        let mut seen = std::collections::HashSet::new();
        for _ in 0..12 {
            seen.insert(p.name());
            p = p.next();
        }
        assert_eq!(seen.len(), 12);
        assert_eq!(p, GlassPreset::LiquidGlass);
        assert_eq!(GlassPreset::CrystalClear.previous(), GlassPreset::Custom);
    }

    #[test]
    fn spring_converges_without_overshoot() {
        let mut s = Spring::new(0.0, 18.0);
        s.target = 1.0;
        let mut max = 0.0f32;
        for _ in 0..240 {
            max = max.max(s.step(1.0 / 60.0));
        }
        assert!(s.settled(), "value={} vel={}", s.value, s.velocity);
        assert!(max <= 1.0 + 1e-4);
    }
}
