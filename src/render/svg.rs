use crate::app::{HAND_FONT, MONO_FONT, UI_FONT};
use crate::storage::Files;
use crate::render::fonts::FONTS;
use crate::math::MathLayout;
use crate::render::paint::math_font;
use crate::render::rough::{self, Seg};
use crate::model::scene::*;
use crate::model::text::{CODE_BG, CODE_FG, Mark, RichText, highlight_code_line};
use gpui::{Font, FontStyle, FontWeight, font};
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;
use std::rc::Rc;

pub trait TextMetrics {
    fn width(&mut self, text: &str, font: &Font, size: f32) -> f32;
    fn ascent_descent(&mut self, font: &Font, size: f32) -> (f32, f32);
}

pub struct Export {
    pub svg: String,
    pub width: f32,
    pub height: f32,
    pub count: usize,
}

const PAD: f32 = 32.0;

fn hex(c: u32) -> String {
    format!("#{:06x}", c & 0xffffff)
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c if (c as u32) < 0x20 && c != '\t' => {}
            '\u{fffe}' | '\u{ffff}' => {}
            c => o.push(c),
        }
    }
    o
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

const CLIP_ID_SLOT: char = '\u{1}';

fn content_hash(s: &str) -> u32 {
    s.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

fn path_d(segs: &[Seg], o: V2) -> String {
    let mut d = String::new();
    for s in segs {
        let _ = match *s {
            Seg::Move(p) => write!(d, "M{:.1} {:.1}", p.x + o.x, p.y + o.y),
            Seg::Line(p) => write!(d, "L{:.1} {:.1}", p.x + o.x, p.y + o.y),
            Seg::Quad { ctrl, to } => {
                write!(d, "Q{:.1} {:.1} {:.1} {:.1}", ctrl.x + o.x, ctrl.y + o.y, to.x + o.x, to.y + o.y)
            }
        };
    }
    d
}

struct Writer<'a> {
    out: String,
    o: V2,
    m: &'a mut dyn TextMetrics,
    used: BTreeSet<(&'static str, bool)>,
    clips: usize,
}

impl Writer<'_> {
    fn font_attrs(&mut self, f: &Font) -> String {
        let family: &'static str = FONTS
            .iter()
            .map(|ff| ff.family)
            .find(|fam| *fam == f.family.as_ref())
            .unwrap_or("sans-serif");
        let italic = f.style == FontStyle::Italic;
        self.used.insert((family, italic));
        format!(
            "font-family=\"{family}\" font-weight=\"{}\"{}",
            f.weight.0 as u32,
            if italic { " font-style=\"italic\"" } else { "" }
        )
    }

    fn fit_with_ellipsis(&mut self, text: &str, f: &Font, size: f32, room: f32) -> String {
        if self.m.width(text, f, size) <= room {
            return text.to_string();
        }
        let chars: Vec<char> = text.chars().collect();
        let with_ellipsis = |n: usize| -> String { chars[..n].iter().chain(std::iter::once(&'…')).collect() };
        let (mut lo, mut hi) = (0, chars.len());
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if self.m.width(&with_ellipsis(mid), f, size) <= room { lo = mid } else { hi = mid - 1 }
        }
        with_ellipsis(lo)
    }

    #[allow(clippy::too_many_arguments)]
    fn highlight_paths(&self, spans: &[(f32, f32, u32)], top: f32, h: f32) -> String {
        let mut paths = String::new();
        for (x0, x1, c) in spans {
            let outline = crate::render::rough::marker_outline(*x0, *x1, top, h, crate::render::rough::marker_seed(*x0, top));
            let d: Vec<String> = outline.iter().map(|p| format!("{:.1},{:.1}", p.x + self.o.x, p.y + self.o.y)).collect();
            let _ = writeln!(paths, r#"<path d="M{}Z" fill="{}"/>"#, d.join(" L"), hex(*c));
        }
        paths
    }

    fn run(&mut self, text: &str, f: &Font, size: f32, x: f32, y: f32, color: u32, alpha: f32) -> f32 {
        let w = self.m.width(text, f, size);
        let (ox, oy) = (self.o.x, self.o.y);
        if !text.trim().is_empty() {
            let attrs = self.font_attrs(f);
            let _ = writeln!(
                self.out,
                r#"<text x="{:.1}" y="{:.1}" font-size="{:.2}" {attrs} fill="{}"{} xml:space="preserve">{}</text>"#,
                x + ox,
                y + oy,
                size,
                hex(color),
                if alpha < 1.0 { format!(" fill-opacity=\"{alpha:.2}\"") } else { String::new() },
                esc(text)
            );
        }
        w
    }

    fn rich_text(&mut self, t: &RichText, origin: V2, family: &'static str, fs: f32, base: u32, alpha: f32, code: bool, force_bold: bool) {
        let lh = fs * TEXT_LINE_HEIGHT;
        for (li, line) in t.lines().iter().enumerate() {
            let chars = &t.chars[line.clone()];
            let s: String = chars.iter().collect();
            let colors: Vec<Option<u32>> = if code {
                let mut per_byte = vec![None; s.len()];
                for (r, c) in highlight_code_line(&s) {
                    per_byte[r].iter_mut().for_each(|b| *b = Some(c));
                }
                s.char_indices().map(|(b, _)| per_byte[b]).collect()
            } else {
                Vec::new()
            };
            let style_at = |i: usize| -> Mark {
                let m = t.marks[line.start + i];
                if code { Mark { color: colors[i], highlight: None, bold: m.bold } } else { m }
            };
            let top = origin.y + li as f32 * lh;
            let line_start = self.out.len();
            let mut spans: Vec<(f32, f32, u32)> = Vec::new();
            let mut x = origin.x;
            let mut i = 0;
            while i < chars.len() {
                let m = style_at(i);
                let start = i;
                while i < chars.len() && style_at(i) == m {
                    i += 1;
                }
                let text: String = chars[start..i].iter().collect();
                let mut f = font(family);
                if m.bold || force_bold {
                    f.weight = FontWeight::BOLD;
                }
                let (asc, desc) = self.m.ascent_descent(&f, fs);
                let baseline = top + lh / 2.0 + (asc - desc) / 2.0;
                let x0 = x;
                x += self.run(&text, &f, fs, x, baseline, m.color.unwrap_or(base), alpha);
                if let Some(c) = m.highlight {
                    match spans.last_mut() {
                        Some(span) if span.1 == x0 && span.2 == c => span.1 = x,
                        _ => spans.push((x0, x, c)),
                    }
                }
            }
            let paths = self.highlight_paths(&spans, top, lh);
            self.out.insert_str(line_start, &paths);
        }
    }

    fn frame_label(&mut self, el: &Element) {
        let r = el.frame_label_rect();
        let f = font(UI_FONT);
        let (asc, desc) = self.m.ascent_descent(&f, FRAME_LABEL_FS);
        let base = r.min.y + r.size().y / 2.0 + (asc - desc) / 2.0;
        let room = el.bounds().size().x.max(60.0) - 2.0;
        let label = self.fit_with_ellipsis(&el.text.to_string(), &f, FRAME_LABEL_FS, room);
        self.run(&label, &f, FRAME_LABEL_FS, r.min.x + 2.0, base, 0x6c6c80, el.style.opacity);
    }

    fn math(&mut self, l: &MathLayout, origin: V2, color: u32, alpha: f32) {
        for g in &l.glyphs {
            let f = math_font(g.font);
            let c = if g.error { 0xe03131 } else { color };
            self.run(&g.text, &f, g.size, origin.x + g.x, origin.y + g.y, c, alpha);
        }
        let o = self.o + origin;
        for (a, b) in &l.rules {
            let _ = writeln!(
                self.out,
                r#"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="{}"/>"#,
                a.x + o.x,
                a.y + o.y,
                (b.x - a.x).max(0.5),
                (b.y - a.y).max(0.5),
                hex(color)
            );
        }
        for (pts, w) in &l.paths {
            let p: Vec<String> = pts.iter().map(|q| format!("{:.2},{:.2}", q.x + o.x, q.y + o.y)).collect();
            let _ = writeln!(
                self.out,
                r#"<polyline points="{}" fill="none" stroke="{}" stroke-width="{:.2}" stroke-linecap="round" stroke-linejoin="round"/>"#,
                p.join(" "),
                hex(color),
                w
            );
        }
    }
}

pub fn export(
    doc: &Doc,
    only: Option<&[u64]>,
    math: &HashMap<u64, (u64, Rc<MathLayout>)>,
    files: &Files,
    m: &mut dyn TextMetrics,
) -> Option<Export> {
    let els: Vec<&Element> = doc
        .paint_order()
        .into_iter()
        .map(|i| &doc.elements[i])
        .filter(|e| only.is_none_or(|ids| ids.contains(&e.id)))
        .collect();
    let bounds = els
        .iter()
        .map(|e| {
            let b = rough::ink_bounds(e);
            if e.shape == Shape::Frame { b.union(&e.frame_label_rect()) } else { b }
        })
        .reduce(|a, b| a.union(&b))?;
    let size = bounds.size() + v2(PAD * 2.0, PAD * 2.0);
    let o = v2(PAD, PAD) - bounds.min;
    let mut w = Writer { out: String::new(), o, m, used: BTreeSet::new(), clips: 0 };

    for el in &els {
        let alpha = el.style.opacity;
        if alpha < 1.0 {
            let _ = writeln!(w.out, r#"<g opacity="{alpha:.2}">"#);
        }
        let b = el.bounds();
        if el.shape == Shape::Code {
            let _ = writeln!(
                w.out,
                r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="10" fill="{}"/>"#,
                b.min.x + o.x,
                b.min.y + o.y,
                b.size().x,
                b.size().y,
                hex(CODE_BG)
            );
        }
        let d = rough::generate(el);
        for (poly, fill) in &d.solids {
            let pts: Vec<String> = poly.iter().map(|p| format!("{:.1},{:.1}", p.x + o.x, p.y + o.y)).collect();
            let _ = writeln!(w.out, r#"<polygon points="{}" fill="{}"/>"#, pts.join(" "), hex(*fill));
        }
        for (poly, fill) in &d.ribbons {
            let pts: Vec<String> = poly.iter().map(|p| format!("{:.1},{:.1}", p.x + o.x, p.y + o.y)).collect();
            let _ = writeln!(w.out, r#"<polygon points="{}" fill="{}" fill-rule="nonzero"/>"#, pts.join(" "), hex(*fill));
        }
        if el.shape == Shape::Image {
            match el.file.as_ref().and_then(|f| files.get(f)) {
                Some(url) => {
                    let _ = writeln!(
                        w.out,
                        r#"<image x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" preserveAspectRatio="none" href="{}"/>"#,
                        b.min.x + o.x,
                        b.min.y + o.y,
                        b.size().x,
                        b.size().y,
                        esc(url)
                    );
                }
                None => {
                    let _ = writeln!(
                        w.out,
                        r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="4" fill="{}" stroke="{}"/>"#,
                        b.min.x + o.x,
                        b.min.y + o.y,
                        b.size().x,
                        b.size().y,
                        hex(0xf1f3f5),
                        hex(0xced4da)
                    );
                    let mark = (b.size().x.min(b.size().y) * 0.15).min(28.0);
                    let c = b.center();
                    let _ = writeln!(
                        w.out,
                        r#"<circle cx="{:.1}" cy="{:.1}" r="{:.1}" fill="{}"/>"#,
                        c.x + o.x,
                        c.y + o.y,
                        mark,
                        hex(0xdee2e6)
                    );
                }
            }
        }
        let strokes: Vec<Seg> = d.stroke.iter().chain(&d.stroke_detail).copied().collect();
        for (segs, color, width) in [(&d.hachure, d.hachure_color, d.hachure_width), (&strokes, d.stroke_color, d.stroke_width)] {
            if !segs.is_empty() {
                let _ = writeln!(
                    w.out,
                    r#"<path d="{}" fill="none" stroke="{}" stroke-width="{:.2}" stroke-linecap="round" stroke-linejoin="round"/>"#,
                    path_d(segs, o),
                    hex(color),
                    width
                );
            }
        }
        let fs = el.style.font_size;
        match el.shape {
            Shape::Text => w.rich_text(&el.text, el.points[0], HAND_FONT, fs, el.style.stroke, 1.0, false, false),
            Shape::Code => {
                w.rich_text(&el.text, el.points[0] + v2(CODE_PAD, CODE_PAD), MONO_FONT, fs, CODE_FG, 1.0, true, false)
            }
            Shape::Table => {
                let t = el.table.as_ref().unwrap();
                for r in 0..t.rows.len() {
                    for c in 0..t.cols.len() {
                        if t.cells[r][c].len() == 0 {
                            continue;
                        }
                        let cell_min = el.points[0] + t.cell_origin(r, c);
                        let origin = cell_min + v2(CELL_PAD_X, CELL_PAD_Y);
                        let clip = format!("{CLIP_ID_SLOT}-cell{}", w.clips);
                        w.clips += 1;
                        let _ = writeln!(
                            w.out,
                            r#"<clipPath id="{clip}"><rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}"/></clipPath><g clip-path="url(#{clip})">"#,
                            cell_min.x + o.x,
                            cell_min.y + o.y,
                            t.cols[c],
                            t.rows[r]
                        );
                        w.rich_text(&t.cells[r][c], origin, HAND_FONT, fs, el.style.stroke, 1.0, false, t.header && r == 0);
                        w.out.push_str("</g>\n");
                    }
                }
            }
            Shape::Math => {
                if let Some((_, l)) = math.get(&el.id) {
                    let origin = el.points[0] + v2(MATH_PAD, MATH_PAD + l.ascent);
                    w.math(l, origin, el.style.stroke, 1.0);
                }
            }
            _ => {}
        }
        if alpha < 1.0 {
            w.out.push_str("</g>\n");
        }
    }

    for el in els.iter().filter(|e| e.shape == Shape::Frame) {
        w.frame_label(el);
    }

    let mut faces = String::new();
    for f in FONTS {
        if w.used.contains(&(f.family, f.italic)) {
            let _ = write!(
                faces,
                "@font-face{{font-family:'{}';font-weight:{};font-style:{};src:url(data:font/ttf;base64,{}) format('truetype');}}",
                f.family,
                f.weight,
                if f.italic { "italic" } else { "normal" },
                base64(f.data)
            );
        }
    }
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"0 0 {w:.1} {h:.1}\">\n<defs><style>{faces}</style></defs>\n<rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\n{body}</svg>\n",
        w = size.x,
        h = size.y,
        body = w.out.replace(CLIP_ID_SLOT, &format!("sk{:08x}", content_hash(&w.out)))
    );
    Some(Export { svg, width: size.x, height: size.y, count: els.len() })
}
