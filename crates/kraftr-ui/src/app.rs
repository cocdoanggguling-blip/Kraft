use crate::dispatch_android_game_launch;
use crate::screens;
use crate::theme;
use egui::{Align, Layout, RichText};
use kraftr_core::auth::AccountStore;
use kraftr_core::config::{GlobalSettings, ModLoaderKind, ProfileStore};
use kraftr_core::content::{list_content, ContentCategory, InstalledContentItem};
use kraftr_core::controls::TouchLayout;
use kraftr_core::downloader::{
    prepare_version_downloads, run_download_batch, DownloadProgress,
};
use kraftr_core::jre::{ensure_java_runtime, inspect_installed_runtime, recommended_java_major};
use kraftr_core::launch::build_launch_plan;
use kraftr_core::loaders::{fetch_loader_versions, install_mod_loader_profile, LoaderVersionItem};
use kraftr_core::logger::{LogLevel, Logger};
use kraftr_core::versions::{
    fetch_version_manifest, resolve_effective_version, ManifestVersionEntry, VersionKind,
};
use kraftr_core::LauncherPaths;
use std::path::PathBuf;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Dashboard,
    Versions,
    Mods,
    Controls,
    Settings,
    Downloads,
}

impl NavTab {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::Versions => "Versions",
            Self::Mods => "Mods & Packs",
            Self::Controls => "Controls",
            Self::Settings => "Settings",
            Self::Downloads => "Downloads",
        }
    }
}

pub enum AsyncEvent {
    ManifestLoaded(std::result::Result<Vec<ManifestVersionEntry>, String>),
    LoadersLoaded {
        loader: ModLoaderKind,
        mc_version: String,
        result: std::result::Result<Vec<LoaderVersionItem>, String>,
    },
    ProfilePrepared {
        profile_id: String,
        resolved_id: String,
        launch_after: bool,
        result: std::result::Result<(), String>,
    },
    JreInstalled {
        major: u32,
        result: std::result::Result<(), String>,
    },
    ModpackInstalled(std::result::Result<String, String>),
}

pub struct KraftrApp {
    pub paths: LauncherPaths,
    pub logger: Logger,
    pub runtime: Runtime,
    pub http: reqwest::Client,
    pub active_tab: NavTab,

    pub accounts: AccountStore,
    pub settings: GlobalSettings,
    pub profiles: ProfileStore,
    pub touch_layout: TouchLayout,

    pub username_input: String,
    pub auth_error: Option<String>,

    // Versions screen state
    pub manifest_versions: Vec<ManifestVersionEntry>,
    pub version_filter_kind: Option<VersionKind>,
    pub version_search: String,
    pub selected_mc_version: String,
    pub selected_loader: ModLoaderKind,
    pub available_loaders: Vec<LoaderVersionItem>,
    pub selected_loader_version: Option<String>,
    pub new_profile_name: String,

    // Mods & content state
    pub active_content_tab: ContentCategory,
    pub content_items: Vec<InstalledContentItem>,
    pub import_path_input: String,

    // Controls editor state
    pub selected_control_id: Option<String>,

    // Async progress & busy state
    pub busy_message: Option<String>,
    pub latest_progress: Option<DownloadProgress>,
    pub progress_rx: mpsc::UnboundedReceiver<DownloadProgress>,
    pub progress_tx: mpsc::UnboundedSender<DownloadProgress>,
    pub event_rx: mpsc::UnboundedReceiver<AsyncEvent>,
    pub event_tx: mpsc::UnboundedSender<AsyncEvent>,
}

impl KraftrApp {
    pub fn new(root: PathBuf) -> Self {
        let paths = LauncherPaths::new(root);
        let _ = paths.ensure_all();
        let logger = Logger::new(Some(paths.logs_dir().join("kraftr-latest.log")), 1500);
        logger.log(
            LogLevel::Info,
            "Launcher",
            format!("Kraftr initialized at {}", paths.root.display()),
        );

        let settings = GlobalSettings::load(&paths.settings_file()).unwrap_or_default();
        let mut accounts = AccountStore::load(&paths.accounts_file()).unwrap_or_default();
        if accounts.accounts.is_empty() {
            let _ = accounts.login_offline("Steve");
            let _ = accounts.save(&paths.accounts_file());
        }
        let profiles = ProfileStore::load_or_seed(&paths, &settings).unwrap_or_default();
        let layout_id = profiles
            .active_profile()
            .map(|p| p.touch_layout_id.clone())
            .unwrap_or_else(|| "default".to_string());
        let touch_layout = TouchLayout::load_or_default(&paths.controls_dir(), &layout_id)
            .unwrap_or_else(|_| TouchLayout::default_preset());

        let username_input = accounts
            .active_account()
            .map(|a| a.username.clone())
            .unwrap_or_else(|| "Steve".to_string());

        let runtime = Runtime::new().expect("Failed to create Tokio runtime");
        let http = reqwest::Client::builder()
            .user_agent("KraftrLauncher/0.1.0 (Android)")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        let (progress_tx, progress_rx) = mpsc::unbounded_channel();
        let (event_tx, event_rx) = mpsc::unbounded_channel();

        let mut app = Self {
            paths,
            logger,
            runtime,
            http,
            active_tab: NavTab::Dashboard,
            accounts,
            settings,
            profiles,
            touch_layout,
            username_input,
            auth_error: None,
            manifest_versions: vec![],
            version_filter_kind: Some(VersionKind::Release),
            version_search: String::new(),
            selected_mc_version: "1.21.4".to_string(),
            selected_loader: ModLoaderKind::Vanilla,
            available_loaders: vec![],
            selected_loader_version: None,
            new_profile_name: String::new(),
            active_content_tab: ContentCategory::Mod,
            content_items: vec![],
            import_path_input: String::new(),
            selected_control_id: None,
            busy_message: None,
            latest_progress: None,
            progress_rx,
            progress_tx,
            event_rx,
            event_tx,
        };

        app.refresh_content_list();
        app.trigger_fetch_manifest();
        app
    }

    pub fn refresh_content_list(&mut self) {
        if let Some(profile) = self.profiles.active_profile() {
            self.content_items =
                list_content(&PathBuf::from(&profile.game_dir), self.active_content_tab)
                    .unwrap_or_default();
        }
    }

    pub fn trigger_fetch_manifest(&mut self) {
        let http = self.http.clone();
        let paths = self.paths.clone();
        let tx = self.event_tx.clone();
        self.runtime.spawn(async move {
            let res = fetch_version_manifest(&http, &paths)
                .await
                .map(|m| m.versions)
                .map_err(|e| e.to_string());
            let _ = tx.send(AsyncEvent::ManifestLoaded(res));
        });
    }

    pub fn trigger_fetch_loaders(&mut self, loader: ModLoaderKind, mc_version: String) {
        let http = self.http.clone();
        let tx = self.event_tx.clone();
        self.runtime.spawn(async move {
            let res = fetch_loader_versions(&http, loader, &mc_version)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AsyncEvent::LoadersLoaded {
                loader,
                mc_version,
                result: res,
            });
        });
    }

    pub fn trigger_install_jre(&mut self, major: u32) {
        self.busy_message = Some(format!("Installing Java {major} runtime..."));
        let http = self.http.clone();
        let paths = self.paths.clone();
        let logger = self.logger.clone();
        let ptx = self.progress_tx.clone();
        let etx = self.event_tx.clone();

        self.runtime.spawn(async move {
            let res = ensure_java_runtime(&http, &paths, major, &logger, |done, total, label| {
                let _ = ptx.send(DownloadProgress {
                    stage: format!("Java {major}"),
                    current_item: label.to_string(),
                    completed_files: if total == Some(done) { 1 } else { 0 },
                    total_files: 1,
                    downloaded_bytes: done,
                    total_bytes: total.unwrap_or(done),
                    error: None,
                });
            })
            .await
            .map(|_| ())
            .map_err(|e| e.to_string());

            let _ = etx.send(AsyncEvent::JreInstalled { major, result: res });
        });
    }

    pub fn trigger_prepare_and_launch(&mut self, launch_after: bool) {
        let Some(profile) = self.profiles.active_profile().cloned() else {
            self.logger
                .log(LogLevel::Error, "Launch", "No active profile selected.");
            return;
        };
        let Some(account) = self.accounts.active_account().cloned() else {
            self.logger
                .log(LogLevel::Error, "Launch", "Login with a local username first.");
            return;
        };

        let _ = account;
        self.busy_message = Some(format!("Preparing {}...", profile.name));
        let http = self.http.clone();
        let paths = self.paths.clone();
        let logger = self.logger.clone();
        let ptx = self.progress_tx.clone();
        let etx = self.event_tx.clone();
        let concurrency = self.settings.max_concurrent_downloads;
        let offline_mode = self.settings.offline_mode;

        self.runtime.spawn(async move {
            let res: std::result::Result<String, String> = async {
                let manifest = if offline_mode {
                    fetch_version_manifest(&http, &paths).await.ok()
                } else {
                    Some(
                        fetch_version_manifest(&http, &paths)
                            .await
                            .map_err(|e| e.to_string())?,
                    )
                };

                let resolved_id = if let Some(lv) = &profile.loader_version {
                    let json_file = paths
                        .version_dir(&profile.resolved_version_id)
                        .join(format!("{}.json", profile.resolved_version_id));
                    if json_file.exists() {
                        profile.resolved_version_id.clone()
                    } else {
                        install_mod_loader_profile(
                            &http,
                            &paths,
                            profile.loader,
                            &profile.minecraft_version,
                            lv,
                        )
                        .await
                        .map_err(|e| e.to_string())?
                    }
                } else {
                    profile.minecraft_version.clone()
                };

                let effective = resolve_effective_version(
                    &http,
                    &paths,
                    &resolved_id,
                    manifest.as_ref(),
                )
                .await
                .map_err(|e| e.to_string())?;

                let java_major = profile.java_major_override.unwrap_or_else(|| {
                    recommended_java_major(
                        effective.java_version.as_ref().map(|j| j.major_version),
                        &profile.minecraft_version,
                    )
                });

                ensure_java_runtime(&http, &paths, java_major, &logger, |done, total, label| {
                    let _ = ptx.send(DownloadProgress {
                        stage: format!("Java {java_major}"),
                        current_item: label.to_string(),
                        completed_files: 0,
                        total_files: 1,
                        downloaded_bytes: done,
                        total_bytes: total.unwrap_or(done),
                        error: None,
                    });
                })
                .await
                .map_err(|e| e.to_string())?;

                let tasks = prepare_version_downloads(
                    &http,
                    &paths,
                    &effective,
                    &profile.minecraft_version,
                )
                .await
                .map_err(|e| e.to_string())?;

                if !tasks.is_empty() {
                    run_download_batch(
                        &http,
                        tasks,
                        concurrency,
                        &format!("Assets & Libraries ({})", effective.id),
                        &logger,
                        Some(ptx.clone()),
                    )
                    .await
                    .map_err(|e| e.to_string())?;
                }

                Ok(effective.id)
            }
            .await;

            match res {
                Ok(resolved_id) => {
                    let _ = etx.send(AsyncEvent::ProfilePrepared {
                        profile_id: profile.id,
                        resolved_id,
                        launch_after,
                        result: Ok(()),
                    });
                }
                Err(err) => {
                    let _ = etx.send(AsyncEvent::ProfilePrepared {
                        profile_id: profile.id,
                        resolved_id: profile.resolved_version_id,
                        launch_after,
                        result: Err(err),
                    });
                }
            }
        });
    }

    fn poll_async_events(&mut self) {
        while let Ok(p) = self.progress_rx.try_recv() {
            self.latest_progress = Some(p);
        }

        while let Ok(ev) = self.event_rx.try_recv() {
            match ev {
                AsyncEvent::ManifestLoaded(Ok(versions)) => {
                    self.manifest_versions = versions;
                }
                AsyncEvent::ManifestLoaded(Err(err)) => {
                    self.logger.log(
                        LogLevel::Warn,
                        "Versions",
                        format!("Manifest fetch warning: {err}"),
                    );
                }
                AsyncEvent::LoadersLoaded {
                    loader,
                    mc_version,
                    result,
                } => {
                    if loader == self.selected_loader && mc_version == self.selected_mc_version {
                        match result {
                            Ok(items) => {
                                self.selected_loader_version =
                                    items.first().map(|i| i.version.clone());
                                self.available_loaders = items;
                            }
                            Err(e) => {
                                self.logger.log(LogLevel::Error, "Loaders", e);
                            }
                        }
                    }
                }
                AsyncEvent::JreInstalled { major, result } => {
                    self.busy_message = None;
                    match result {
                        Ok(()) => self.logger.log(
                            LogLevel::Info,
                            "JRE",
                            format!("Java {major} runtime ready."),
                        ),
                        Err(e) => self.logger.log(LogLevel::Error, "JRE", e),
                    }
                }
                AsyncEvent::ProfilePrepared {
                    profile_id,
                    resolved_id,
                    launch_after,
                    result,
                } => {
                    self.busy_message = None;
                    match result {
                        Ok(()) => {
                            if let Some(p) =
                                self.profiles.profiles.iter_mut().find(|p| p.id == profile_id)
                            {
                                p.resolved_version_id = resolved_id.clone();
                                p.last_played_at = Some(chrono::Utc::now());
                            }
                            let _ = self.profiles.save(&self.paths.profiles_file());
                            if launch_after {
                                self.execute_native_launch();
                            }
                        }
                        Err(e) => {
                            self.logger.log(LogLevel::Error, "Launch", e);
                            self.active_tab = NavTab::Downloads;
                        }
                    }
                }
                AsyncEvent::ModpackInstalled(res) => {
                    self.busy_message = None;
                    match res {
                        Ok(name) => {
                            self.logger.log(
                                LogLevel::Info,
                                "Modpack",
                                format!("Installed modpack: {name}"),
                            );
                            self.refresh_content_list();
                        }
                        Err(e) => self.logger.log(LogLevel::Error, "Modpack", e),
                    }
                }
            }
        }
    }

    fn execute_native_launch(&mut self) {
        let Some(profile) = self.profiles.active_profile().cloned() else {
            return;
        };
        let Some(account) = self.accounts.active_account().cloned() else {
            return;
        };

        let json_path = self
            .paths
            .version_dir(&profile.resolved_version_id)
            .join(format!("{}.json", profile.resolved_version_id));
        let Ok(raw) = std::fs::read_to_string(&json_path) else {
            self.logger.log(
                LogLevel::Error,
                "Launch",
                "Resolved version JSON missing after prepare.",
            );
            return;
        };
        let Ok(effective) = serde_json::from_str(&raw) else {
            self.logger
                .log(LogLevel::Error, "Launch", "Corrupt version JSON.");
            return;
        };
        let major = profile
            .java_major_override
            .unwrap_or_else(|| recommended_java_major(None, &profile.minecraft_version));
        let Some(runtime) = inspect_installed_runtime(&self.paths, major) else {
            self.logger.log(
                LogLevel::Error,
                "Launch",
                format!("Java {major} runtime missing."),
            );
            return;
        };

        match build_launch_plan(&self.paths, &profile, &account, &effective, &runtime, (1920, 1080))
        {
            Ok(plan) => {
                let layout_json = serde_json::to_string(&self.touch_layout).unwrap_or_default();
                self.logger.log(
                    LogLevel::Info,
                    "Launch",
                    format!(
                        "Starting Minecraft {} ({}) with {}",
                        profile.minecraft_version,
                        profile.loader.label(),
                        profile.renderer.display_name()
                    ),
                );
                if let Err(err) = dispatch_android_game_launch(&plan, &layout_json) {
                    self.logger.log(LogLevel::Error, "JNI", err);
                }
            }
            Err(err) => {
                self.logger.log(LogLevel::Error, "Launch", err.to_string());
            }
        }
    }
}

impl eframe::App for KraftrApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_async_events();

        if self.busy_message.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }

        egui::TopBottomPanel::top("kraftr_top_bar")
            .exact_height(56.0)
            .show(ctx, |ui| {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.heading(RichText::new("Kraftr").strong().color(theme::TEXT_PRIMARY));
                    ui.separator();
                    let active_user = self
                        .accounts
                        .active_account()
                        .map(|a| a.username.as_str())
                        .unwrap_or("Offline");
                    ui.label(RichText::new(active_user).color(theme::TEXT_MUTED));

                    if let Some(ref msg) = self.busy_message {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spinner();
                            ui.label(RichText::new(msg).color(theme::ACCENT_AMBER));
                        });
                    }
                });
            });

        egui::TopBottomPanel::bottom("kraftr_bottom_nav")
            .exact_height(60.0)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    for tab in [
                        NavTab::Dashboard,
                        NavTab::Versions,
                        NavTab::Mods,
                        NavTab::Controls,
                        NavTab::Settings,
                        NavTab::Downloads,
                    ] {
                        let selected = self.active_tab == tab;
                        if ui.selectable_label(selected, tab.label()).clicked() {
                            self.active_tab = tab;
                            if tab == NavTab::Mods {
                                self.refresh_content_list();
                            }
                        }
                    }
                });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| match self.active_tab {
                NavTab::Dashboard => screens::dashboard::render(self, ui),
                NavTab::Versions => screens::versions::render(self, ui),
                NavTab::Mods => screens::mods::render(self, ui),
                NavTab::Controls => screens::controls::render(self, ui),
                NavTab::Settings => screens::settings::render(self, ui),
                NavTab::Downloads => screens::downloads::render(self, ui),
            });
        });
    }
}
