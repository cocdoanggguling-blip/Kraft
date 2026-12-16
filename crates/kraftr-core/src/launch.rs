use crate::auth::OfflineAccount;
use crate::config::GameProfile;
use crate::jre::InstalledRuntime;
use crate::versions::{client_jar_path, evaluate_rules, maven_coordinate_to_path, VersionJson};
use crate::{LauncherPaths, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaunchPlan {
    pub java_home: PathBuf,
    pub libjli_path: PathBuf,
    pub libjvm_path: PathBuf,
    pub game_dir: PathBuf,
    pub main_class: String,
    pub jvm_args: Vec<String>,
    pub game_args: Vec<String>,
    pub env_vars: BTreeMap<String, String>,
    pub resolution: (u32, u32),
}

/// Builds the full JVM + Minecraft Java Edition invocation plan compatible with Android `JLI_Launch`.
pub fn build_launch_plan(
    paths: &LauncherPaths,
    profile: &GameProfile,
    account: &OfflineAccount,
    effective: &VersionJson,
    runtime: &InstalledRuntime,
    native_lib_dir: &std::path::Path,
    screen_size: (u32, u32),
) -> Result<LaunchPlan> {
    let resolution = profile.resolution.resolve(screen_size.0, screen_size.1);
    let game_dir = PathBuf::from(&profile.game_dir);
    std::fs::create_dir_all(&game_dir)?;

    let mut cp_entries: Vec<String> = Vec::new();
    for lib in &effective.libraries {
        if !evaluate_rules(&lib.rules) {
            continue;
        }
        let rel = lib
            .downloads
            .as_ref()
            .and_then(|d| d.artifact.as_ref())
            .and_then(|a| a.path.clone())
            .or_else(|| maven_coordinate_to_path(&lib.name).ok());
        if let Some(r) = rel {
            let jar = paths.libraries_dir().join(r);
            if jar.exists() {
                cp_entries.push(jar.to_string_lossy().to_string());
            }
        }
    }

    let client_jar = client_jar_path(paths, effective, &profile.minecraft_version);
    cp_entries.push(client_jar.to_string_lossy().to_string());

    let natives_dir = paths.version_dir(&effective.id).join("natives");
    std::fs::create_dir_all(&natives_dir)?;

    let combined_lib_path = format!("{}:{}", native_lib_dir.display(), natives_dir.display());
    let glfw_lib = native_lib_dir.join("libglfw.so");

    let mut jvm_args = vec![
        format!("-Xms{}M", (profile.ram_mb / 2).max(256)),
        format!("-Xmx{}M", profile.ram_mb.max(512)),
        format!("-Djava.library.path={combined_lib_path}"),
        format!("-Dorg.lwjgl.librarypath={combined_lib_path}"),
        format!("-Dorg.lwjgl.glfw.libname={}", glfw_lib.display()),
        "-Duser.language=en".to_string(),
        "-Duser.home=".to_string() + &game_dir.display().to_string(),
        "-Dorg.lwjgl.opengl.libname=libGLESv2.so".to_string(),
        "-Dfml.earlyprogresswindow=false".to_string(),
        "-Dminecraft.launcher.brand=Kraftr".to_string(),
        "-Dminecraft.launcher.version=0.1.0".to_string(),
    ];

    for extra in profile.java_args.split_whitespace() {
        jvm_args.push(extra.to_string());
    }

    jvm_args.push("-cp".to_string());
    jvm_args.push(cp_entries.join(":"));

    let main_class = effective
        .main_class
        .clone()
        .unwrap_or_else(|| "net.minecraft.client.main.Main".to_string());

    let asset_index_id = effective
        .asset_index
        .as_ref()
        .map(|a| a.id.clone())
        .or_else(|| effective.assets.clone())
        .unwrap_or_else(|| profile.minecraft_version.clone());

    let game_args = vec![
        "--username".to_string(),
        account.username.clone(),
        "--version".to_string(),
        effective.id.clone(),
        "--gameDir".to_string(),
        game_dir.to_string_lossy().to_string(),
        "--assetsDir".to_string(),
        paths.assets_dir().to_string_lossy().to_string(),
        "--assetIndex".to_string(),
        asset_index_id,
        "--uuid".to_string(),
        account.uuid.clone(),
        "--accessToken".to_string(),
        "0".to_string(),
        "--userType".to_string(),
        "legacy".to_string(),
        "--versionType".to_string(),
        "Kraftr".to_string(),
        "--width".to_string(),
        resolution.0.to_string(),
        "--height".to_string(),
        resolution.1.to_string(),
    ];

    let jli_parent = runtime
        .libjli_path
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let jvm_parent = runtime
        .libjvm_path
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let mut env_vars = BTreeMap::new();
    env_vars.insert(
        "JAVA_HOME".to_string(),
        runtime.home_dir.to_string_lossy().to_string(),
    );
    env_vars.insert(
        "LD_LIBRARY_PATH".to_string(),
        format!(
            "{}:{}:{}:{}",
            native_lib_dir.display(),
            natives_dir.display(),
            jli_parent,
            jvm_parent
        ),
    );
    env_vars.insert(
        "HOME".to_string(),
        game_dir.to_string_lossy().to_string(),
    );
    env_vars.insert(
        "KRAFTR_WINDOW_WIDTH".to_string(),
        resolution.0.to_string(),
    );
    env_vars.insert(
        "KRAFTR_WINDOW_HEIGHT".to_string(),
        resolution.1.to_string(),
    );
    for (k, v) in profile.renderer.env_vars() {
        env_vars.insert(k.to_string(), v.to_string());
    }

    patch_options_txt(&game_dir, resolution)?;

    Ok(LaunchPlan {
        java_home: runtime.home_dir.clone(),
        libjli_path: runtime.libjli_path.clone(),
        libjvm_path: runtime.libjvm_path.clone(),
        game_dir,
        main_class,
        jvm_args,
        game_args,
        env_vars,
        resolution,
    })
}

/// Ensures sensible mobile defaults in `options.txt` (overrideWidth/overrideHeight, pauseOnLostFocus=false).
fn patch_options_txt(game_dir: &PathBuf, (w, h): (u32, u32)) -> Result<()> {
    let options_path = game_dir.join("options.txt");
    let mut lines: Vec<String> = if options_path.exists() {
        std::fs::read_to_string(&options_path)?
            .lines()
            .map(|l| l.to_string())
            .collect()
    } else {
        vec![
            "fullscreen:false".to_string(),
            "pauseOnLostFocus:false".to_string(),
            "narrator:0".to_string(),
        ]
    };

    upsert_option(&mut lines, "overrideWidth", &w.to_string());
    upsert_option(&mut lines, "overrideHeight", &h.to_string());
    upsert_option(&mut lines, "pauseOnLostFocus", "false");

    std::fs::write(options_path, lines.join("\n") + "\n")?;
    Ok(())
}

fn upsert_option(lines: &mut Vec<String>, key: &str, value: &str) {
    let prefix = format!("{key}:");
    if let Some(existing) = lines.iter_mut().find(|l| l.starts_with(&prefix)) {
        *existing = format!("{key}:{value}");
    } else {
        lines.push(format!("{key}:{value}"));
    }
}
