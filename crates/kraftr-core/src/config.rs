use crate::renderer::RendererBackend;
use crate::{KraftrError, LauncherPaths, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ModLoaderKind {
    #[default]
    Vanilla,
    Fabric,
    Quilt,
    Forge,
    NeoForge,
}

impl ModLoaderKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Vanilla => "Vanilla",
            Self::Fabric => "Fabric",
            Self::Quilt => "Quilt",
            Self::Forge => "Forge",
            Self::NeoForge => "NeoForge",
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::Vanilla,
            Self::Fabric,
            Self::Quilt,
            Self::Forge,
            Self::NeoForge,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolutionConfig {
    /// Percentage scale relative to native Android Surface resolution (25..=100).
    pub scale_percent: u8,
    /// Optional explicit override width (0 = automatic from screen * scale_percent).
    pub custom_width: u32,
    /// Optional explicit override height (0 = automatic from screen * scale_percent).
    pub custom_height: u32,
}

impl Default for ResolutionConfig {
    fn default() -> Self {
        Self {
            scale_percent: 75,
            custom_width: 0,
            custom_height: 0,
        }
    }
}

impl ResolutionConfig {
    pub fn resolve(&self, screen_w: u32, screen_h: u32) -> (u32, u32) {
        if self.custom_width >= 320 && self.custom_height >= 240 {
            return (self.custom_width, self.custom_height);
        }
        let scale = (self.scale_percent.clamp(25, 100) as f32) / 100.0;
        let w = ((screen_w.max(640) as f32) * scale).round() as u32;
        let h = ((screen_h.max(480) as f32) * scale).round() as u32;
        (w.max(320), h.max(240))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameProfile {
    pub id: String,
    pub name: String,
    pub minecraft_version: String,
    pub resolved_version_id: String,
    pub loader: ModLoaderKind,
    pub loader_version: Option<String>,
    pub game_dir: String,
    pub ram_mb: u32,
    pub java_major_override: Option<u32>,
    pub java_args: String,
    pub renderer: RendererBackend,
    pub resolution: ResolutionConfig,
    pub touch_layout_id: String,
    pub created_at: DateTime<Utc>,
    pub last_played_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalSettings {
    pub offline_mode: bool,
    pub default_ram_mb: u32,
    pub default_renderer: RendererBackend,
    pub default_java_args: String,
    pub sustain_performance_mode: bool,
    pub ignore_notch: bool,
    pub max_concurrent_downloads: usize,
    pub show_snapshots: bool,
}

impl Default for GlobalSettings {
    fn default() -> Self {
        Self {
            offline_mode: true,
            default_ram_mb: 2048,
            default_renderer: RendererBackend::Gl4es,
            default_java_args: "-XX:+UseG1GC -XX:+UnlockExperimentalVMOptions -XX:G1NewSizePercent=20 -XX:G1ReservePercent=20 -XX:MaxGCPauseMillis=50".to_string(),
            sustain_performance_mode: true,
            ignore_notch: true,
            max_concurrent_downloads: 8,
            show_snapshots: false,
        }
    }
}

impl GlobalSettings {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProfileStore {
    pub active_profile_id: Option<String>,
    pub profiles: Vec<GameProfile>,
}

impl ProfileStore {
    pub fn load_or_seed(paths: &LauncherPaths, settings: &GlobalSettings) -> Result<Self> {
        let file = paths.profiles_file();
        if file.exists() {
            let store: Self = serde_json::from_str(&std::fs::read_to_string(&file)?)?;
            if !store.profiles.is_empty() {
                return Ok(store);
            }
        }
        let mut store = Self::default();
        store.create_profile(
            paths,
            "Survival 1.21.4",
            "1.21.4",
            ModLoaderKind::Fabric,
            Some("0.16.10".to_string()),
            settings,
        )?;
        store.save(&file)?;
        Ok(store)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn create_profile(
        &mut self,
        paths: &LauncherPaths,
        name: &str,
        mc_version: &str,
        loader: ModLoaderKind,
        loader_version: Option<String>,
        settings: &GlobalSettings,
    ) -> Result<GameProfile> {
        let id = Uuid::new_v4().to_string();
        let dir = paths.instance_dir(&id);
        std::fs::create_dir_all(dir.join("mods"))?;
        std::fs::create_dir_all(dir.join("resourcepacks"))?;
        std::fs::create_dir_all(dir.join("shaderpacks"))?;

        let resolved_version_id = match (&loader, &loader_version) {
            (ModLoaderKind::Vanilla, _) => mc_version.to_string(),
            (ModLoaderKind::Fabric, Some(lv)) => format!("fabric-loader-{lv}-{mc_version}"),
            (ModLoaderKind::Quilt, Some(lv)) => format!("quilt-loader-{lv}-{mc_version}"),
            (ModLoaderKind::Forge, Some(lv)) => format!("{mc_version}-forge-{lv}"),
            (ModLoaderKind::NeoForge, Some(lv)) => format!("neoforge-{lv}"),
            _ => mc_version.to_string(),
        };

        let profile = GameProfile {
            id: id.clone(),
            name: name.trim().to_string(),
            minecraft_version: mc_version.to_string(),
            resolved_version_id,
            loader,
            loader_version,
            game_dir: dir.to_string_lossy().to_string(),
            ram_mb: settings.default_ram_mb,
            java_major_override: None,
            java_args: settings.default_java_args.clone(),
            renderer: settings.default_renderer,
            resolution: ResolutionConfig::default(),
            touch_layout_id: "default".to_string(),
            created_at: Utc::now(),
            last_played_at: None,
        };

        self.active_profile_id = Some(id);
        self.profiles.push(profile.clone());
        Ok(profile)
    }

    pub fn active_profile(&self) -> Option<&GameProfile> {
        self.active_profile_id
            .as_ref()
            .and_then(|id| self.profiles.iter().find(|p| &p.id == id))
            .or_else(|| self.profiles.first())
    }

    pub fn active_profile_mut(&mut self) -> Option<&mut GameProfile> {
        let active_id = self.active_profile_id.clone();
        if let Some(id) = active_id {
            if let Some(pos) = self.profiles.iter().position(|p| p.id == id) {
                return self.profiles.get_mut(pos);
            }
        }
        self.profiles.first_mut()
    }

    pub fn delete_profile(&mut self, id: &str) -> Result<()> {
        let idx = self
            .profiles
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| KraftrError::ProfileNotFound(id.to_string()))?;
        self.profiles.remove(idx);
        if self.active_profile_id.as_deref() == Some(id) {
            self.active_profile_id = self.profiles.first().map(|p| p.id.clone());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolution_scales_correctly_and_respects_custom_override() {
        let r = ResolutionConfig::default();
        assert_eq!(r.resolve(2400, 1080), (1800, 810));
        let custom = ResolutionConfig {
            scale_percent: 50,
            custom_width: 1280,
            custom_height: 720,
        };
        assert_eq!(custom.resolve(2400, 1080), (1280, 720));
    }
}
