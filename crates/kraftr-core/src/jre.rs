use crate::logger::{LogLevel, Logger};
use crate::{KraftrError, LauncherPaths, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JavaRuntimeDescriptor {
    pub major: u32,
    pub label: String,
    pub download_url: String,
    pub archive_kind: ArchiveKind,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ArchiveKind {
    TarGz,
    TarXz,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledRuntime {
    pub major: u32,
    pub home_dir: PathBuf,
    pub libjli_path: PathBuf,
    pub libjvm_path: PathBuf,
}

pub fn recommended_java_major(mc_java_major: Option<u32>, mc_version: &str) -> u32 {
    if let Some(m) = mc_java_major {
        return m;
    }
    let parts: Vec<u32> = mc_version
        .split('.')
        .filter_map(|p| p.parse::<u32>().ok())
        .collect();
    match (parts.first().copied(), parts.get(1).copied(), parts.get(2).copied()) {
        (Some(1), Some(minor), _) if minor <= 16 => 8,
        (Some(1), Some(17..=19), _) => 17,
        (Some(1), Some(20), Some(patch)) if patch <= 4 => 17,
        (Some(1), Some(20), None) => 17,
        _ => 21,
    }
}

/// Returns Android-compatible OpenJDK/Adoptium runtime descriptors for the target ABI.
/// Uses PojavLauncher-compatible Android JRE archives (`aarch64` / `arm` / `x86_64`).
pub fn runtime_catalog() -> Vec<JavaRuntimeDescriptor> {
    let arch = android_jre_arch();
    vec![
        JavaRuntimeDescriptor {
            major: 8,
            label: format!("OpenJDK 8 (Android {arch})"),
            download_url: format!(
                "https://github.com/PojavLauncherTeam/android-openjdk-build-multiarch/releases/download/jre8-pojav/jre8-{arch}-release.tar.xz"
            ),
            archive_kind: ArchiveKind::TarXz,
        },
        JavaRuntimeDescriptor {
            major: 17,
            label: format!("OpenJDK 17 (Android {arch})"),
            download_url: format!(
                "https://github.com/PojavLauncherTeam/android-openjdk-build-multiarch/releases/download/jre17-pojav/jre17-{arch}-release.tar.xz"
            ),
            archive_kind: ArchiveKind::TarXz,
        },
        JavaRuntimeDescriptor {
            major: 21,
            label: format!("OpenJDK 21 (Android {arch})"),
            download_url: format!(
                "https://github.com/PojavLauncherTeam/android-openjdk-build-multiarch/releases/download/jre21-pojav/jre21-{arch}-release.tar.xz"
            ),
            archive_kind: ArchiveKind::TarXz,
        },
    ]
}

fn android_jre_arch() -> &'static str {
    #[cfg(target_arch = "aarch64")]
    {
        "arm64"
    }
    #[cfg(target_arch = "arm")]
    {
        "arm"
    }
    #[cfg(target_arch = "x86_64")]
    {
        "x86_64"
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "arm", target_arch = "x86_64")))]
    {
        "arm64"
    }
}

pub fn inspect_installed_runtime(paths: &LauncherPaths, major: u32) -> Option<InstalledRuntime> {
    let home = paths.runtime_dir(major);
    if !home.exists() {
        return None;
    }
    let libjli = find_file_recursive(&home, "libjli.so")?;
    let libjvm = find_file_recursive(&home, "libjvm.so")?;
    Some(InstalledRuntime {
        major,
        home_dir: home,
        libjli_path: libjli,
        libjvm_path: libjvm,
    })
}

fn find_file_recursive(dir: &Path, filename: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_file_recursive(&path, filename) {
                return Some(found);
            }
        } else if path.file_name().and_then(|n| n.to_str()) == Some(filename) {
            return Some(path);
        }
    }
    None
}

pub async fn ensure_java_runtime<F>(
    client: &reqwest::Client,
    paths: &LauncherPaths,
    major: u32,
    logger: &Logger,
    mut on_progress: F,
) -> Result<InstalledRuntime>
where
    F: FnMut(u64, Option<u64>, &str),
{
    if let Some(existing) = inspect_installed_runtime(paths, major) {
        logger.log(
            LogLevel::Info,
            "JRE",
            format!("Using installed Java {major} at {}", existing.home_dir.display()),
        );
        return Ok(existing);
    }

    let desc = runtime_catalog()
        .into_iter()
        .find(|d| d.major == major)
        .ok_or(KraftrError::MissingRuntime { major })?;

    logger.log(
        LogLevel::Info,
        "JRE",
        format!("Downloading {} from {}", desc.label, desc.download_url),
    );

    let resp = client.get(&desc.download_url).send().await?.error_for_status()?;
    let total = resp.content_length();
    let archive_path = paths.cache_dir().join(format!("jre-{major}.tar.xz"));
    let mut file = tokio::fs::File::create(&archive_path).await?;
    let mut downloaded: u64 = 0;
    let mut stream = resp.bytes_stream();

    use tokio::io::AsyncWriteExt;
    while let Some(chunk) = stream.next().await {
        let bytes = chunk?;
        file.write_all(&bytes).await?;
        downloaded += bytes.len() as u64;
        on_progress(downloaded, total, &desc.label);
    }
    file.flush().await?;
    drop(file);

    let target_dir = paths.runtime_dir(major);
    if target_dir.exists() {
        std::fs::remove_dir_all(&target_dir)?;
    }
    std::fs::create_dir_all(&target_dir)?;

    let archive_clone = archive_path.clone();
    let target_clone = target_dir.clone();
    let kind = desc.archive_kind;

    tokio::task::spawn_blocking(move || extract_tar_archive(&archive_clone, &target_clone, kind))
        .await
        .map_err(|e| KraftrError::Other(e.to_string()))??;

    let _ = std::fs::remove_file(&archive_path);

    inspect_installed_runtime(paths, major).ok_or(KraftrError::MissingRuntime { major })
}

fn extract_tar_archive(archive_path: &Path, target_dir: &Path, kind: ArchiveKind) -> Result<()> {
    let file = std::fs::File::open(archive_path)?;
    match kind {
        ArchiveKind::TarXz => {
            let dec = xz2::read::XzDecoder::new(file);
            let mut ar = tar::Archive::new(dec);
            ar.unpack(target_dir)?;
        }
        ArchiveKind::TarGz => {
            let dec = flate2::read::GzDecoder::new(file);
            let mut ar = tar::Archive::new(dec);
            ar.unpack(target_dir)?;
        }
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let bin_dir = target_dir.join("bin");
        if bin_dir.exists() {
            for entry in std::fs::read_dir(bin_dir)?.flatten() {
                if entry.path().is_file() {
                    let mut perms = entry.metadata()?.permissions();
                    perms.set_mode(0o755);
                    let _ = std::fs::set_permissions(entry.path(), perms);
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_minecraft_versions_to_expected_java_major() {
        assert_eq!(recommended_java_major(None, "1.12.2"), 8);
        assert_eq!(recommended_java_major(None, "1.16.5"), 8);
        assert_eq!(recommended_java_major(None, "1.20.1"), 17);
        assert_eq!(recommended_java_major(None, "1.21.4"), 21);
        assert_eq!(recommended_java_major(Some(17), "1.21.4"), 17);
    }
}
