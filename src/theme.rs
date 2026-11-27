//! Light/dark theming. Colours are authored for the light theme; in dark mode UI chrome
//! maps to a hand-picked dark palette and canvas content keeps its hue but inverts its
//! lightness (so black ink turns light and pastel fills turn deep).

use std::sync::atomic::{AtomicBool, Ordering};

static DARK: AtomicBool = AtomicBool::new(false);

pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

pub fn set_dark(on: bool) {
    DARK.store(on, Ordering::Relaxed);
}

/// Canvas background.
pub fn bg() -> u32 {
    if is_dark() { 0x121214 } else { 0xffffff }
}

/// UI chrome colour (islands, text, buttons).
pub fn ui(c: u32) -> u32 {
    if !is_dark() {
        return c;
    }
    match c {
        0xffffff => 0x232329,
        0xececf4 => 0x34343e,
        0x1b1b1f => 0xe4e4ea,
        0x8b8b9a => 0x9c9cab,
        0xe0dfff => 0x3f3d6e,
        0xf6f6f9 => 0x2d2d35,
        0xf1f0ff | 0xeceaff => 0x37355c,
        0xd9d6ff => 0x4b4883,
        0x3b38a0 | 0x4a47b1 => 0xcdcbff,
        0xdedee6 => 0x484852,
        0xb4d5fe => 0x2d5282,
        0x2b2b33 => 0x3b3b46,
        0xffe3e3 => 0x5c2a2a,
        0xc92a2a => 0xff8f8f,
        0xe03131 => 0xff6b6b,
        0x343a40 => 0xdee2e6,
        0xadb5bd => 0x6c737a,
        c => canvas(c),
    }
}

/// Canvas content colour: same hue, inverted lightness.
pub fn canvas(c: u32) -> u32 {
    if !is_dark() {
        return c;
    }
    let (h, s, l) = to_hsl(c);
    from_hsl(h, s, 0.07 + (1.0 - l) * 0.86)
}

fn to_hsl(c: u32) -> (f32, f32, f32) {
    let r = ((c >> 16) & 0xff) as f32 / 255.0;
    let g = ((c >> 8) & 0xff) as f32 / 255.0;
    let b = (c & 0xff) as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if max - min < 1e-6 {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } / 6.0;
    (h, s, l)
}

fn from_hsl(h: f32, s: f32, l: f32) -> u32 {
    let to = |v: f32| ((v.clamp(0.0, 1.0) * 255.0).round() as u32) & 0xff;
    if s <= 0.0 {
        let v = to(l);
        return v << 16 | v << 8 | v;
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let hue = |mut t: f32| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    to(hue(h + 1.0 / 3.0)) << 16 | to(hue(h)) << 8 | to(hue(h - 1.0 / 3.0))
}
