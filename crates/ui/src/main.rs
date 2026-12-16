use wuerfel_ui::WuerfelApp;

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
const MOZART_ICON_PNG: &[u8] = include_bytes!("../../../android/icon_master_512.png");

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1240.0, 820.0])
        .with_min_inner_size([900.0, 620.0])
        .with_title("Wuerfel — Mozart's Combinatorial & AI Composition Studio");
    if let Ok(icon) = eframe::icon_data::from_png_bytes(MOZART_ICON_PNG) {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Wuerfel",
        options,
        Box::new(|cc| {
            cc.egui_ctx
                .options_mut(|o| o.theme_preference = egui::ThemePreference::Dark);
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(WuerfelApp::new(cc)))
        }),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;
    wasm_bindgen_futures::spawn_local(async {
        let document = web_sys::window()
            .expect("No window")
            .document()
            .expect("No document");
        let canvas = document
            .get_element_by_id("wuerfel_canvas")
            .expect("Failed to find #wuerfel_canvas")
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .expect("#wuerfel_canvas is not a canvas");

        let web_options = eframe::WebOptions::default();
        let _ = eframe::WebRunner::new()
            .start(
                canvas,
                web_options,
                Box::new(|cc| {
                    cc.egui_ctx
                        .options_mut(|o| o.theme_preference = egui::ThemePreference::Dark);
                    cc.egui_ctx.set_visuals(egui::Visuals::dark());
                    Ok(Box::new(WuerfelApp::new(cc)))
                }),
            )
            .await;
    });
}

#[cfg(target_os = "android")]
fn main() {}
