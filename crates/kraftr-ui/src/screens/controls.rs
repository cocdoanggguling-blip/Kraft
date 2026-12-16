use crate::app::KraftrApp;
use crate::theme;
use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, Ui};
use kraftr_core::controls::{glfw_keys, ButtonShape, TouchButton, TouchLayout};

pub fn render(app: &mut KraftrApp, ui: &mut Ui) {
    ui.heading("Touch Controls Editor");
    ui.add_space(4.0);

    ui.horizontal_wrapped(|ui| {
        if ui.button("Standard Preset").clicked() {
            app.touch_layout = TouchLayout::default_preset();
        }
        if ui.button("PvP Claw Preset").clicked() {
            app.touch_layout = TouchLayout::pvp_claw_preset();
        }
        if ui.button("Add Hotbar Button").clicked() {
            let idx = app.touch_layout.buttons.len() + 1;
            app.touch_layout.buttons.push(TouchButton {
                id: format!("custom_{idx}"),
                label: "HB1".to_string(),
                x: 0.5,
                y: 0.5,
                width: 0.08,
                height: 0.08,
                opacity: 0.75,
                shape: ButtonShape::RoundedRect,
                keycode: glfw_keys::KEY_1,
                toggleable: false,
                pass_through_drag: false,
            });
            app.selected_control_id = Some(format!("custom_{idx}"));
        }
        if ui
            .button(RichText::new("Save Layout").strong().color(Color32::WHITE))
            .clicked()
        {
            let _ = app.touch_layout.save(&app.paths.controls_dir());
            if let Some(p) = app.profiles.active_profile_mut() {
                p.touch_layout_id = app.touch_layout.id.clone();
                let _ = app.profiles.save(&app.paths.profiles_file());
            }
        }
    });

    ui.add_space(8.0);

    // Interactive 16:9 drag-and-drop canvas
    let avail_w = ui.available_width().min(720.0);
    let canvas_size = egui::vec2(avail_w, avail_w * 9.0 / 16.0);
    let (rect, _resp) = ui.allocate_exact_size(canvas_size, Sense::hover());

    ui.painter()
        .rect_filled(rect, 8.0, Color32::from_rgb(10, 14, 20));
    ui.painter()
        .rect_stroke(rect, 8.0, Stroke::new(1.0, theme::BORDER_HAIRLINE), egui::StrokeKind::Inside);

    // Joystick handle
    if app.touch_layout.joystick.enabled {
        let jpos = Pos2::new(
            rect.left() + app.touch_layout.joystick.x * rect.width(),
            rect.top() + app.touch_layout.joystick.y * rect.height(),
        );
        let jrad = app.touch_layout.joystick.radius * rect.height();
        let jrect = Rect::from_center_size(jpos, egui::vec2(jrad * 2.0, jrad * 2.0));
        let jresp = ui.interact(jrect, ui.id().with("joy"), Sense::drag());
        if jresp.dragged() {
            let delta = jresp.drag_delta();
            app.touch_layout.joystick.x =
                (app.touch_layout.joystick.x + delta.x / rect.width()).clamp(0.06, 0.94);
            app.touch_layout.joystick.y =
                (app.touch_layout.joystick.y + delta.y / rect.height()).clamp(0.08, 0.92);
        }
        ui.painter().circle_stroke(
            jpos,
            jrad,
            Stroke::new(2.0, theme::ACCENT_EMERALD),
        );
        ui.painter()
            .circle_filled(jpos, jrad * 0.35, Color32::from_rgba_unmultiplied(22, 163, 74, 150));
    }

    // Draggable buttons
    for btn in &mut app.touch_layout.buttons {
        let center = Pos2::new(
            rect.left() + btn.x * rect.width(),
            rect.top() + btn.y * rect.height(),
        );
        let size = egui::vec2(btn.width * rect.height(), btn.height * rect.height());
        let brect = Rect::from_center_size(center, size);
        let bresp = ui.interact(brect, ui.id().with(&btn.id), Sense::click_and_drag());
        if bresp.clicked() {
            app.selected_control_id = Some(btn.id.clone());
        }
        if bresp.dragged() {
            app.selected_control_id = Some(btn.id.clone());
            let d = bresp.drag_delta();
            btn.x = (btn.x + d.x / rect.width()).clamp(0.04, 0.96);
            btn.y = (btn.y + d.y / rect.height()).clamp(0.05, 0.95);
        }

        let is_selected = app.selected_control_id.as_deref() == Some(&btn.id);
        let stroke_color = if is_selected {
            theme::ACCENT_AMBER
        } else {
            theme::TEXT_MUTED
        };
        let alpha = (btn.opacity * 200.0).clamp(30.0, 230.0) as u8;
        let fill = Color32::from_rgba_unmultiplied(30, 41, 59, alpha);

        match btn.shape {
            ButtonShape::Circle => {
                ui.painter().circle_filled(center, size.x * 0.5, fill);
                ui.painter()
                    .circle_stroke(center, size.x * 0.5, Stroke::new(1.5, stroke_color));
            }
            ButtonShape::RoundedRect => {
                ui.painter().rect_filled(brect, 8.0, fill);
                ui.painter()
                    .rect_stroke(brect, 8.0, Stroke::new(1.5, stroke_color), egui::StrokeKind::Inside);
            }
        }
        ui.painter().text(
            center,
            egui::Align2::CENTER_CENTER,
            &btn.label,
            egui::FontId::proportional(11.0),
            Color32::WHITE,
        );
    }

    // Selected button inspector
    if let Some(sel_id) = app.selected_control_id.clone() {
        if let Some(btn) = app.touch_layout.buttons.iter_mut().find(|b| b.id == sel_id) {
            ui.add_space(10.0);
            egui::Frame::group(ui.style())
                .fill(theme::BG_SURFACE)
                .show(ui, |ui| {
                    ui.label(RichText::new(format!("Editing Button: {}", btn.label)).strong());
                    ui.horizontal(|ui| {
                        ui.label("Label:");
                        ui.text_edit_singleline(&mut btn.label);
                        ui.checkbox(&mut btn.toggleable, "Toggleable");
                    });
                    ui.add(egui::Slider::new(&mut btn.width, 0.04..=0.20).text("Size"));
                    btn.height = btn.width;
                    ui.add(egui::Slider::new(&mut btn.opacity, 0.2..=1.0).text("Opacity"));
                });
        }
    }
}
