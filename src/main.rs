#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod appearance;
mod dav;
mod i18n;
mod migration;
mod model;
mod store;
mod ui;
mod vault;

use gpui_kit::*;
use std::sync::Arc;

fn main() {
    let acceptance_available = cfg!(any(debug_assertions, feature = "native-acceptance"));
    if std::env::args().any(|a| a == "--native-acceptance-check") {
        if !acceptance_available {
            std::process::exit(2);
        }
        println!("KEYBOX_NATIVE_ACCEPTANCE=1");
        return;
    }
    if !acceptance_available && std::env::args().any(|a| a == "--input-smoke-test") {
        std::process::exit(2);
    }
    #[cfg(any(debug_assertions, feature = "native-acceptance"))]
    let smoke_dir = std::env::args()
        .any(|a| a == "--input-smoke-test")
        .then(|| tempfile::tempdir().expect("test directory"));
    #[cfg(any(debug_assertions, feature = "native-acceptance"))]
    let store = if let Some(dir) = &smoke_dir {
        store::Store::open_in(dir.path().to_path_buf())
    } else {
        store::Store::open_default()
    };
    #[cfg(not(any(debug_assertions, feature = "native-acceptance")))]
    let store = store::Store::open_default();
    let store = Arc::new(store.expect("无法启动 KeyBox"));
    #[cfg(any(debug_assertions, feature = "native-acceptance"))]
    if smoke_dir.is_some() && std::env::args().any(|a| a == "--existing-vault") {
        store
            .open_vault(
                if std::env::args().any(|a| a == "--chinese-vault") {
                    "测试1234"
                } else {
                    "fixture123"
                }
                .into(),
                true,
            )
            .unwrap();
        store.lock_vault().unwrap();
    }

    #[cfg(any(debug_assertions, feature = "native-acceptance"))]
    let smoke_mode = smoke_dir.is_some();

    gpui_kit::application()
        .with_assets(ui::assets::KeyBoxAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            ui::bind_keys(cx);

            let bounds = Bounds::centered(None, size(px(1200.0), px(780.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(760.0), px(520.0))),
                titlebar: Some(TitlebarOptions {
                    title: Some("KeyBox".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(9.0), px(9.0))),
                }),
                ..Default::default()
            };

            let store = store.clone();
            gpui_kit::open_window(options, cx, move |window, cx| {
                let view = cx.new(|cx| ui::KeyBoxApp::new(store, window, cx));
                #[cfg(any(debug_assertions, feature = "native-acceptance"))]
                if smoke_mode {
                    let probe = view.clone();
                    cx.spawn(async move |cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_secs(20))
                            .await;
                        cx.update(|cx| {
                            let passed = probe.read(cx).smoke_input_matches(
                                cx,
                                std::env::args().any(|a| a == "--submit-smoke"),
                            );
                            println!("NATIVE_INPUT_SMOKE={passed}");
                            cx.quit();
                        });
                    })
                    .detach();
                }
                view
            })
            .detach_and_log_err(cx);
        });
}
