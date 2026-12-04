pub struct Decoded {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    pub url: String,
}

#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub enum Inbox {
    Pinch { phase: u8, dist: f32, x: f32, y: f32 },
    Image { key: u32, x: f32, y: f32 },
    Error(String),
    Board(String),
    TemplateLink(String),
    BoardLink(String),
}

#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub enum FileSave {
    Saved(String),
    Cancelled,
    Failed,
}

thread_local! {
    static NOTICES: std::cell::RefCell<Vec<String>> = Default::default();
}

pub fn notify(msg: &str) {
    NOTICES.with_borrow_mut(|n| n.push(msg.to_string()));
}

fn take_notices() -> impl Iterator<Item = Inbox> {
    NOTICES.with_borrow_mut(std::mem::take).into_iter().map(Inbox::Error)
}

#[cfg(target_family = "wasm")]
mod wasm;
#[cfg(target_family = "wasm")]
pub use wasm::*;

#[cfg(not(target_family = "wasm"))]
mod native;
#[cfg(not(target_family = "wasm"))]
pub use native::*;

pub fn file_stem(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .take(80)
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "board".into() } else { s }
}
