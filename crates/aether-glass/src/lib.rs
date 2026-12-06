//! Glass material presets mapping to GlassParams consumed by the renderer.
use aether_core::tokens::{GlassParams, GlassPreset};

pub fn params_for(preset: GlassPreset) -> GlassParams {
    let mut p = GlassParams::default();
    match preset {
        GlassPreset::CrystalClear => {
            p.opacity = 0.55;
            p.refraction = 0.05;
            p.highlight = 0.3;
        }
        GlassPreset::LiquidGlass => {}
        GlassPreset::FrostedGlass => {
            p.opacity = 0.92;
            p.refraction = 0.015;
            p.saturation = 0.9;
            p.blur = 1.0;
        }
        GlassPreset::DarkObsidian => {
            p.opacity = 0.94;
            p.tint = [0.02, 0.02, 0.03, 0.5];
            p.blur = 0.4;
        }
        GlassPreset::Graphite => {
            p.opacity = 0.85;
            p.saturation = 0.85;
            p.tint = [0.12, 0.12, 0.13, 0.3];
            p.blur = 0.5;
        }
        GlassPreset::Aurora => {
            p.dispersion = 0.01;
            p.highlight = 0.5;
            p.tint = [0.1, 0.3, 0.35, 0.18];
        }
        GlassPreset::PearlWhite => {
            p.tint = [0.95, 0.95, 0.97, 0.35];
            p.blur = 0.6;
        }
        GlassPreset::MidnightBlue => {
            p.tint = [0.05, 0.08, 0.2, 0.45];
            p.blur = 0.3;
        }
        GlassPreset::Titanium => {
            p.saturation = 0.8;
            p.highlight = 0.35;
            p.tint = [0.5, 0.52, 0.55, 0.25];
            p.blur = 0.5;
        }
        GlassPreset::TransparentMinimal => {
            p.opacity = 0.3;
            p.refraction = 0.01;
            p.highlight = 0.08;
        }
        GlassPreset::CyberGlass => {
            p.dispersion = 0.02;
            p.highlight = 0.6;
            p.refraction = 0.08;
            p.tint = [0.0, 0.25, 0.3, 0.2];
        }
        GlassPreset::Custom => {}
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_has_distinct_params_except_custom() {
        let liquid = params_for(GlassPreset::LiquidGlass);
        for preset in GlassPreset::ALL {
            if matches!(preset, GlassPreset::LiquidGlass | GlassPreset::Custom) {
                continue;
            }
            let p = params_for(preset);
            let same = p.opacity == liquid.opacity
                && p.refraction == liquid.refraction
                && p.tint == liquid.tint
                && p.blur == liquid.blur
                && p.highlight == liquid.highlight
                && p.saturation == liquid.saturation
                && p.dispersion == liquid.dispersion;
            assert!(!same, "{} is identical to Liquid Glass", preset.name());
        }
    }
}
