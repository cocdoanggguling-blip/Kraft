pub mod auth;
pub mod config;
pub mod content;
pub mod controls;
pub mod downloader;
pub mod jre;
pub mod launch;
pub mod loaders;
pub mod logger;
pub mod renderer;
pub mod versions;

use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum KraftrError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Network request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Archive error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("Checksum mismatch for {file}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        file: String,
        expected: String,
        actual: String,
    },
    #[error("Invalid username '{0}': must be 3-16 ASCII alphanumeric or underscore characters")]
    InvalidUsername(String),
    #[error("Version '{0}' not found in manifest")]
    VersionNotFound(String),
    #[error("Java runtime {major} is not installed")]
    MissingRuntime { major: u32 },
    #[error("Modpack / archive error: {0}")]
    InvalidPackage(String),
    #[error("Profile '{0}' not found")]
    ProfileNotFound(String),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, KraftrError>;

/// Canonical directory layout inside Android app-private storage
/// (`/data/user/0/com.kraftr.launcher/files/kraftr`) or external scoped storage.
#[derive(Debug, Clone)]
pub struct LauncherPaths {
    pub root: PathBuf,
}

impl LauncherPaths {
    pub fn new(root: impl AsRef<Path>) -> Self {
        Self {
            root: root.as_ref().to_path_buf(),
        }
    }

    pub fn ensure_all(&self) -> Result<()> {
        for dir in [
            self.root.clone(),
            self.versions_dir(),
            self.libraries_dir(),
            self.assets_dir(),
            self.assets_indexes_dir(),
            self.assets_objects_dir(),
            self.runtimes_dir(),
            self.instances_dir(),
            self.controls_dir(),
            self.logs_dir(),
            self.cache_dir(),
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn accounts_file(&self) -> PathBuf {
        self.root.join("accounts.json")
    }

    pub fn profiles_file(&self) -> PathBuf {
        self.root.join("profiles.json")
    }

    pub fn settings_file(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    pub fn versions_dir(&self) -> PathBuf {
        self.root.join("versions")
    }

    pub fn version_dir(&self, version_id: &str) -> PathBuf {
        self.versions_dir().join(version_id)
    }

    pub fn libraries_dir(&self) -> PathBuf {
        self.root.join("libraries")
    }

    pub fn assets_dir(&self) -> PathBuf {
        self.root.join("assets")
    }

    pub fn assets_indexes_dir(&self) -> PathBuf {
        self.assets_dir().join("indexes")
    }

    pub fn assets_objects_dir(&self) -> PathBuf {
        self.assets_dir().join("objects")
    }

    pub fn runtimes_dir(&self) -> PathBuf {
        self.root.join("runtimes")
    }

    pub fn runtime_dir(&self, major: u32) -> PathBuf {
        self.runtimes_dir().join(format!("java-{major}"))
    }

    pub fn instances_dir(&self) -> PathBuf {
        self.root.join("instances")
    }

    pub fn instance_dir(&self, profile_id: &str) -> PathBuf {
        self.instances_dir().join(profile_id)
    }

    pub fn controls_dir(&self) -> PathBuf {
        self.root.join("controls")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.root.join("cache")
    }
}
