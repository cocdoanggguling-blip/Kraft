use crate::app::KraftrApp;
use crate::theme;
use egui::{RichText, Ui};
use kraftr_core::jre::inspect_installed_runtime;
use kraftr_core::renderer::RendererBackend;

pub fn render(app: &mut KraftrApp, ui: &mut Ui) {
    ui.heading("Launcher, Runtime & Renderer Settings");
    ui.add_space(6.0);

    let mut dirty_profile = false;
    if let Some(profile) = app.profiles.active_profile_mut() {
        egui::Frame::group(ui.style())
            .fill(theme::BG_SURFACE)
            .show(ui, |ui| {
                ui.label(RichText::new(format!("Profile: {}", profile.name)).strong());
                ui.add_space(4.0);

                if ui
                    .add(egui::Slider::new(&mut profile.ram_mb, 512..=8192).text("Allocated RAM (MB)"))
                    .changed()
                {
                    dirty_profile = true;
                }

                if ui
                    .add(
                        egui::Slider::new(&mut profile.resolution.scale_percent, 25..=100)
                            .text("Resolution Scale (%)"),
                    )
                    .changed()
                {
                    dirty_profile = true;
                }

                ui.horizontal(|ui| {
                    ui.label("Custom Resolution (0 = Auto):");
                    if ui
                        .add(egui::DragValue::new(&mut profile.resolution.custom_width).prefix("W: "))
                        .changed()
                    {
                        dirty_profile = true;
                    }
                    if ui
                        .add(
                            egui::DragValue::new(&mut profile.resolution.custom_height)
                                .prefix("H: "),
                        )
                        .changed()
                    {
                        dirty_profile = true;
                    }
                });

                ui.add_space(6.0);
                ui.label(RichText::new("Graphics Renderer Backend").strong());
                for &backend in RendererBackend::all() {
                    if ui
                        .radio_value(&mut profile.renderer, backend, backend.display_name())
                        .changed()
                    {
                        dirty_profile = true;
                    }
                    ui.label(RichText::new(backend.description()).color(theme::TEXT_MUTED));
                }

                ui.add_space(6.0);
                ui.label("Java Arguments:");
                if ui.text_edit_multiline(&mut profile.java_args).changed() {
                    dirty_profile = true;
                }
            });
    }

    if dirty_profile {
        let _ = app.profiles.save(&app.paths.profiles_file());
    }

    ui.add_space(10.0);

    egui::Frame::group(ui.style())
        .fill(theme::BG_SURFACE)
        .show(ui, |ui| {
            ui.label(RichText::new("Java Runtimes (Android OpenJDK)").strong());
            for major in [8_u32, 17, 21] {
                let installed = inspect_installed_runtime(&app.paths, major).is_some();
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "Java {major}: {}",
                        if installed { "Installed" } else { "Not Installed" }
                    ));
                    if !installed && ui.button(format!("Download Java {major}")).clicked() {
                        app.trigger_install_jre(major);
                    }
                });
            }

            ui.separator();
            let mut dirty_global = false;
            if ui
                .checkbox(&mut app.settings.offline_mode, "Prefer Offline Mode when manifest is cached")
                .changed()
            {
                dirty_global = true;
            }
            if ui
                .checkbox(&mut app.settings.sustain_performance_mode, "Android Sustained Performance Mode")
                .changed()
            {
                dirty_global = true;
            }
            if dirty_global {
                let _ = app.settings.save(&app.paths.settings_file());
            }
        });
}
