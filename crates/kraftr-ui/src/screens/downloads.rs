use crate::app::KraftrApp;
use crate::theme;
use egui::{ProgressBar, RichText, Ui};
use kraftr_core::logger::LogLevel;

pub fn render(app: &mut KraftrApp, ui: &mut Ui) {
    ui.heading("Downloads & Runtime Logs");
    ui.add_space(6.0);

    if let Some(ref prog) = app.latest_progress {
        egui::Frame::group(ui.style())
            .fill(theme::BG_SURFACE)
            .show(ui, |ui| {
                ui.label(RichText::new(&prog.stage).strong());
                ui.label(
                    RichText::new(format!(
                        "{} ({}/{})",
                        prog.current_item, prog.completed_files, prog.total_files
                    ))
                    .color(theme::TEXT_MUTED),
                );
                let ratio = if prog.total_files > 0 {
                    prog.completed_files as f32 / prog.total_files as f32
                } else if prog.total_bytes > 0 {
                    prog.downloaded_bytes as f32 / prog.total_bytes as f32
                } else {
                    0.0
                };
                ui.add(ProgressBar::new(ratio.clamp(0.0, 1.0)).show_percentage());
                if let Some(ref err) = prog.error {
                    ui.label(RichText::new(err).color(theme::DANGER));
                }
            });
        ui.add_space(8.0);
    }

    ui.horizontal(|ui| {
        ui.label(RichText::new("Launcher & JVM Log Stream").strong());
        if ui.button("Clear Logs").clicked() {
            app.logger.clear();
        }
    });

    ui.add_space(4.0);
    let entries = app.logger.snapshot();
    egui::Frame::group(ui.style())
        .fill(egui::Color32::from_rgb(8, 11, 16))
        .show(ui, |ui| {
            if entries.is_empty() {
                ui.label(RichText::new("No log entries yet.").color(theme::TEXT_MUTED));
            } else {
                for entry in entries.iter().rev().take(200) {
                    let color = match entry.level {
                        LogLevel::Error | LogLevel::JvmStderr => theme::DANGER,
                        LogLevel::Warn => theme::ACCENT_AMBER,
                        LogLevel::JvmStdout => theme::ACCENT_EMERALD,
                        LogLevel::Info => theme::TEXT_MUTED,
                    };
                    ui.label(
                        RichText::new(format!(
                            "[{}][{}] {}",
                            entry.timestamp.format("%H:%M:%S"),
                            entry.tag,
                            entry.message
                        ))
                        .monospace()
                        .size(12.0)
                        .color(color),
                    );
                }
            }
        });
}
