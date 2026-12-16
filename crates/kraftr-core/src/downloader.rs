use crate::logger::{LogLevel, Logger};
use crate::versions::{
    evaluate_rules, maven_coordinate_to_path, AssetIndexJson, VersionJson,
};
use crate::{KraftrError, LauncherPaths, Result};
use futures_util::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadTask {
    pub label: String,
    pub url: String,
    pub dest: PathBuf,
    pub expected_sha1: Option<String>,
    pub expected_size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub stage: String,
    pub current_item: String,
    pub completed_files: usize,
    pub total_files: usize,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub error: Option<String>,
}

pub fn verify_sha1(path: &Path, expected_hex: &str) -> Result<bool> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha1::new();
    std::io::copy(&mut file, &mut hasher)?;
    let digest = hex::encode(hasher.finalize());
    Ok(digest.eq_ignore_ascii_case(expected_hex))
}

/// Builds all download tasks required for client JAR, libraries, and Minecraft assets.
pub async fn prepare_version_downloads(
    client: &reqwest::Client,
    paths: &LauncherPaths,
    effective: &VersionJson,
    mc_version: &str,
) -> Result<Vec<DownloadTask>> {
    let mut tasks = Vec::new();

    // 1. Client JAR
    if let Some(client_dl) = effective.downloads.as_ref().and_then(|d| d.client.as_ref()) {
        let jar_dest = paths
            .version_dir(mc_version)
            .join(format!("{mc_version}.jar"));
        tasks.push(DownloadTask {
            label: format!("Minecraft Client {mc_version}"),
            url: client_dl.url.clone(),
            dest: jar_dest,
            expected_sha1: client_dl.sha1.clone(),
            expected_size: client_dl.size,
        });
    }

    // 2. Libraries
    for lib in &effective.libraries {
        if !evaluate_rules(&lib.rules) {
            continue;
        }
        if let Some(dl) = &lib.downloads {
            if let Some(art) = &dl.artifact {
                let rel = art
                    .path
                    .clone()
                    .unwrap_or_else(|| maven_coordinate_to_path(&lib.name).unwrap_or_default());
                if !rel.is_empty() {
                    tasks.push(DownloadTask {
                        label: lib.name.clone(),
                        url: art.url.clone(),
                        dest: paths.libraries_dir().join(rel),
                        expected_sha1: art.sha1.clone(),
                        expected_size: art.size,
                    });
                }
            }
            if let Some(classifiers) = &dl.classifiers {
                if let Some(natives_map) = &lib.natives {
                    if let Some(classifier_key) = natives_map.get("linux") {
                        if let Some(art) = classifiers.get(classifier_key) {
                            let rel = art.path.clone().unwrap_or_default();
                            if !rel.is_empty() {
                                tasks.push(DownloadTask {
                                    label: format!("{} ({classifier_key})", lib.name),
                                    url: art.url.clone(),
                                    dest: paths.libraries_dir().join(rel),
                                    expected_sha1: art.sha1.clone(),
                                    expected_size: art.size,
                                });
                            }
                        }
                    }
                }
            }
        } else if let Some(base_url) = &lib.url {
            let rel = maven_coordinate_to_path(&lib.name)?;
            let url = format!("{}/{}", base_url.trim_end_matches('/'), rel);
            tasks.push(DownloadTask {
                label: lib.name.clone(),
                url,
                dest: paths.libraries_dir().join(rel),
                expected_sha1: None,
                expected_size: None,
            });
        }
    }

    // 3. Asset Index & Objects
    if let Some(idx_ref) = &effective.asset_index {
        let index_path = paths
            .assets_indexes_dir()
            .join(format!("{}.json", idx_ref.id));
        let index_raw = if index_path.exists()
            && verify_sha1(&index_path, &idx_ref.sha1).unwrap_or(false)
        {
            std::fs::read_to_string(&index_path)?
        } else {
            let text = client.get(&idx_ref.url).send().await?.text().await?;
            if let Some(parent) = index_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&index_path, &text)?;
            text
        };

        let parsed: AssetIndexJson = serde_json::from_str(&index_raw)?;
        for (asset_name, obj) in parsed.objects {
            let prefix = &obj.hash[..2];
            let dest = paths.assets_objects_dir().join(prefix).join(&obj.hash);
            let url = format!(
                "https://resources.download.minecraft.net/{prefix}/{}",
                obj.hash
            );
            tasks.push(DownloadTask {
                label: asset_name,
                url,
                dest,
                expected_sha1: Some(obj.hash),
                expected_size: Some(obj.size),
            });
        }
    }

    Ok(tasks)
}

pub async fn run_download_batch(
    client: &reqwest::Client,
    tasks: Vec<DownloadTask>,
    concurrency: usize,
    stage: &str,
    logger: &Logger,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> Result<()> {
    let total_files = tasks.len();
    let total_bytes: u64 = tasks.iter().filter_map(|t| t.expected_size).sum();
    let completed = Arc::new(AtomicUsize::new(0));
    let downloaded_bytes = Arc::new(AtomicU64::new(0));
    let stage_name = stage.to_string();

    let results: Vec<Result<()>> = stream::iter(tasks)
        .map(|task| {
            let client = client.clone();
            let completed = Arc::clone(&completed);
            let downloaded_bytes = Arc::clone(&downloaded_bytes);
            let progress_tx = progress_tx.clone();
            let stage_name = stage_name.clone();
            let logger = logger.clone();

            async move {
                let res = download_single_verified(&client, &task).await;
                let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
                let bytes = downloaded_bytes
                    .fetch_add(task.expected_size.unwrap_or(0), Ordering::Relaxed)
                    + task.expected_size.unwrap_or(0);

                if let Err(ref err) = res {
                    logger.log(
                        LogLevel::Error,
                        "Download",
                        format!("Failed {}: {err}", task.label),
                    );
                }

                if let Some(tx) = progress_tx {
                    let _ = tx.send(DownloadProgress {
                        stage: stage_name,
                        current_item: task.label.clone(),
                        completed_files: done,
                        total_files,
                        downloaded_bytes: bytes,
                        total_bytes,
                        error: res.as_ref().err().map(|e| e.to_string()),
                    });
                }
                res
            }
        })
        .buffer_unordered(concurrency.max(1))
        .collect()
        .await;

    for r in results {
        r?;
    }
    Ok(())
}

async fn download_single_verified(client: &reqwest::Client, task: &DownloadTask) -> Result<()> {
    if task.dest.exists() {
        if let Some(sha1) = &task.expected_sha1 {
            if verify_sha1(&task.dest, sha1).unwrap_or(false) {
                return Ok(());
            }
        } else {
            return Ok(());
        }
    }

    if let Some(parent) = task.dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let part_path = task.dest.with_extension("part");
    let mut last_err: Option<KraftrError> = None;

    for attempt in 0..3 {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(250 * (1 << attempt))).await;
        }
        match client.get(&task.url).send().await {
            Ok(resp) if resp.status().is_success() => {
                let bytes = resp.bytes().await?;
                tokio::fs::write(&part_path, &bytes).await?;
                if let Some(expected) = &task.expected_sha1 {
                    let actual_ok = verify_sha1(&part_path, expected)?;
                    if !actual_ok {
                        let _ = tokio::fs::remove_file(&part_path).await;
                        last_err = Some(KraftrError::ChecksumMismatch {
                            file: task.label.clone(),
                            expected: expected.clone(),
                            actual: "mismatch".to_string(),
                        });
                        continue;
                    }
                }
                tokio::fs::rename(&part_path, &task.dest).await?;
                return Ok(());
            }
            Ok(resp) => {
                last_err = Some(KraftrError::Other(format!(
                    "HTTP {} downloading {}",
                    resp.status(),
                    task.url
                )));
            }
            Err(e) => {
                last_err = Some(KraftrError::Http(e));
            }
        }
    }

    Err(last_err.unwrap_or_else(|| KraftrError::Other("Unknown download failure".to_string())))
}
