use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Graphics renderer backends modeled on PojavLauncher's Android OpenGL/Vulkan translation layer.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum RendererBackend {
    /// GL4ES: OpenGL 2.1/3.x translated to OpenGL ES 2.0/3.0. Best general compatibility.
    #[default]
    Gl4es,
    /// VirGL: OpenGL 4.3+ via virgl_test_server socket.
    Virgl,
    /// Zink (Mesa Vulkan): Hardware Vulkan-to-OpenGL 4.6 for modern GPUs & Iris shaders.
    Zink,
    /// ANGLE: OpenGL ES over Vulkan backend.
    Angle,
}

impl RendererBackend {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Gl4es => "GL4ES (OpenGL ES 3.0)",
            Self::Virgl => "VirGL (OpenGL 4.3)",
            Self::Zink => "Zink (Mesa Vulkan GL 4.6)",
            Self::Angle => "ANGLE (Vulkan ES)",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Gl4es => "High compatibility OpenGL translation for Adreno, Mali, and PowerVR GPUs.",
            Self::Virgl => "Desktop OpenGL 4.3 translation via VirGL renderer server for older shader packs.",
            Self::Zink => "Hardware Vulkan-backed OpenGL 4.6 via Mesa Zink; recommended for Sodium + Iris.",
            Self::Angle => "Google ANGLE OpenGL ES over Vulkan translation for stability on newer drivers.",
        }
    }

    pub fn shared_library(self) -> &'static str {
        match self {
            Self::Gl4es => "libgl4es_114.so",
            Self::Virgl => "libvirgl_test_server.so",
            Self::Zink => "libGL_zink.so",
            Self::Angle => "libEGL_angle.so",
        }
    }

    pub fn all() -> &'static [RendererBackend] {
        &[Self::Gl4es, Self::Virgl, Self::Zink, Self::Angle]
    }

    /// Environment variables exported to the `:game` JVM process before LWJGL initializes.
    pub fn env_vars(self) -> BTreeMap<&'static str, &'static str> {
        let mut map = BTreeMap::new();
        match self {
            Self::Gl4es => {
                map.insert("POJAV_RENDERER", "opengles2");
                map.insert("LIBGL_ES", "3");
                map.insert("LIBGL_MIPMAP", "3");
                map.insert("LIBGL_NORMALIZE", "1");
                map.insert("LIBGL_NOINTOVLHACK", "1");
            }
            Self::Virgl => {
                map.insert("POJAV_RENDERER", "virgl");
                map.insert("GALLIUM_DRIVER", "virpipe");
                map.insert("MESA_GL_VERSION_OVERRIDE", "4.3");
                map.insert("MESA_GLSL_VERSION_OVERRIDE", "430");
            }
            Self::Zink => {
                map.insert("POJAV_RENDERER", "vulkan_zink");
                map.insert("MESA_LOADER_DRIVER_OVERRIDE", "zink");
                map.insert("GALLIUM_DRIVER", "zink");
                map.insert("MESA_GL_VERSION_OVERRIDE", "4.6");
                map.insert("MESA_GLSL_VERSION_OVERRIDE", "460");
            }
            Self::Angle => {
                map.insert("POJAV_RENDERER", "opengles3_angle");
                map.insert("LIBGL_ES", "3");
                map.insert("ANGLE_DEFAULT_PLATFORM", "vulkan");
            }
        }
        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zink_exports_vulkan_gallium_driver() {
        let env = RendererBackend::Zink.env_vars();
        assert_eq!(env.get("GALLIUM_DRIVER"), Some(&"zink"));
        assert_eq!(env.get("POJAV_RENDERER"), Some(&"vulkan_zink"));
    }
}
