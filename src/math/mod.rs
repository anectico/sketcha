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

#[cfg(test)]
mod tests {
    use super::*;

    struct FixedWidth;

    impl Measure for FixedWidth {
        fn width(&mut self, text: &str, _font: MFont, size: f32) -> f32 {
            text.chars().count() as f32 * size * 0.5
        }
    }

    const PIECES: &[&str] = &[
        "x", "2", "+", "-", "=", "^", "_", "{", "}", "(", ")", "[", "]", "|", "&", "\\\\", " ", "\\", "\\frac", "\\sqrt",
        "\\left(", "\\right)", "\\left.", "\\right|", "\\sum", "\\int", "\\alpha", "\\begin{pmatrix}", "\\end{pmatrix}",
        "\\begin{cases}", "\\end{cases}", "\\begin{", "\\end{", "\\text{", "\\mathbf", "\\hat", "\\overline", "\\unknown",
        "'", "é", "😀", "$", "%",
    ];

    fn random_sources(count: usize) -> impl Iterator<Item = String> {
        let mut state: u64 = 0x2545_f491_4f6c_dd1d;
        (0..count).map(move |_| {
            let mut next = || {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state
            };
            let len = (next() % 40) as usize;
            (0..len).map(|_| PIECES[(next() % PIECES.len() as u64) as usize]).collect()
        })
    }

    fn assert_finite(l: &MathLayout, src: &str) {
        let ok = [l.width, l.ascent, l.descent].iter().all(|v| v.is_finite())
            && l.glyphs.iter().all(|g| g.x.is_finite() && g.y.is_finite() && g.size.is_finite());
        assert!(ok, "non-finite layout for {src:?}");
    }

    #[test]
    fn any_input_typesets_without_crashing() {
        for src in random_sources(5000) {
            assert_finite(&typeset(&src, 20.0, &mut FixedWidth), &src);
        }
    }

    #[test]
    fn deep_nesting_and_huge_input_are_bounded() {
        let deep = "{".repeat(10_000) + &"}".repeat(10_000);
        assert_finite(&typeset(&deep, 20.0, &mut FixedWidth), "deep braces");
        let fracs = "\\frac{".repeat(2_000);
        assert_finite(&typeset(&fracs, 20.0, &mut FixedWidth), "nested fractions");
        let long = "x^2+".repeat(50_000);
        assert_finite(&typeset(&long, 20.0, &mut FixedWidth), "long input");
    }

    #[test]
    fn common_formulas_lay_out_with_content() {
        for src in ["x = \\frac{-b \\pm \\sqrt{b^2-4ac}}{2a}", "\\sum_{n=1}^\\infty \\frac{1}{n^2} = \\frac{\\pi^2}{6}", "A = \\begin{pmatrix} a & b \\\\ c & d \\end{pmatrix}"] {
            let l = typeset(src, 20.0, &mut FixedWidth);
            assert!(l.width > 0.0 && !l.glyphs.is_empty(), "{src}");
            assert!(l.glyphs.iter().all(|g| !g.error), "{src} should not show errors");
        }
    }

    #[test]
    fn math_delimiters_are_stripped() {
        assert_eq!(strip_math_delims("$$x^2$$"), Some("x^2"));
        assert_eq!(strip_math_delims(" \\( a+b \\) "), Some("a+b"));
        assert_eq!(strip_math_delims("$5 and $6"), None);
        assert_eq!(strip_math_delims("$$"), None);
        assert_eq!(strip_math_delims("plain text"), None);
    }
}
