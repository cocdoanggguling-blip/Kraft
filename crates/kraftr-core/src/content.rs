use crate::downloader::{run_download_batch, DownloadProgress, DownloadTask};
use crate::logger::{LogLevel, Logger};
use crate::{KraftrError, Result};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ContentCategory {
    Mod,
    ResourcePack,
    ShaderPack,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledContentItem {
    pub file_name: String,
    pub path: PathBuf,
    pub category: ContentCategory,
    pub display_name: String,
    pub version: Option<String>,
    pub enabled: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Deserialize)]
struct FabricModJson {
    name: Option<String>,
    id: String,
    version: String,
}

#[derive(Debug, Deserialize)]
struct QuiltModJson {
    quilt_loader: Option<QuiltLoaderSection>,
}

#[derive(Debug, Deserialize)]
struct QuiltLoaderSection {
    id: String,
    version: String,
    metadata: Option<QuiltMetadata>,
}

#[derive(Debug, Deserialize)]
struct QuiltMetadata {
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PackMcmeta {
    pack: Option<PackSection>,
}

#[derive(Debug, Deserialize)]
struct PackSection {
    description: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModrinthIndex {
    pub name: String,
    pub version_id: String,
    pub dependencies: std::collections::HashMap<String, String>,
    pub files: Vec<ModrinthPackFile>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModrinthPackFile {
    pub path: String,
    pub downloads: Vec<String>,
    pub file_size: Option<u64>,
    pub hashes: Option<std::collections::HashMap<String, String>>,
}

pub fn list_content(game_dir: &Path, category: ContentCategory) -> Result<Vec<InstalledContentItem>> {
    let subdir = match category {
        ContentCategory::Mod => game_dir.join("mods"),
        ContentCategory::ResourcePack => game_dir.join("resourcepacks"),
        ContentCategory::ShaderPack => game_dir.join("shaderpacks"),
    };
    if !subdir.exists() {
        return Ok(vec![]);
    }

    let mut items = Vec::new();
    for entry in std::fs::read_dir(&subdir)?.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        let enabled = !file_name.ends_with(".disabled");
        let clean_name = file_name.trim_end_matches(".disabled");
        let ext_ok = match category {
            ContentCategory::Mod => clean_name.ends_with(".jar"),
            ContentCategory::ResourcePack | ContentCategory::ShaderPack => {
                clean_name.ends_with(".zip")
            }
        };
        if !ext_ok {
            continue;
        }
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let (display_name, version) = inspect_archive_metadata(&path, category)
            .unwrap_or_else(|| (clean_name.to_string(), None));

        items.push(InstalledContentItem {
            file_name,
            path,
            category,
            display_name,
            version,
            enabled,
            size_bytes,
        });
    }
    items.sort_by(|a, b| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()));
    Ok(items)
}

fn inspect_archive_metadata(
    path: &Path,
    category: ContentCategory,
) -> Option<(String, Option<String>)> {
    let file = std::fs::File::open(path).ok()?;
    let mut zip = zip::ZipArchive::new(file).ok()?;
    match category {
        ContentCategory::Mod => {
            if let Ok(mut entry) = zip.by_name("fabric.mod.json") {
                let mut text = String::new();
                entry.read_to_string(&mut text).ok()?;
                if let Ok(meta) = serde_json::from_str::<FabricModJson>(&text) {
                    return Some((meta.name.unwrap_or(meta.id), Some(meta.version)));
                }
            }
            if let Ok(mut entry) = zip.by_name("quilt.mod.json") {
                let mut text = String::new();
                entry.read_to_string(&mut text).ok()?;
                if let Ok(meta) = serde_json::from_str::<QuiltModJson>(&text) {
                    if let Some(q) = meta.quilt_loader {
                        let name = q.metadata.and_then(|m| m.name).unwrap_or(q.id);
                        return Some((name, Some(q.version)));
                    }
                }
            }
            None
        }
        ContentCategory::ResourcePack => {
            let mut entry = zip.by_name("pack.mcmeta").ok()?;
            let mut text = String::new();
            entry.read_to_string(&mut text).ok()?;
            let mcmeta: PackMcmeta = serde_json::from_str(&text).ok()?;
            let desc = mcmeta
                .pack
                .and_then(|p| p.description)
                .and_then(|v| v.as_str().map(|s| s.to_string()));
            desc.map(|d| (d, None))
        }
        ContentCategory::ShaderPack => None,
    }
}

pub fn toggle_content_enabled(path: &Path) -> Result<PathBuf> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| KraftrError::InvalidPackage("Invalid content filename".to_string()))?;

    let target = if let Some(stripped) = name.strip_suffix(".disabled") {
        path.with_file_name(stripped)
    } else {
        path.with_file_name(format!("{name}.disabled"))
    };
    std::fs::rename(path, &target)?;
    Ok(target)
}

pub fn install_local_content_file(
    source_file: &Path,
    game_dir: &Path,
    category: ContentCategory,
) -> Result<PathBuf> {
    let subdir = match category {
        ContentCategory::Mod => game_dir.join("mods"),
        ContentCategory::ResourcePack => game_dir.join("resourcepacks"),
        ContentCategory::ShaderPack => game_dir.join("shaderpacks"),
    };
    std::fs::create_dir_all(&subdir)?;
    let file_name = source_file
        .file_name()
        .ok_or_else(|| KraftrError::InvalidPackage("Missing filename".to_string()))?;
    let dest = subdir.join(file_name);
    std::fs::copy(source_file, &dest)?;
    Ok(dest)
}

/// Installs a Modrinth `.mrpack` modpack into `game_dir`:
/// parses `modrinth.index.json`, downloads all listed mods/files with SHA-1 verification,
/// and copies `overrides/` into the profile's isolated `game_dir`.
pub async fn install_mrpack_modpack(
    client: &reqwest::Client,
    mrpack_path: &Path,
    game_dir: &Path,
    concurrency: usize,
    logger: &Logger,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> Result<ModrinthIndex> {
    let file = std::fs::File::open(mrpack_path)?;
    let mut zip = zip::ZipArchive::new(file)?;

    let index_json = {
        let mut entry = zip.by_name("modrinth.index.json").map_err(|_| {
            KraftrError::InvalidPackage("Archive does not contain modrinth.index.json".to_string())
        })?;
        let mut s = String::new();
        entry.read_to_string(&mut s)?;
        serde_json::from_str::<ModrinthIndex>(&s)?
    };

    logger.log(
        LogLevel::Info,
        "Modpack",
        format!("Installing modpack {} ({})", index_json.name, index_json.version_id),
    );

    let mut tasks = Vec::new();
    for f in &index_json.files {
        let Some(url) = f.downloads.first() else {
            continue;
        };
        let dest = game_dir.join(&f.path);
        // Path traversal guard
        if !dest.starts_with(game_dir) {
            return Err(KraftrError::InvalidPackage(format!(
                "Unsafe modpack entry path: {}",
                f.path
            )));
        }
        tasks.push(DownloadTask {
            label: f.path.clone(),
            url: url.clone(),
            dest,
            expected_sha1: f.hashes.as_ref().and_then(|h| h.get("sha1").cloned()),
            expected_size: f.file_size,
        });
    }

    // Extract overrides/ & client-overrides/
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = entry.name().to_string();
        let rel = name
            .strip_prefix("overrides/")
            .or_else(|| name.strip_prefix("client-overrides/"));
        if let Some(rel_path) = rel {
            if rel_path.is_empty() || entry.is_dir() {
                continue;
            }
            let out_path = game_dir.join(rel_path);
            if !out_path.starts_with(game_dir) {
                continue;
            }
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut out_file = std::fs::File::create(&out_path)?;
            std::io::copy(&mut entry, &mut out_file)?;
        }
    }

    drop(zip);
    run_download_batch(
        client,
        tasks,
        concurrency,
        &format!("Modpack: {}", index_json.name),
        logger,
        progress_tx,
    )
    .await?;

    Ok(index_json)
}
