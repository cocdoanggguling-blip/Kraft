use crate::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Standard GLFW key codes forwarded to LWJGL inside Minecraft Java Edition.
pub mod glfw_keys {
    pub const KEY_SPACE: i32 = 32;
    pub const KEY_1: i32 = 49;
    pub const KEY_2: i32 = 50;
    pub const KEY_3: i32 = 51;
    pub const KEY_4: i32 = 52;
    pub const KEY_5: i32 = 53;
    pub const KEY_A: i32 = 65;
    pub const KEY_D: i32 = 68;
    pub const KEY_E: i32 = 69;
    pub const KEY_Q: i32 = 81;
    pub const KEY_S: i32 = 83;
    pub const KEY_T: i32 = 84;
    pub const KEY_W: i32 = 87;
    pub const KEY_ESCAPE: i32 = 256;
    pub const KEY_F3: i32 = 292;
    pub const KEY_F5: i32 = 294;
    pub const KEY_LEFT_SHIFT: i32 = 340;
    pub const KEY_LEFT_CONTROL: i32 = 341;
    pub const MOUSE_LEFT: i32 = -1;
    pub const MOUSE_RIGHT: i32 = -2;
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ButtonShape {
    Circle,
    RoundedRect,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TouchButton {
    pub id: String,
    pub label: String,
    /// Normalized screen center X (0.0 ..= 1.0)
    pub x: f32,
    /// Normalized screen center Y (0.0 ..= 1.0)
    pub y: f32,
    /// Normalized width relative to screen height (0.04 ..= 0.25)
    pub width: f32,
    /// Normalized height relative to screen height (0.04 ..= 0.25)
    pub height: f32,
    pub opacity: f32,
    pub shape: ButtonShape,
    /// Positive = GLFW key code, -1 = LMB, -2 = RMB
    pub keycode: i32,
    pub toggleable: bool,
    pub pass_through_drag: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JoystickConfig {
    pub enabled: bool,
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub deadzone: f32,
    pub opacity: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TouchLayout {
    pub id: String,
    pub name: String,
    pub joystick: JoystickConfig,
    pub buttons: Vec<TouchButton>,
}

impl TouchLayout {
    pub fn default_preset() -> Self {
        use glfw_keys::*;
        Self {
            id: "default".to_string(),
            name: "Standard Survival".to_string(),
            joystick: JoystickConfig {
                enabled: true,
                x: 0.14,
                y: 0.72,
                radius: 0.13,
                deadzone: 0.18,
                opacity: 0.72,
            },
            buttons: vec![
                btn("jump", "JUMP", 0.87, 0.76, 0.11, 0.11, ButtonShape::Circle, KEY_SPACE, false),
                btn("sneak", "SNEAK", 0.87, 0.56, 0.085, 0.085, ButtonShape::Circle, KEY_LEFT_SHIFT, true),
                btn("sprint", "RUN", 0.14, 0.48, 0.08, 0.075, ButtonShape::RoundedRect, KEY_LEFT_CONTROL, true),
                btn("atk", "ATK", 0.74, 0.68, 0.10, 0.10, ButtonShape::Circle, MOUSE_LEFT, false),
                btn("use", "USE", 0.74, 0.48, 0.10, 0.10, ButtonShape::Circle, MOUSE_RIGHT, false),
                btn("inv", "INV", 0.65, 0.88, 0.075, 0.075, ButtonShape::RoundedRect, KEY_E, false),
                btn("drop", "Q", 0.92, 0.36, 0.065, 0.065, ButtonShape::Circle, KEY_Q, false),
                btn("chat", "CHAT", 0.08, 0.10, 0.07, 0.06, ButtonShape::RoundedRect, KEY_T, false),
                btn("f3", "F3", 0.16, 0.10, 0.065, 0.06, ButtonShape::RoundedRect, KEY_F3, false),
                btn("f5", "F5", 0.24, 0.10, 0.065, 0.06, ButtonShape::RoundedRect, KEY_F5, false),
                btn("esc", "ESC", 0.93, 0.10, 0.07, 0.06, ButtonShape::RoundedRect, KEY_ESCAPE, false),
            ],
        }
    }

    pub fn pvp_claw_preset() -> Self {
        let mut layout = Self::default_preset();
        layout.id = "pvp_claw".to_string();
        layout.name = "PvP Four-Finger Claw".to_string();
        if let Some(atk) = layout.buttons.iter_mut().find(|b| b.id == "atk") {
            atk.x = 0.83;
            atk.y = 0.26;
            atk.width = 0.12;
            atk.height = 0.12;
        }
        if let Some(use_btn) = layout.buttons.iter_mut().find(|b| b.id == "use") {
            use_btn.x = 0.71;
            use_btn.y = 0.26;
        }
        layout
    }

    pub fn load_or_default(controls_dir: &Path, id: &str) -> Result<Self> {
        let path = controls_dir.join(format!("{id}.json"));
        if path.exists() {
            return Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?);
        }
        let preset = if id == "pvp_claw" {
            Self::pvp_claw_preset()
        } else {
            Self::default_preset()
        };
        preset.save(controls_dir)?;
        Ok(preset)
    }

    pub fn save(&self, controls_dir: &Path) -> Result<()> {
        std::fs::create_dir_all(controls_dir)?;
        let path = controls_dir.join(format!("{}.json", self.id));
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    /// Maps normalized joystick `(dx, dy)` in `-1.0..=1.0` to WASD GLFW key states.
    pub fn joystick_to_wasd(&self, dx: f32, dy: f32) -> [(i32, bool); 4] {
        let dz = self.joystick.deadzone;
        [
            (glfw_keys::KEY_W, dy < -dz),
            (glfw_keys::KEY_S, dy > dz),
            (glfw_keys::KEY_A, dx < -dz),
            (glfw_keys::KEY_D, dx > dz),
        ]
    }
}

fn btn(
    id: &str,
    label: &str,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    shape: ButtonShape,
    keycode: i32,
    toggleable: bool,
) -> TouchButton {
    TouchButton {
        id: id.to_string(),
        label: label.to_string(),
        x,
        y,
        width,
        height,
        opacity: 0.75,
        shape,
        keycode,
        toggleable,
        pass_through_drag: keycode == glfw_keys::MOUSE_LEFT || keycode == glfw_keys::MOUSE_RIGHT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joystick_deadzone_activates_expected_wasd_keys() {
        let layout = TouchLayout::default_preset();
        let keys = layout.joystick_to_wasd(0.0, -0.8);
        assert_eq!(keys[0], (glfw_keys::KEY_W, true));
        assert_eq!(keys[1], (glfw_keys::KEY_S, false));
        assert_eq!(keys[2], (glfw_keys::KEY_A, false));
        assert_eq!(keys[3], (glfw_keys::KEY_D, false));
    }
}
