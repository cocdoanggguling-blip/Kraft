use crate::app::{KraftrApp, NavTab};
use crate::theme;
use egui::{RichText, Ui};
use kraftr_core::config::ModLoaderKind;
use kraftr_core::versions::VersionKind;

pub fn render(app: &mut KraftrApp, ui: &mut Ui) {
    ui.heading("Versions & Mod Loaders");
    ui.add_space(6.0);

    egui::Frame::group(ui.style())
        .fill(theme::BG_SURFACE)
        .show(ui, |ui| {
            ui.label(RichText::new("Create New Instance Profile").strong());
            ui.add_space(4.0);

            ui.horizontal(|ui| {
                ui.label("Profile Name:");
                ui.add(
                    egui::TextEdit::singleline(&mut app.new_profile_name)
                        .hint_text("e.g. Fabric 1.21.4")
                        .desired_width(220.0),
                );
            });

            ui.horizontal_wrapped(|ui| {
                ui.label("Loader:");
                for &loader in ModLoaderKind::all() {
                    let selected = app.selected_loader == loader;
                    if ui.selectable_label(selected, loader.label()).clicked() {
                        app.selected_loader = loader;
                        app.available_loaders.clear();
                        app.selected_loader_version = None;
                        if loader != ModLoaderKind::Vanilla {
                            app.trigger_fetch_loaders(loader, app.selected_mc_version.clone());
                        }
                    }
                }
            });

            if app.selected_loader != ModLoaderKind::Vanilla {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("{} Version:", app.selected_loader.label()));
                    if app.available_loaders.is_empty() {
                        if ui.button("Fetch Loader Versions").clicked() {
                            app.trigger_fetch_loaders(
                                app.selected_loader,
                                app.selected_mc_version.clone(),
                            );
                        }
                    } else {
                        egui::ComboBox::from_id_salt("loader_ver_combo")
                            .selected_text(
                                app.selected_loader_version
                                    .as_deref()
                                    .unwrap_or("Select version"),
                            )
                            .show_ui(ui, |ui| {
                                for item in &app.available_loaders {
                                    let label = if item.stable {
                                        format!("{} (Stable)", item.version)
                                    } else {
                                        item.version.clone()
                                    };
                                    ui.selectable_value(
                                        &mut app.selected_loader_version,
                                        Some(item.version.clone()),
                                        label,
                                    );
                                }
                            });
                    }
                });
            }

            ui.add_space(6.0);
            if ui
                .button(RichText::new("Create & Install Selected Version").strong())
                .clicked()
            {
                let name = if app.new_profile_name.trim().is_empty() {
                    format!(
                        "{} {}",
                        app.selected_loader.label(),
                        app.selected_mc_version
                    )
                } else {
                    app.new_profile_name.clone()
                };
                if let Ok(_) = app.profiles.create_profile(
                    &app.paths,
                    &name,
                    &app.selected_mc_version,
                    app.selected_loader,
                    app.selected_loader_version.clone(),
                    &app.settings,
                ) {
                    let _ = app.profiles.save(&app.paths.profiles_file());
                    app.new_profile_name.clear();
                    app.trigger_prepare_and_launch(false);
                    app.active_tab = NavTab::Downloads;
                }
            }
        });

    ui.add_space(10.0);

    ui.horizontal_wrapped(|ui| {
        if ui
            .selectable_label(app.version_filter_kind.is_none(), "All")
            .clicked()
        {
            app.version_filter_kind = None;
        }
        for kind in [
            VersionKind::Release,
            VersionKind::Snapshot,
            VersionKind::OldBeta,
            VersionKind::OldAlpha,
        ] {
            if ui
                .selectable_label(app.version_filter_kind == Some(kind), kind.label())
                .clicked()
            {
                app.version_filter_kind = Some(kind);
            }
        }
        ui.add(
            egui::TextEdit::singleline(&mut app.version_search)
                .hint_text("Filter version...")
                .desired_width(160.0),
        );
        if ui.button("Refresh").clicked() {
            app.trigger_fetch_manifest();
        }
    });

    ui.add_space(6.0);

    let search = app.version_search.trim().to_lowercase();
    let filtered: Vec<_> = app
        .manifest_versions
        .iter()
        .filter(|v| app.version_filter_kind.map_or(true, |k| v.kind == k))
        .filter(|v| search.is_empty() || v.id.to_lowercase().contains(&search))
        .take(80)
        .cloned()
        .collect();

    if filtered.is_empty() {
        ui.label(
            RichText::new("No cached versions yet. Tap Refresh when online.")
                .color(theme::TEXT_MUTED),
        );
    } else {
        for v in filtered {
            let selected = app.selected_mc_version == v.id;
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(selected, format!("{}  ·  {}", v.id, v.kind.label()))
                    .clicked()
                {
                    app.selected_mc_version = v.id.clone();
                    if app.selected_loader != ModLoaderKind::Vanilla {
                        app.trigger_fetch_loaders(app.selected_loader, v.id.clone());
                    }
                }
            });
        }
    }
}
