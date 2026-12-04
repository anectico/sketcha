#![cfg_attr(target_family = "wasm", no_main)]

mod app;
mod content;
mod math;
mod model;
mod platform;
mod render;
mod storage;
mod ui;

use gpui::{App, WindowOptions, prelude::*};
use std::borrow::Cow;

fn load_fonts(cx: &App) {
    let fonts = render::fonts::FONTS.iter().map(|f| Cow::Borrowed(f.data)).collect();
    if let Err(err) = cx.text_system().add_fonts(fonts) {
        log_error(&format!("failed to load fonts: {err:#}"));
    }
}

#[cfg(target_family = "wasm")]
fn log_error(msg: &str) {
    web_sys::console::error_1(&msg.into());
}

#[cfg(not(target_family = "wasm"))]
fn log_error(msg: &str) {
    eprintln!("{msg}");
}

#[cfg(target_family = "wasm")]
fn window_options(_cx: &App) -> WindowOptions {
    WindowOptions { focus: true, ..Default::default() }
}

#[cfg(not(target_family = "wasm"))]
fn window_options(cx: &App) -> WindowOptions {
    use gpui::{Bounds, TitlebarOptions, WindowBounds, px, size};
    WindowOptions {
        focus: true,
        titlebar: Some(TitlebarOptions { title: Some("Sketcha".into()), ..Default::default() }),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1280.), px(820.)), cx))),
        window_min_size: Some(size(px(720.), px(480.))),
        app_id: Some("cc.sketcha.Sketcha".into()),
        ..Default::default()
    }
}

#[cfg(target_family = "wasm")]
fn install_desktop_integration(_cx: &mut App) {}

#[cfg(not(target_family = "wasm"))]
fn install_desktop_integration(cx: &mut App) {
    app::menu::install(cx);
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
}

#[cfg(target_family = "wasm")]
fn listen_for_opened_files(app: gpui::Application) -> gpui::Application {
    app
}

#[cfg(not(target_family = "wasm"))]
fn listen_for_opened_files(app: gpui::Application) -> gpui::Application {
    app.on_open_urls(platform::open_urls);
    app
}

fn run(app: gpui::Application) {
    listen_for_opened_files(app).with_assets(render::icons::Assets).run(|cx| {
        load_fonts(cx);
        install_desktop_integration(cx);
        cx.open_window(window_options(cx), |window, cx| cx.new(|cx| app::Whiteboard::new(window, cx)))
            .expect("failed to open window");
        cx.activate(true);
    });
}

#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    gpui_platform::web_init();
    run(gpui_platform::single_threaded_web());
}

#[cfg(not(target_family = "wasm"))]
fn main() {
    run(gpui_platform::application());
}
