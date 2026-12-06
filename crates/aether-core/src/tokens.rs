use serde::{Deserialize, Serialize};
#[repr(C)]
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GlassParams { pub refraction: f32, pub opacity: f32, pub saturation: f32, pub dispersion: f32, pub highlight: f32, pub time: f32, pub resolution: [f32; 2], pub tint: [f32; 4] }
impl Default for GlassParams { fn default() -> Self { Self { refraction: 0.035, opacity: 0.86, saturation: 1.08, dispersion: 0.003, highlight: 0.22, time: 0.0, resolution: [960.0, 600.0], tint: [0.045,0.07,0.11,0.16] } } }
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum GlassPreset { CrystalClear, LiquidGlass, FrostedGlass, DarkObsidian, Graphite, Aurora, PearlWhite, MidnightBlue, Titanium, TransparentMinimal, CyberGlass, Custom }
