//! Glass material presets mapping to GlassParams consumed by the renderer.
use aether_core::tokens::{GlassParams, GlassPreset};
pub fn params_for(preset: GlassPreset) -> GlassParams {
    let mut p = GlassParams::default();
    match preset {
        GlassPreset::CrystalClear => { p.opacity = 0.55; p.refraction = 0.05; }
        GlassPreset::LiquidGlass => {}
        GlassPreset::FrostedGlass => { p.opacity = 0.92; p.refraction = 0.015; p.saturation = 0.9; }
        GlassPreset::DarkObsidian => { p.opacity = 0.94; p.tint = [0.02,0.02,0.03,0.5]; }
        GlassPreset::Graphite => { p.opacity = 0.85; p.saturation = 0.85; }
        GlassPreset::Aurora => { p.dispersion = 0.01; p.highlight = 0.5; }
        GlassPreset::PearlWhite => { p.tint = [0.95,0.95,0.97,0.35]; }
        GlassPreset::MidnightBlue => { p.tint = [0.05,0.08,0.2,0.45]; }
        GlassPreset::Titanium => { p.saturation = 0.8; p.highlight = 0.35; }
        GlassPreset::TransparentMinimal => { p.opacity = 0.3; p.refraction = 0.01; }
        GlassPreset::CyberGlass => { p.dispersion = 0.02; p.highlight = 0.6; p.refraction = 0.08; }
        GlassPreset::Custom => {}
    }
    p
}
