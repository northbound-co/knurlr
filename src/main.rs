#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Knurlr: one-click part generators for Plasticity.

mod app;
mod generator;
mod look;
mod plasticity;
mod view3d;

use gpui_kit::component::{Theme, ThemeMode, TitleBar};
use gpui_kit::*;

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            look::load_fonts(cx).expect("the built-in fonts should load");
            app::paint_theme(cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(1000.), px(720.)), cx)),
                window_min_size: Some(size(px(760.), px(520.))),
                ..TitleBar::window_options()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                window.set_window_title("Knurlr");
                cx.new(|cx| app::Knurlr::new(window, cx))
            })
            .detach_and_log_err(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
        });
}
