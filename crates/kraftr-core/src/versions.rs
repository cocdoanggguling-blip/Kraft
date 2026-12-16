use crate::{KraftrError, LauncherPaths, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

pub const MOJANG_MANIFEST_V2_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionManifestV2 {
    pub latest: LatestVersions,
    pub versions: Vec<ManifestVersionEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LatestVersions {
    pub release: String,
    pub snapshot: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestVersionEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: VersionKind,
    pub url: String,
    pub time: String,
    #[serde(rename = "releaseTime")]
    pub release_time: String,
    pub sha1: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VersionKind {
    Release,
    Snapshot,
    OldBeta,
    OldAlpha,
}

impl VersionKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Release => "Release",
            Self::Snapshot => "Snapshot",
            Self::OldBeta => "Old Beta",
            Self::OldAlpha => "Old Alpha",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionJson {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub main_class: Option<String>,
    pub inherits_from: Option<String>,
    pub minecraft_arguments: Option<String>,
    pub arguments: Option<VersionArguments>,
    pub asset_index: Option<AssetIndexRef>,
    pub assets: Option<String>,
    pub downloads: Option<VersionDownloads>,
    #[serde(default)]
    pub libraries: Vec<LibraryEntry>,
    pub java_version: Option<JavaVersionInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VersionArguments {
    #[serde(default)]
    pub game: Vec<serde_json::Value>,
    #[serde(default)]
    pub jvm: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetIndexRef {
    pub id: String,
    pub sha1: String,
    pub size: u64,
    pub total_size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionDownloads {
    pub client: Option<DownloadArtifact>,
    pub server: Option<DownloadArtifact>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadArtifact {
    pub path: Option<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryEntry {
    pub name: String,
    pub url: Option<String>,
    pub downloads: Option<LibraryDownloads>,
    #[serde(default)]
    pub rules: Vec<RuleEntry>,
    pub natives: Option<HashMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryDownloads {
    pub artifact: Option<DownloadArtifact>,
    pub classifiers: Option<HashMap<String, DownloadArtifact>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleEntry {
    pub action: String,
    pub os: Option<OsRule>,
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OsRule {
    pub name: Option<String>,
    pub arch: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaVersionInfo {
    pub component: String,
    pub major_version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetIndexJson {
    pub objects: HashMap<String, AssetObject>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetObject {
    pub hash: String,
    pub size: u64,
}

/// Converts a Maven coordinate (`group:artifact:version[:classifier]`) into a relative repository path.
pub fn maven_coordinate_to_path(coord: &str) -> Result<String> {
    let (base, ext) = match coord.split_once('@') {
        Some((b, e)) => (b, e),
        None => (coord, "jar"),
    };
    let parts: Vec<&str> = base.split(':').collect();
    if parts.len() < 3 || parts.len() > 4 {
        return Err(KraftrError::Other(format!(
            "Invalid Maven coordinate: {coord}"
        )));
    }
    let group_path = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let file_name = if parts.len() == 4 {
        format!("{artifact}-{version}-{}.{ext}", parts[3])
    } else {
        format!("{artifact}-{version}.{ext}")
    };
    Ok(format!("{group_path}/{artifact}/{version}/{file_name}"))
}

/// Evaluates Mojang library/argument rules in an Android Linux-ARM64/x86_64 execution context.
/// Note: PojavLauncher treats the JVM host OS as `linux` since Android runs Linux + OpenJDK.
pub fn evaluate_rules(rules: &[RuleEntry]) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in rules {
        let os_matches = match &rule.os {
            None => true,
            Some(os) => {
                let name_ok = os
                    .name
                    .as_deref()
                    .map(|n| n == "linux" || n == "android")
                    .unwrap_or(true);
                let arch_ok = os
                    .arch
                    .as_deref()
                    .map(|a| {
                        #[cfg(target_arch = "aarch64")]
                        {
                            a == "arm64" || a == "aarch64"
                        }
                        #[cfg(target_arch = "x86_64")]
                        {
                            a == "x86_64" || a == "amd64"
                        }
                        #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
                        {
                            a == "arm" || a == "arm32" || a == "x86"
                        }
                    })
                    .unwrap_or(true);
                name_ok && arch_ok
            }
        };

        // Ignore demo/quickPlay/custom_resolution optional feature gates unless explicitly enabled.
        let features_ok = rule
            .features
            .as_ref()
            .map(|f| f.values().all(|&v| !v))
            .unwrap_or(true);

        if os_matches && features_ok {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

/// Fetches Mojang's official `version_manifest_v2.json` and caches it locally for offline fallback.
pub async fn fetch_version_manifest(
    client: &reqwest::Client,
    paths: &LauncherPaths,
) -> Result<VersionManifestV2> {
    let cache_path = paths.cache_dir().join("version_manifest_v2.json");
    match client.get(MOJANG_MANIFEST_V2_URL).send().await {
        Ok(resp) if resp.status().is_success() => {
            let text = resp.text().await?;
            let manifest: VersionManifestV2 = serde_json::from_str(&text)?;
            let _ = std::fs::write(&cache_path, &text);
            Ok(manifest)
        }
        err => {
            if cache_path.exists() {
                let raw = std::fs::read_to_string(&cache_path)?;
                return Ok(serde_json::from_str(&raw)?);
            }
            match err {
                Ok(resp) => Err(KraftrError::Other(format!(
                    "Mojang manifest returned HTTP {}",
                    resp.status()
                ))),
                Err(e) => Err(KraftrError::Http(e)),
            }
        }
    }
}

pub async fn ensure_version_json(
    client: &reqwest::Client,
    paths: &LauncherPaths,
    version_id: &str,
    manifest: Option<&VersionManifestV2>,
) -> Result<VersionJson> {
    let vdir = paths.version_dir(version_id);
    let json_path = vdir.join(format!("{version_id}.json"));
    if json_path.exists() {
        let raw = std::fs::read_to_string(&json_path)?;
        return Ok(serde_json::from_str(&raw)?);
    }

    let entry = manifest
        .and_then(|m| m.versions.iter().find(|v| v.id == version_id))
        .ok_or_else(|| KraftrError::VersionNotFound(version_id.to_string()))?;

    let text = client.get(&entry.url).send().await?.text().await?;
    let parsed: VersionJson = serde_json::from_str(&text)?;
    std::fs::create_dir_all(&vdir)?;
    std::fs::write(&json_path, &text)?;
    Ok(parsed)
}

/// Resolves `inheritsFrom` chains (e.g., Fabric/Quilt/Forge profile -> Vanilla base version),
/// deduplicating libraries by `group:artifact`.
pub async fn resolve_effective_version(
    client: &reqwest::Client,
    paths: &LauncherPaths,
    version_id: &str,
    manifest: Option<&VersionManifestV2>,
) -> Result<VersionJson> {
    let child = ensure_version_json(client, paths, version_id, manifest).await?;
    let Some(parent_id) = child.inherits_from.clone() else {
        return Ok(child);
    };

    let parent = Box::pin(resolve_effective_version(
        client,
        paths,
        &parent_id,
        manifest,
    ))
    .await?;

    let mut seen_ga = HashSet::new();
    let mut merged_libs = Vec::new();

    for lib in child.libraries.iter().chain(parent.libraries.iter()) {
        let ga = lib
            .name
            .split(':')
            .take(2)
            .collect::<Vec<_>>()
            .join(":");
        if seen_ga.insert(ga) {
            merged_libs.push(lib.clone());
        }
    }

    let mut merged_args = parent.arguments.clone().unwrap_or_default();
    if let Some(c_args) = child.arguments {
        merged_args.game.extend(c_args.game);
        merged_args.jvm.extend(c_args.jvm);
    }

    Ok(VersionJson {
        id: child.id,
        kind: child.kind.or(parent.kind),
        main_class: child.main_class.or(parent.main_class),
        inherits_from: None,
        minecraft_arguments: child.minecraft_arguments.or(parent.minecraft_arguments),
        arguments: Some(merged_args),
        asset_index: child.asset_index.or(parent.asset_index),
        assets: child.assets.or(parent.assets),
        downloads: child.downloads.or(parent.downloads),
        libraries: merged_libs,
        java_version: child.java_version.or(parent.java_version),
    })
}

pub fn client_jar_path(paths: &LauncherPaths, effective: &VersionJson, mc_version: &str) -> PathBuf {
    let candidate = paths
        .version_dir(&effective.id)
        .join(format!("{}.jar", effective.id));
    if candidate.exists() {
        candidate
    } else {
        paths
            .version_dir(mc_version)
            .join(format!("{mc_version}.jar"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maven_coordinates_resolve_to_repo_paths() {
        assert_eq!(
            maven_coordinate_to_path("net.fabricmc:fabric-loader:0.16.10").unwrap(),
            "net/fabricmc/fabric-loader/0.16.10/fabric-loader-0.16.10.jar"
        );
        assert_eq!(
            maven_coordinate_to_path("org.lwjgl:lwjgl:3.3.3:natives-linux").unwrap(),
            "org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-linux.jar"
        );
    }

    #[test]
    fn rules_reject_windows_only_and_allow_linux() {
        let win_only = vec![RuleEntry {
            action: "allow".to_string(),
            os: Some(OsRule {
                name: Some("windows".to_string()),
                arch: None,
            }),
            features: None,
        }];
        assert!(!evaluate_rules(&win_only));

        let linux_only = vec![RuleEntry {
            action: "allow".to_string(),
            os: Some(OsRule {
                name: Some("linux".to_string()),
                arch: None,
            }),
            features: None,
        }];
        assert!(evaluate_rules(&linux_only));
    }
}
