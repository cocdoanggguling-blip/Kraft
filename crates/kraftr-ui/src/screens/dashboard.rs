use crate::app::{KraftrApp, NavTab};
use crate::theme;
use egui::{Button, RichText, Ui};
use kraftr_core::jre::{inspect_installed_runtime, recommended_java_major};

pub fn render(app: &mut KraftrApp, ui: &mut Ui) {
    ui.add_space(6.0);

    // Local Offline Account Card
    egui::Frame::group(ui.style())
        .fill(theme::BG_SURFACE)
        .show(ui, |ui| {
            ui.heading("Offline Player");
            ui.add_space(4.0);

            if let Some(acc) = app.accounts.active_account() {
                ui.label(
                    RichText::new(format!("{}  ·  UUID {}", acc.username, &acc.uuid[..8]))
                        .color(theme::TEXT_MUTED),
                );
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.username_input)
                        .hint_text("Username (3-16 chars)")
                        .desired_width(210.0),
                );
                if ui.button("Set Offline Account").clicked() {
                    match app.accounts.login_offline(&app.username_input) {
                        Ok(acc) => {
                            app.auth_error = None;
                            let _ = app.accounts.save(&app.paths.accounts_file());
                            app.logger.log(
                                kraftr_core::logger::LogLevel::Info,
                                "Auth",
                                format!("Active offline player: {}", acc.username),
                            );
                        }
                        Err(e) => {
                            app.auth_error = Some(e.to_string());
                        }
                    }
                }
            });

            if let Some(ref err) = app.auth_error {
                ui.label(RichText::new(err).color(theme::DANGER));
            }

            if app.accounts.accounts.len() > 1 {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    let list = app.accounts.accounts.clone();
                    let active_id = app.accounts.active_account_id.clone();
                    for acc in list {
                        let is_active = active_id.as_deref() == Some(&acc.id);
                        if ui.selectable_label(is_active, &acc.username).clicked() {
                            app.accounts.active_account_id = Some(acc.id);
                            app.username_input = acc.username;
                            let _ = app.accounts.save(&app.paths.accounts_file());
                        }
                    }
                });
            }
        });

    ui.add_space(12.0);

    // Active Profile & Launch Card
    egui::Frame::group(ui.style())
        .fill(theme::BG_SURFACE)
        .show(ui, |ui| {
            ui.heading("Active Minecraft Profile");
            ui.add_space(4.0);

            let profile_ids: Vec<(String, String, String)> = app
                .profiles
                .profiles
                .iter()
                .map(|p| {
                    (
                        p.id.clone(),
                        p.name.clone(),
                        format!("{} · {}", p.minecraft_version, p.loader.label()),
                    )
                })
                .collect();

            if !profile_ids.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for (id, name, sub) in profile_ids {
                        let active = app.profiles.active_profile_id.as_deref() == Some(&id);
                        if ui
                            .selectable_label(active, format!("{name} ({sub})"))
                            .clicked()
                        {
                            app.profiles.active_profile_id = Some(id);
                            let _ = app.profiles.save(&app.paths.profiles_file());
                            app.refresh_content_list();
                        }
                    }
                });
                ui.add_space(8.0);
            }

            if let Some(profile) = app.profiles.active_profile().cloned() {
                let req_java = profile
                    .java_major_override
                    .unwrap_or_else(|| recommended_java_major(None, &profile.minecraft_version));
                let has_jre = inspect_installed_runtime(&app.paths, req_java).is_some();

                ui.label(
                    RichText::new(format!(
                        "Version: {}  ·  Loader: {}  ·  Renderer: {}",
                        profile.resolved_version_id,
                        profile.loader.label(),
                        profile.renderer.display_name()
                    ))
                    .color(theme::TEXT_MUTED),
                );
                ui.label(
                    RichText::new(format!(
                        "Memory: {} MB  ·  Java {}: {}",
                        profile.ram_mb,
                        req_java,
                        if has_jre { "Ready" } else { "Auto-download on Play" }
                    ))
                    .color(theme::TEXT_MUTED),
                );

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let play_enabled = app.busy_message.is_none();
                    let play_btn = Button::new(
                        RichText::new("PLAY MINECRAFT")
                            .size(18.0)
                            .strong()
                            .color(egui::Color32::WHITE),
                    )
                    .fill(theme::ACCENT_EMERALD)
                    .min_size(egui::vec2(220.0, 52.0));

                    if ui.add_enabled(play_enabled, play_btn).clicked() {
                        app.trigger_prepare_and_launch(true);
                    }

                    if ui
                        .add_enabled(play_enabled, Button::new("Verify / Download Files"))
                        .clicked()
                    {
                        app.trigger_prepare_and_launch(false);
                    }
                });
            } else {
                ui.label("No profiles configured.");
                if ui.button("Create Profile").clicked() {
                    app.active_tab = NavTab::Versions;
                }
            }
        });
}
