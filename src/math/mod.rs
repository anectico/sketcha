mod layout;
mod parse;

use layout::*;
use parse::*;
use crate::model::scene::{V2, v2};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MFont {
    Upright,
    Italic,
    Bold,
    Symbol,
}

#[derive(Clone, Debug)]
pub struct Glyph {
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub size: f32,
    pub font: MFont,
    pub error: bool,
}

#[derive(Clone, Debug, Default)]
pub struct MathLayout {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
    pub glyphs: Vec<Glyph>,
    pub rules: Vec<(V2, V2)>,
    pub paths: Vec<(Vec<V2>, f32)>,
}

impl MathLayout {
    fn place(&mut self, other: &MathLayout, dx: f32, dy: f32) {
        let d = v2(dx, dy);
        for g in &other.glyphs {
            let mut g = g.clone();
            g.x += dx;
            g.y += dy;
            self.glyphs.push(g);
        }
        for (a, b) in &other.rules {
            self.rules.push((*a + d, *b + d));
        }
        for (p, w) in &other.paths {
            self.paths.push((p.iter().map(|q| *q + d).collect(), *w));
        }
    }
}

pub trait Measure {
    fn width(&mut self, text: &str, font: MFont, size: f32) -> f32;
}

pub fn typeset(src: &str, size: f32, m: &mut dyn Measure) -> MathLayout {
    let mut p = Parser { s: src.chars().take(MAX_SRC).collect(), i: 0, depth: 0 };
    let mut nodes = Vec::new();
    while p.i < p.s.len() {
        nodes.extend(p.parse_row(false));
        if p.i < p.s.len() {
            let c = p.s[p.i];
            p.i += 1;
            if c == '\\' {
                p.i -= 1;
                let name = p.read_command();
                if name == "\\" || name == "cr" {
                    p.skip_row_spacing();
                    continue;
                }
                let text = if name == "end" { format!("\\end{{{}}}", p.read_raw_group()) } else { format!("\\{name}") };
                nodes.push(Node::Sym { text, font: MFont::Upright, class: Class::Ord, error: true });
            } else if c != '&' {
                nodes.push(Node::Sym { text: c.to_string(), font: MFont::Upright, class: Class::Ord, error: true });
            }
        }
    }
    let mut ctx = Ctx { base: size, m };
    let row = layout_row(&mut ctx, &nodes, MStyle::Display);
    contain_overhang(row, ctx.m)
}

fn contain_overhang(row: MathLayout, m: &mut dyn Measure) -> MathLayout {
    let glyph_spans = row.glyphs.iter().map(|g| (g.x, g.x + m.width(&g.text, g.font, g.size).max(0.0)));
    let rule_spans = row.rules.iter().map(|(a, b)| (a.x.min(b.x), a.x.max(b.x)));
    let path_spans = row.paths.iter().flat_map(|(pts, w)| pts.iter().map(move |p| (p.x - w / 2.0, p.x + w / 2.0)));
    let (left, right) = glyph_spans
        .chain(rule_spans)
        .chain(path_spans)
        .fold((0.0f32, row.width.max(0.0)), |(l, r), (a, b)| (l.min(a), r.max(b)));
    if left == 0.0 && right == row.width {
        return row;
    }
    let mut out = MathLayout { width: right - left, ascent: row.ascent, descent: row.descent, ..Default::default() };
    out.place(&row, -left, 0.0);
    out
}

pub fn strip_math_delims(text: &str) -> Option<&str> {
    let t = text.trim();
    for (a, b) in [("$$", "$$"), ("\\[", "\\]"), ("\\(", "\\)"), ("$", "$")] {
        if t.len() > a.len() + b.len() && t.starts_with(a) && t.ends_with(b) {
            let inner = &t[a.len()..t.len() - b.len()];
            let inner = inner.trim();
            return (!inner.is_empty() && !inner.replace("\\$", "").contains(b)).then_some(inner);
        }
    }
    None
}
