pub mod app;
pub mod screens;
pub mod theme;

use app::KraftrApp;
use kraftr_core::launch::LaunchPlan;
use std::path::PathBuf;

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn android_main(app: winit::platform::android::activity::AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("KraftrUI"),
    );

    let data_root = app
        .internal_data_path()
        .unwrap_or_else(|| PathBuf::from("/data/local/tmp/kraftr"))
        .join("kraftr");

    let native_options = eframe::NativeOptions {
        android_app: Some(app),
        ..Default::default()
    };

    let _ = eframe::run_native(
        "Kraftr",
        native_options,
        Box::new(move |cc| {
            theme::apply_theme(&cc.egui_ctx);
            Ok(Box::new(KraftrApp::new(data_root)))
        }),
    );
}

/// Calls Kotlin `MainActivity.launchMinecraftActivity(String launchPlanJson, String touchLayoutJson)`
/// via JNI so Minecraft Java Edition runs in the isolated `:game` Android process.
pub fn dispatch_android_game_launch(
    plan: &LaunchPlan,
    touch_layout_json: &str,
) -> std::result::Result<(), String> {
    let plan_json = serde_json::to_string(plan).map_err(|e| e.to_string())?;

    #[cfg(target_os = "android")]
    {
        use jni::objects::{JObject, JValue};
        let ctx = ndk_context::android_context();
        let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| e.to_string())?;
        let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
        let activity = unsafe { JObject::from_raw(ctx.context().cast()) };

        let j_plan = env.new_string(&plan_json).map_err(|e| e.to_string())?;
        let j_layout = env.new_string(touch_layout_json).map_err(|e| e.to_string())?;

        env.call_method(
            &activity,
            "launchMinecraftActivity",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            &[JValue::Object(&j_plan), JValue::Object(&j_layout)],
        )
        .map_err(|e| format!("JNI launchMinecraftActivity failed: {e}"))?;
        Ok(())
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = (plan_json, touch_layout_json);
        Ok(())
    }
}
