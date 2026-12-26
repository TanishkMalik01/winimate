use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to read config file {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("failed to write config file {path}: {source}")]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("invalid TOML config: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("failed to serialize TOML config: {0}")]
    Serialize(#[from] toml::ser::Error),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectStyle {
    Cloth,
    Swarm,
    #[default]
    Smoke,
    Burn,
}

impl EffectStyle {
    pub const ALL: [EffectStyle; 4] = [
        EffectStyle::Cloth,
        EffectStyle::Swarm,
        EffectStyle::Smoke,
        EffectStyle::Burn,
    ];

    pub const STABLE: [EffectStyle; 3] = [
        EffectStyle::Cloth,
        EffectStyle::Swarm,
        EffectStyle::Smoke,
    ];

    pub fn is_experimental(self) -> bool {
        matches!(self, EffectStyle::Burn)
    }

    pub fn label(self) -> &'static str {
        match self {
            EffectStyle::Cloth => "Cloth",
            EffectStyle::Swarm => "Swarm",
            EffectStyle::Smoke => "Smoke",
            EffectStyle::Burn => "Burn",
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            EffectStyle::Cloth => "Drape & flutter",
            EffectStyle::Swarm => "Creatures assemble",
            EffectStyle::Smoke => "Drifting wisps",
            EffectStyle::Burn => "Burns away (WIP)",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwarmSprite {
    #[default]
    Beetle,
    Moth,
    Swift,
}

impl SwarmSprite {
    pub const ALL: [SwarmSprite; 3] = [SwarmSprite::Beetle, SwarmSprite::Moth, SwarmSprite::Swift];

    pub fn id(self) -> f32 {
        match self {
            SwarmSprite::Beetle => 0.0,
            SwarmSprite::Moth => 1.0,
            SwarmSprite::Swift => 2.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SwarmSprite::Beetle => "Beetle",
            SwarmSprite::Moth => "Moth",
            SwarmSprite::Swift => "Swift",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BurnClosingStyle {
    #[default]
    Curl,
    Consume,
}

impl BurnClosingStyle {
    pub const ALL: [BurnClosingStyle; 2] = [BurnClosingStyle::Curl, BurnClosingStyle::Consume];

    pub fn label(self) -> &'static str {
        match self {
            BurnClosingStyle::Curl => "Curl",
            BurnClosingStyle::Consume => "Consume",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BurnDebrisDirection {
    #[default]
    Natural,
    Fall,
    Rise,
    Wind,
}

impl BurnDebrisDirection {
    pub const ALL: [BurnDebrisDirection; 4] = [
        BurnDebrisDirection::Natural,
        BurnDebrisDirection::Fall,
        BurnDebrisDirection::Rise,
        BurnDebrisDirection::Wind,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BurnDebrisDirection::Natural => "Natural",
            BurnDebrisDirection::Fall => "Fall",
            BurnDebrisDirection::Rise => "Rise",
            BurnDebrisDirection::Wind => "Wind",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct BurnConfig {
    pub open_duration_ms: u32,
    pub close_duration_ms: u32,
    pub closing_style: BurnClosingStyle,
    pub debris_direction: BurnDebrisDirection,
    pub variation: f32,
    pub ember_density: f32,
    pub fragment_density: f32,
    pub wind_strength: f32,
    pub gravity_strength: f32,
}

impl Default for BurnConfig {
    fn default() -> Self {
        Self {
            open_duration_ms: 750,
            close_duration_ms: 1050,
            closing_style: BurnClosingStyle::Curl,
            debris_direction: BurnDebrisDirection::Natural,
            variation: 0.85,
            ember_density: 0.65,
            fragment_density: 0.55,
            wind_strength: 100.0,
            gravity_strength: 300.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ClothConfig {
    pub open_duration_ms: u32,
    pub close_duration_ms: u32,
    pub strength: f32,
    pub flutter: f32,
    pub shading: f32,
    pub shine: f32,
    pub gravity: f32,
}

impl Default for ClothConfig {
    fn default() -> Self {
        Self {
            open_duration_ms: 950,
            close_duration_ms: 950,
            strength: 0.80,
            flutter: 0.78,
            shading: 0.82,
            shine: 0.25,
            gravity: 1.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SmokeConfig {
    pub open_duration_ms: u32,
    pub close_duration_ms: u32,
    pub strength: f32,
    pub turbulence: f32,
    pub trail: f32,
    pub density: f32,
    pub variation: f32,
}

impl Default for SmokeConfig {
    fn default() -> Self {
        Self {
            open_duration_ms: 1100,
            close_duration_ms: 1250,
            strength: 0.85,
            turbulence: 0.65,
            trail: 0.65,
            density: 1.0,
            variation: 0.5,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SwarmConfig {
    pub sprite: SwarmSprite,
    pub open_duration_ms: u32,
    pub close_duration_ms: u32,
    pub count: u32,
    pub speed: f32,
    pub stagger: f32,
    pub cohesion: f32,
    pub separation: f32,
    pub agility: f32,
    pub settling: f32,
    pub wander: f32,
    pub variation: f32,
}

impl Default for SwarmConfig {
    fn default() -> Self {
        Self {
            sprite: SwarmSprite::Beetle,
            open_duration_ms: 520,
            close_duration_ms: 520,
            count: 250,
            speed: 2600.0,
            stagger: 0.25,
            cohesion: 0.5,
            separation: 0.5,
            agility: 0.5,
            settling: 0.5,
            wander: 0.5,
            variation: 0.5,
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub show_experimental: bool,
    pub style: EffectStyle,
    pub enable_open: bool,
    pub enable_close: bool,
    pub enable_minimize: bool,
    pub enable_restore: bool,
    #[serde(default = "default_true")]
    pub enable_move: bool,
    /// Opt-in: temporarily apply WS_EX_LAYERED alpha=0 to non-elevated, non-layered
    /// target windows during open animations and restore on completion/shutdown.
    pub best_effort_hide_real_window: bool,
    pub skip_fullscreen_games: bool,
    pub fps_cap: u32,
    pub snapshot_cache_mb: u32,
    pub excluded_processes: Vec<String>,
    pub burn: BurnConfig,
    pub cloth: ClothConfig,
    pub smoke: SmokeConfig,
    pub swarm: SwarmConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            show_experimental: false,
            style: EffectStyle::Smoke,
            enable_open: true,
            enable_close: true,
            enable_minimize: true,
            enable_restore: true,
            enable_move: true,
            best_effort_hide_real_window: false,
            skip_fullscreen_games: true,
            fps_cap: 144,
            snapshot_cache_mb: 128,
            excluded_processes: vec![
                "winimate.exe".to_string(),
                "obs64.exe".to_string(),
                "taskmgr.exe".to_string(),
                "dwm.exe".to_string(),
            ],
            burn: BurnConfig::default(),
            cloth: ClothConfig::default(),
            smoke: SmokeConfig::default(),
            swarm: SwarmConfig::default(),
        }
    }
}

impl Config {
    /// Default config path: `%APPDATA%\winimate\config.toml` on Windows,
    /// `$XDG_CONFIG_HOME/winimate/config.toml` on Linux.
    pub fn default_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("winimate")
            .join("config.toml")
    }

    pub fn effective_style(&self) -> EffectStyle {
        if !self.show_experimental && self.style.is_experimental() {
            EffectStyle::Smoke
        } else {
            self.style
        }
    }

    pub fn sanitized(mut self) -> Self {
        if !self.show_experimental && self.style.is_experimental() {
            self.style = EffectStyle::Smoke;
        }
        self.fps_cap = self.fps_cap.clamp(30, 240);
        self.snapshot_cache_mb = self.snapshot_cache_mb.clamp(16, 1024);

        self.burn.open_duration_ms = self.burn.open_duration_ms.clamp(150, 3000);
        self.burn.close_duration_ms = self.burn.close_duration_ms.clamp(150, 3000);
        self.burn.variation = self.burn.variation.clamp(0.0, 1.0);
        self.burn.ember_density = self.burn.ember_density.clamp(0.0, 1.0);
        self.burn.fragment_density = self.burn.fragment_density.clamp(0.0, 1.0);
        self.burn.wind_strength = self.burn.wind_strength.clamp(0.0, 1000.0);
        self.burn.gravity_strength = self.burn.gravity_strength.clamp(0.0, 1800.0);

        self.cloth.open_duration_ms = self.cloth.open_duration_ms.clamp(150, 3000);
        self.cloth.close_duration_ms = self.cloth.close_duration_ms.clamp(150, 3000);
        self.cloth.strength = self.cloth.strength.clamp(0.0, 1.5);
        self.cloth.flutter = self.cloth.flutter.clamp(0.0, 1.0);
        self.cloth.shading = self.cloth.shading.clamp(0.0, 1.0);
        self.cloth.shine = self.cloth.shine.clamp(0.0, 1.0);
        self.cloth.gravity = self.cloth.gravity.clamp(0.0, 3.0);

        self.smoke.open_duration_ms = self.smoke.open_duration_ms.clamp(150, 3000);
        self.smoke.close_duration_ms = self.smoke.close_duration_ms.clamp(150, 3000);
        self.smoke.strength = self.smoke.strength.clamp(0.0, 1.5);
        self.smoke.turbulence = self.smoke.turbulence.clamp(0.0, 1.0);
        self.smoke.trail = self.smoke.trail.clamp(0.0, 1.0);
        self.smoke.density = self.smoke.density.clamp(0.25, 2.0);
        self.smoke.variation = self.smoke.variation.clamp(0.0, 1.0);

        self.swarm.open_duration_ms = self.swarm.open_duration_ms.clamp(150, 3000);
        self.swarm.close_duration_ms = self.swarm.close_duration_ms.clamp(150, 3000);
        self.swarm.count = self.swarm.count.clamp(12, 400);
        self.swarm.speed = self.swarm.speed.clamp(100.0, 6000.0);
        self.swarm.stagger = self.swarm.stagger.clamp(0.0, 0.85);
        self.swarm.cohesion = self.swarm.cohesion.clamp(0.0, 1.0);
        self.swarm.separation = self.swarm.separation.clamp(0.0, 1.0);
        self.swarm.agility = self.swarm.agility.clamp(0.0, 1.0);
        self.swarm.settling = self.swarm.settling.clamp(0.0, 1.0);
        self.swarm.wander = self.swarm.wander.clamp(0.0, 1.0);
        self.swarm.variation = self.swarm.variation.clamp(0.0, 1.0);

        self.excluded_processes = self
            .excluded_processes
            .into_iter()
            .map(|p| p.trim().to_ascii_lowercase())
            .filter(|p| !p.is_empty())
            .collect();
        self
    }

    pub fn load_from_path(path: &Path) -> Result<Self, ConfigError> {
        let raw = fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        let parsed: Self = toml::from_str(&raw)?;
        Ok(parsed.sanitized())
    }

    pub fn load_or_default(path: &Path) -> Self {
        match Self::load_from_path(path) {
            Ok(cfg) => cfg,
            Err(ConfigError::Read { source, .. })
                if source.kind() == std::io::ErrorKind::NotFound =>
            {
                Self::default()
            }
            Err(err) => {
                log::warn!("Using default config after load error: {err}");
                Self::default()
            }
        }
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), ConfigError> {
        let sanitized = self.clone().sanitized();
        let body = toml::to_string_pretty(&sanitized)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|source| ConfigError::Write {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let tmp_path = path.with_extension("toml.tmp");
        {
            let mut file = fs::File::create(&tmp_path).map_err(|source| ConfigError::Write {
                path: tmp_path.clone(),
                source,
            })?;
            file.write_all(body.as_bytes())
                .map_err(|source| ConfigError::Write {
                    path: tmp_path.clone(),
                    source,
                })?;
            file.sync_all().map_err(|source| ConfigError::Write {
                path: tmp_path.clone(),
                source,
            })?;
        }
        fs::rename(&tmp_path, path).map_err(|source| {
            let _ = fs::remove_file(&tmp_path);
            ConfigError::Write {
                path: path.to_path_buf(),
                source,
            }
        })?;
        Ok(())
    }

    pub fn file_mtime(path: &Path) -> Option<SystemTime> {
        fs::metadata(path).ok().and_then(|m| m.modified().ok())
    }

    pub fn is_excluded(&self, exe_name: &str) -> bool {
        let lower = exe_name.trim().to_ascii_lowercase();
        self.excluded_processes.iter().any(|entry| entry == &lower)
    }

    pub fn duration_for(&self, style: EffectStyle, closing: bool) -> f32 {
        let ms = match (style, closing) {
            (EffectStyle::Burn, false) => self.burn.open_duration_ms,
            (EffectStyle::Burn, true) => self.burn.close_duration_ms,
            (EffectStyle::Cloth, false) => self.cloth.open_duration_ms,
            (EffectStyle::Cloth, true) => self.cloth.close_duration_ms,
            (EffectStyle::Smoke, false) => self.smoke.open_duration_ms,
            (EffectStyle::Smoke, true) => self.smoke.close_duration_ms,
            (EffectStyle::Swarm, false) => self.swarm.open_duration_ms,
            (EffectStyle::Swarm, true) => self.swarm.close_duration_ms,
        };
        ms as f32 / 1000.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_sanitization() {
        let cfg = Config {
            show_experimental: false,
            style: EffectStyle::Burn,
            fps_cap: 999,
            snapshot_cache_mb: 1,
            excluded_processes: vec!["  OBS64.EXE ".into(), "".into()],
            ..Config::default()
        };
        let clean = cfg.sanitized();
        assert_eq!(clean.style, EffectStyle::Smoke);
        assert_eq!(clean.fps_cap, 240);
        assert_eq!(clean.snapshot_cache_mb, 16);
        assert!(clean.is_excluded("obs64.exe"));
        assert_eq!(clean.excluded_processes.len(), 1);

        let dir = std::env::temp_dir().join(format!("winimate-cfg-test-{}", std::process::id()));
        let path = dir.join("config.toml");
        clean.save_to_path(&path).unwrap();
        let reloaded = Config::load_from_path(&path).unwrap();
        assert_eq!(reloaded.style, clean.style);
        assert_eq!(reloaded.burn.close_duration_ms, clean.burn.close_duration_ms);
        assert_eq!(reloaded.excluded_processes, clean.excluded_processes);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn loads_v011_config_with_defaults() {
        let legacy = r#"
enabled = true
style = "cloth"
enable_open = true
enable_close = true
enable_minimize = true
enable_restore = true
best_effort_hide_real_window = false
skip_fullscreen_games = true
fps_cap = 120
snapshot_cache_mb = 64
excluded_processes = ["winimate.exe"]

[burn]
open_duration_ms = 750
close_duration_ms = 1050
variation = 0.85
ember_density = 0.75
wind_strength = 110.0
gravity_strength = 300.0

[smoke]
open_duration_ms = 700
close_duration_ms = 850
strength = 0.85
turbulence = 0.65
density = 1.0
"#;
        let parsed: Config = toml::from_str(legacy).unwrap();
        let clean = parsed.sanitized();
        assert!(!clean.show_experimental);
        assert_eq!(clean.style, EffectStyle::Cloth);
        assert_eq!(clean.smoke.trail, 0.65);
        assert_eq!(clean.burn.closing_style, BurnClosingStyle::Curl);
        assert_eq!(clean.burn.debris_direction, BurnDebrisDirection::Natural);
        assert_eq!(clean.swarm.agility, 0.5);
    }
}
