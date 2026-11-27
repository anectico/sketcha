pub struct Decoded {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    pub url: String,
}

pub enum Inbox {
    Pinch { phase: u8, dist: f32, x: f32, y: f32 },
    Image { key: u32, x: f32, y: f32 },
    Error(String),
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
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "board".into() } else { s }
}
