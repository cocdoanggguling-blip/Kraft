use crate::app::{AsyncEvent, KraftrApp};
use crate::theme;
use egui::{RichText, Ui};
use kraftr_core::content::{
    install_local_content_file, install_mrpack_modpack, toggle_content_enabled, ContentCategory,
};
use std::path::PathBuf;

pub fn render(app: &mut KraftrApp, ui: &mut Ui) {
    ui.heading("Mods, Resource Packs, Shaders & Modpacks");
    ui.add_space(6.0);

    ui.horizontal(|ui| {
        for (cat, label) in [
            (ContentCategory::Mod, "Mods (.jar)"),
            (ContentCategory::ResourcePack, "Resource Packs"),
            (ContentCategory::ShaderPack, "Shaders"),
        ] {
            if ui
                .selectable_label(app.active_content_tab == cat, label)
                .clicked()
            {
                app.active_content_tab = cat;
                app.refresh_content_list();
            }
        }
    });

    ui.add_space(8.0);

    if let Some(profile) = app.profiles.active_profile().cloned() {
        let game_dir = PathBuf::from(&profile.game_dir);

        egui::Frame::group(ui.style())
            .fill(theme::BG_SURFACE)
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!("Profile Directory: {}", profile.game_dir))
                        .color(theme::TEXT_MUTED),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.import_path_input)
                            .hint_text("/sdcard/Download/mod_or_pack.jar|.zip|.mrpack")
                            .desired_width(300.0),
                    );
                    if ui.button("Install File / .mrpack").clicked() {
                        let src = PathBuf::from(app.import_path_input.trim());
                        if src
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.eq_ignore_ascii_case("mrpack"))
                            .unwrap_or(false)
                        {
                            app.busy_message = Some("Installing .mrpack modpack...".to_string());
                            let http = app.http.clone();
                            let logger = app.logger.clone();
                            let ptx = app.progress_tx.clone();
                            let etx = app.event_tx.clone();
                            let concurrency = app.settings.max_concurrent_downloads;
                            let gd = game_dir.clone();
                            app.runtime.spawn(async move {
                                let res = install_mrpack_modpack(
                                    &http,
                                    &src,
                                    &gd,
                                    concurrency,
                                    &logger,
                                    Some(ptx),
                                )
                                .await
                                .map(|idx| idx.name)
                                .map_err(|e| e.to_string());
                                let _ = etx.send(AsyncEvent::ModpackInstalled(res));
                            });
                        } else if let Ok(_) =
                            install_local_content_file(&src, &game_dir, app.active_content_tab)
                        {
                            app.import_path_input.clear();
                            app.refresh_content_list();
                        }
                    }
                });
            });

        ui.add_space(8.0);

        if app.content_items.is_empty() {
            ui.label(
                RichText::new("No items installed in this category yet.")
                    .color(theme::TEXT_MUTED),
            );
        } else {
            let items = app.content_items.clone();
            for item in items {
                egui::Frame::group(ui.style())
                    .fill(theme::BG_SURFACE)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&item.display_name).strong());
                                let ver = item.version.as_deref().unwrap_or("archive");
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {} · {} KB",
                                        item.file_name,
                                        ver,
                                        item.size_bytes / 1024
                                    ))
                                    .color(theme::TEXT_MUTED),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("Delete").clicked() {
                                        let _ = std::fs::remove_file(&item.path);
                                        app.refresh_content_list();
                                    }
                                    let toggle_label =
                                        if item.enabled { "Disable" } else { "Enable" };
                                    if ui.button(toggle_label).clicked() {
                                        let _ = toggle_content_enabled(&item.path);
                                        app.refresh_content_list();
                                    }
                                },
                            );
                        });
                    });
            }
        }
    }
}
