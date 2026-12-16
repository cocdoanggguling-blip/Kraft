use crate::config::ModLoaderKind;
use crate::versions::VersionJson;
use crate::{KraftrError, LauncherPaths, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoaderVersionItem {
    pub version: String,
    pub stable: bool,
}

#[derive(Debug, Deserialize)]
struct FabricLoaderApiEntry {
    loader: FabricLoaderMeta,
}

#[derive(Debug, Deserialize)]
struct FabricLoaderMeta {
    version: String,
    stable: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct QuiltLoaderApiEntry {
    loader: QuiltLoaderMeta,
}

#[derive(Debug, Deserialize)]
struct QuiltLoaderMeta {
    version: String,
}

#[derive(Debug, Deserialize)]
struct ForgePromotionsSlim {
    promos: BTreeMap<String, String>,
}

pub async fn fetch_loader_versions(
    client: &reqwest::Client,
    loader: ModLoaderKind,
    mc_version: &str,
) -> Result<Vec<LoaderVersionItem>> {
    match loader {
        ModLoaderKind::Vanilla => Ok(vec![]),
        ModLoaderKind::Fabric => {
            let url = format!("https://meta.fabricmc.net/v2/versions/loader/{mc_version}");
            let entries: Vec<FabricLoaderApiEntry> = client.get(&url).send().await?.json().await?;
            Ok(entries
                .into_iter()
                .map(|e| LoaderVersionItem {
                    version: e.loader.version,
                    stable: e.loader.stable.unwrap_or(true),
                })
                .collect())
        }
        ModLoaderKind::Quilt => {
            let url = format!("https://meta.quiltmc.org/v3/versions/loader/{mc_version}");
            let entries: Vec<QuiltLoaderApiEntry> = client.get(&url).send().await?.json().await?;
            Ok(entries
                .into_iter()
                .map(|e| LoaderVersionItem {
                    stable: !e.loader.version.contains("beta"),
                    version: e.loader.version,
                })
                .collect())
        }
        ModLoaderKind::Forge => {
            let url = "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
            let promos: ForgePromotionsSlim = client.get(url).send().await?.json().await?;
            let mut items = Vec::new();
            for suffix in ["recommended", "latest"] {
                let key = format!("{mc_version}-{suffix}");
                if let Some(ver) = promos.promos.get(&key) {
                    if !items.iter().any(|i: &LoaderVersionItem| &i.version == ver) {
                        items.push(LoaderVersionItem {
                            version: ver.clone(),
                            stable: suffix == "recommended",
                        });
                    }
                }
            }
            Ok(items)
        }
        ModLoaderKind::NeoForge => {
            let url = "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";
            #[derive(Deserialize)]
            struct MavenVersions {
                versions: Vec<String>,
            }
            let data: MavenVersions = client.get(url).send().await?.json().await?;
            // NeoForge version prefix matches MC minor.patch (e.g. 1.21.1 -> 21.1.x)
            let mc_parts: Vec<&str> = mc_version.split('.').collect();
            let prefix = if mc_parts.len() >= 2 {
                format!("{}.{}.", mc_parts[1], mc_parts.get(2).copied().unwrap_or("0"))
            } else {
                String::new()
            };
            let mut filtered: Vec<LoaderVersionItem> = data
                .versions
                .into_iter()
                .rev()
                .filter(|v| prefix.is_empty() || v.starts_with(&prefix))
                .take(25)
                .map(|v| LoaderVersionItem {
                    stable: !v.contains("beta") && !v.contains("alpha"),
                    version: v,
                })
                .collect();
            if filtered.is_empty() {
                filtered.push(LoaderVersionItem {
                    version: "latest".to_string(),
                    stable: true,
                });
            }
            Ok(filtered)
        }
    }
}

/// Installs Fabric or Quilt profile JSON directly from Meta API, or extracts Forge/NeoForge
/// `version.json` from its installer JAR into `versions/<id>/<id>.json`.
pub async fn install_mod_loader_profile(
    client: &reqwest::Client,
    paths: &LauncherPaths,
    loader: ModLoaderKind,
    mc_version: &str,
    loader_version: &str,
) -> Result<String> {
    match loader {
        ModLoaderKind::Vanilla => Ok(mc_version.to_string()),
        ModLoaderKind::Fabric => {
            let url = format!(
                "https://meta.fabricmc.net/v2/versions/loader/{mc_version}/{loader_version}/profile/json"
            );
            let raw = client.get(&url).send().await?.text().await?;
            let parsed: VersionJson = serde_json::from_str(&raw)?;
            let dir = paths.version_dir(&parsed.id);
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join(format!("{}.json", parsed.id)), raw)?;
            Ok(parsed.id)
        }
        ModLoaderKind::Quilt => {
            let url = format!(
                "https://meta.quiltmc.org/v3/versions/loader/{mc_version}/{loader_version}/profile/json"
            );
            let raw = client.get(&url).send().await?.text().await?;
            let parsed: VersionJson = serde_json::from_str(&raw)?;
            let dir = paths.version_dir(&parsed.id);
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join(format!("{}.json", parsed.id)), raw)?;
            Ok(parsed.id)
        }
        ModLoaderKind::Forge | ModLoaderKind::NeoForge => {
            let (installer_url, version_id) = if loader == ModLoaderKind::Forge {
                let full = format!("{mc_version}-{loader_version}");
                (
                    format!(
                        "https://maven.minecraftforge.net/net/minecraftforge/forge/{full}/forge-{full}-installer.jar"
                    ),
                    format!("{mc_version}-forge-{loader_version}"),
                )
            } else {
                (
                    format!(
                        "https://maven.neoforged.net/releases/net/neoforged/neoforge/{loader_version}/neoforge-{loader_version}-installer.jar"
                    ),
                    format!("neoforge-{loader_version}"),
                )
            };

            let bytes = client.get(&installer_url).send().await?.bytes().await?;
            let installer_path = paths.cache_dir().join(format!("{version_id}-installer.jar"));
            std::fs::write(&installer_path, &bytes)?;

            let reader = std::io::Cursor::new(bytes);
            let mut archive = zip::ZipArchive::new(reader)?;
            let mut version_json_str = String::new();
            {
                let mut entry = archive.by_name("version.json").map_err(|_| {
                    KraftrError::InvalidPackage(format!(
                        "Forge/NeoForge installer for {version_id} missing version.json"
                    ))
                })?;
                use std::io::Read;
                entry.read_to_string(&mut version_json_str)?;
            }

            let parsed: VersionJson = serde_json::from_str(&version_json_str)?;
            let dir = paths.version_dir(&parsed.id);
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join(format!("{}.json", parsed.id)), version_json_str)?;
            Ok(parsed.id)
        }
    }
}
