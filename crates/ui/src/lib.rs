pub mod app;
pub mod audio;
pub mod hookpad;
pub mod matrix;

pub use app::WuerfelApp;

#[cfg(target_os = "android")]
fn android_log_error(msg: &str) {
    use std::ffi::CString;
    extern "C" {
        fn __android_log_write(
            prio: std::os::raw::c_int,
            tag: *const std::os::raw::c_char,
            text: *const std::os::raw::c_char,
        ) -> std::os::raw::c_int;
    }
    const ANDROID_LOG_ERROR: std::os::raw::c_int = 6;
    if let (Ok(tag), Ok(text)) = (CString::new("Wuerfel"), CString::new(msg)) {
        unsafe {
            __android_log_write(ANDROID_LOG_ERROR, tag.as_ptr(), text.as_ptr());
        }
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub fn android_main(app: android_activity::AndroidApp) {
    use std::sync::Arc;
    use winit::platform::android::EventLoopBuilderExtAndroid;

    std::panic::set_hook(Box::new(|info| {
        android_log_error(&format!("Wuerfel panic: {info}"));
    }));

    // Request mobile-safe wgpu limits clamped to the tablet's actual GPU adapter limits
    // (eframe's default requests desktop Vulkan limits + 8192 textures, which fails on many Android GPUs).
    let mut wgpu_options = eframe::egui_wgpu::WgpuConfiguration::default();
    wgpu_options.device_descriptor = Arc::new(|adapter| {
        let limits = eframe::wgpu::Limits::downlevel_webgl2_defaults()
            .using_resolution(adapter.limits());
        eframe::wgpu::DeviceDescriptor {
            label: Some("wuerfel android wgpu device"),
            required_features: eframe::wgpu::Features::default(),
            required_limits: limits,
            memory_hints: eframe::wgpu::MemoryHints::MemoryUsage,
        }
    });

    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        wgpu_options,
        run_and_return: false,
        depth_buffer: 0,
        stencil_buffer: 0,
        multisampling: 0,
        event_loop_builder: Some(Box::new(move |builder| {
            builder.with_android_app(app);
        })),
        ..Default::default()
    };

    if let Err(err) = eframe::run_native(
        "Wuerfel",
        options,
        Box::new(|cc| {
            cc.egui_ctx
                .options_mut(|o| o.theme_preference = egui::ThemePreference::Dark);
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(WuerfelApp::new(cc)))
        }),
    ) {
        android_log_error(&format!("eframe::run_native error: {err}"));
    }
}
