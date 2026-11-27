#![cfg_attr(target_family = "wasm", no_main)]

mod app;
mod demo;
mod fonts;
mod math;
mod paint;
mod rough;
mod scene;
mod storage;
mod svg;
mod templates;
mod text;
mod theme;
mod ui;
mod web;

use gpui::{App, WindowOptions, prelude::*};
use std::borrow::Cow;

fn load_fonts(cx: &App) {
    let fonts = fonts::FONTS.iter().map(|f| Cow::Borrowed(f.data)).collect();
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

fn run(app: gpui::Application) {
    app.run(|cx| {
        load_fonts(cx);
        cx.open_window(
            WindowOptions { focus: true, ..Default::default() },
            |window, cx| cx.new(|cx| app::Whiteboard::new(window, cx)),
        )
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
