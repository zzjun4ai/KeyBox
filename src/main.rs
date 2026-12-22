#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(feature = "mimalloc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod appearance;
mod bridge;
mod dav;
mod i18n;
mod icons;
mod infra;
mod migration;
mod model;
mod store;
mod ui;
mod vault;

use gpui_kit::*;
#[cfg(any(debug_assertions, feature = "native-acceptance"))]
use infra::paths::APP_IDENTIFIER;
use infra::paths::{AppPaths, WindowState, APP_SLUG};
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
    let (paths, store) = if let Some(dir) = &smoke_dir {
        let p = AppPaths::from_unified_root(
            APP_IDENTIFIER.to_string(),
            dir.path().to_path_buf(),
            true,
        )
        .expect("无法初始化测试目录");
        let s = store::Store::open_in(dir.path().to_path_buf());
        (p, s)
    } else {
        let p = AppPaths::resolve(APP_SLUG).expect("无法解析应用数据目录");
        let s = store::Store::open_in(p.root_dir.clone());
        (p, s)
    };

    #[cfg(not(any(debug_assertions, feature = "native-acceptance")))]
    let (paths, store) = {
        let p = AppPaths::resolve(APP_SLUG).expect("无法解析应用数据目录");
        let s = store::Store::open_in(p.root_dir.clone());
        (p, s)
    };

    infra::telemetry::init_telemetry(&paths.logs_dir);
    let _tokio_handle = bridge::tokio_bridge::init_tokio_bridge();
    tracing::info!(
        app_id = %paths.app_id,
        version = env!("CARGO_PKG_VERSION"),
        portable = paths.is_portable,
        "Starting KeyBox"
    );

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

    let window_state_file = paths.window_state_file();
    let saved_win = WindowState::load(&window_state_file);

    gpui_kit::application()
        .with_assets(ui::assets::KeyBoxAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            ui::theme::init_zzjun4ai_theme(paths.themes_dir.clone(), cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            ui::keymap::register_default_keybindings(cx);

            let bounds = Bounds::centered(None, size(px(saved_win.width), px(saved_win.height)), cx);
            let window_bounds = if saved_win.maximized {
                WindowBounds::Maximized(bounds)
            } else {
                WindowBounds::Windowed(bounds)
            };
            let options = WindowOptions {
                window_bounds: Some(window_bounds),
                window_min_size: Some(size(px(760.0), px(520.0))),
                titlebar: Some(TitlebarOptions {
                    title: Some("KeyBox".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(9.0), px(9.0))),
                }),
                ..Default::default()
            };

            let store = store.clone();
            let paths = paths.clone();
            gpui_kit::open_window(options, cx, move |window, cx| {
                let view = cx.new(|cx| ui::KeyBoxApp::new_with_paths(store, paths, window, cx));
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
