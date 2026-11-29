use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum MStyle {
    Display,
    Text,
    Script,
    ScriptScript,
}

impl MStyle {
    pub(crate) fn scale(self) -> f32 {
        match self {
            MStyle::Display | MStyle::Text => 1.0,
            MStyle::Script => 0.7,
            MStyle::ScriptScript => 0.5,
        }
    }
    pub(crate) fn frac(self) -> MStyle {
        match self {
            MStyle::Display => MStyle::Text,
            MStyle::Text => MStyle::Script,
            _ => MStyle::ScriptScript,
        }
    }
    pub(crate) fn script(self) -> MStyle {
        match self {
            MStyle::Display | MStyle::Text => MStyle::Script,
            _ => MStyle::ScriptScript,
        }
    }
}

pub(crate) const ASC: f32 = 0.70;
pub(crate) const DESC: f32 = 0.22;
pub(crate) const AXIS: f32 = 0.25;
pub(crate) const RULE: f32 = 0.055;

pub(crate) struct Ctx<'a> {
    pub(crate) base: f32,
    pub(crate) m: &'a mut dyn Measure,
}

pub(crate) fn glyph_box(ctx: &mut Ctx, text: &str, font: MFont, size: f32, error: bool) -> MathLayout {
    let w = ctx.m.width(text, font, size);
    let tall = text.chars().any(|c| "()[]{}|‖/".contains(c));
    let (asc, desc) = if tall { (0.76, 0.26) } else { (ASC, DESC) };
    MathLayout {
        width: w,
        ascent: asc * size,
        descent: desc * size,
        glyphs: vec![Glyph { x: 0.0, y: 0.0, text: text.into(), size, font, error }],
        ..Default::default()
    }
}

pub(crate) fn spacing(prev: Class, cur: Class) -> f32 {
    use Class::*;
    match (prev, cur) {
        (_, Bin) | (Bin, _) => 4.0 / 18.0,
        (Rel, Rel) | (Rel, Punct) | (Rel, Close) | (Open, Rel) => 0.0,
        (Punct, _) => 3.0 / 18.0,
        (_, Rel) | (Rel, _) => 5.0 / 18.0,
        (Op, Ord) | (Ord, Op) | (Op, Op) | (Close, Op) | (Op, Inner) | (Inner, Op) => 3.0 / 18.0,
        (Inner, Ord) | (Ord, Inner) | (Inner, Inner) | (Close, Inner) | (Inner, Open) | (Inner, Punct) => 3.0 / 18.0,
        _ => 0.0,
    }
}

pub(crate) fn script_spacing(prev: Class, cur: Class) -> f32 {
    use Class::*;
    match (prev, cur) {
        (Op, Ord) | (Ord, Op) | (Op, Op) | (Close, Op) | (Inner, Op) => 3.0 / 18.0,
        _ => 0.0,
    }
}

pub(crate) fn layout_row(ctx: &mut Ctx, nodes: &[Node], st: MStyle) -> MathLayout {
    let size = ctx.base * st.scale();
    let mut out = MathLayout::default();
    let mut prev: Option<Class> = None;
    let mut x = 0.0;
    for (i, n) in nodes.iter().enumerate() {
        let mut class = n.class();
        if class == Some(Class::Bin) {
            let next_ok = nodes[i + 1..].iter().find_map(|n| n.class());
            if matches!(prev, None | Some(Class::Bin | Class::Op | Class::Rel | Class::Open | Class::Punct))
                || matches!(next_ok, None | Some(Class::Rel | Class::Close | Class::Punct))
            {
                class = Some(Class::Ord);
            }
        }
        if let (Some(p), Some(c)) = (prev, class) {
            x += if st <= MStyle::Text { spacing(p, c) } else { script_spacing(p, c) } * size;
        }
        let b = layout(ctx, n, st);
        out.place(&b, x, 0.0);
        x += b.width;
        out.ascent = out.ascent.max(b.ascent);
        out.descent = out.descent.max(b.descent);
        if class.is_some() {
            prev = class;
        }
    }
    out.width = x;
    if nodes.is_empty() {
        out.ascent = ASC * size * 0.5;
    }
    out
}

pub(crate) fn layout(ctx: &mut Ctx, node: &Node, st: MStyle) -> MathLayout {
    let size = ctx.base * st.scale();
    let axis = AXIS * size;
    let t = (RULE * size).max(0.6);
    match node {
        Node::Sym { text, font, error, .. } => glyph_box(ctx, text, *font, size, *error),
        Node::Group(nodes) => layout_row(ctx, nodes, st),
        Node::Styled { style, body } => layout(ctx, body, *style),
        Node::Space(em) => MathLayout { width: em * size, ..Default::default() },
        Node::Func { name, .. } => glyph_box(ctx, name, MFont::Upright, size, false),
        Node::BigOp { text, integral, .. } => {
            let gs = size * if st == MStyle::Display { if *integral { 1.9 } else { 1.5 } } else { 1.15 };
            let mut b = glyph_box(ctx, text, MFont::Symbol, gs, false);
            let (ga, gd) = if *integral { (0.82 * gs, 0.30 * gs) } else { (0.78 * gs, 0.22 * gs) };
            let y = (ga - gd) / 2.0 - axis;
            b.glyphs[0].y = y;
            b.ascent = ga - y;
            b.descent = gd + y;
            b.width += 0.08 * size;
            b
        }
        Node::Frac { num, den, bar } => {
            let n = layout(ctx, num, st.frac());
            let d = layout(ctx, den, st.frac());
            let gap = if st == MStyle::Display { 0.2 } else { 0.12 } * size;
            let pad = 0.12 * size;
            let w = n.width.max(d.width) + 2.0 * pad;
            let ny = -(axis + t / 2.0 + gap + n.descent);
            let dy = -axis + t / 2.0 + gap + d.ascent;
            let mut out = MathLayout { width: w, ..Default::default() };
            out.place(&n, (w - n.width) / 2.0, ny);
            out.place(&d, (w - d.width) / 2.0, dy);
            if *bar {
                out.rules.push((v2(0.04 * size, -axis - t / 2.0), v2(w - 0.04 * size, -axis + t / 2.0)));
            }
            out.ascent = -ny + n.ascent;
            out.descent = dy + d.descent;
            out
        }
        Node::Sqrt { index, body } => {
            let b = layout(ctx, body, st);
            let gap = 0.14 * size;
            let top = b.ascent + gap + t;
            let bottom = b.descent + 0.06 * size;
            let h = top + bottom;
            let sign_w = 0.5 * size + 0.06 * h;
            let mut out = MathLayout::default();
            let mut dx = 0.0;
            let idx = index.as_ref().map(|i| layout(ctx, i, MStyle::ScriptScript));
            if let Some(ix) = &idx {
                dx = (ix.width - 0.45 * sign_w).max(0.0);
                let iy = -top + h * 0.5 - 0.1 * size - ix.descent;
                out.place(ix, dx + 0.45 * sign_w - ix.width.min(0.45 * sign_w + dx), iy);
                out.ascent = out.ascent.max(-iy + ix.ascent);
            }
            let y0 = -top + t / 2.0;
            out.paths.push((
                vec![
                    v2(dx + 0.02 * size, -top + h * 0.62),
                    v2(dx + 0.22 * sign_w, -top + h * 0.53),
                    v2(dx + 0.5 * sign_w, bottom),
                    v2(dx + sign_w, y0),
                    v2(dx + sign_w + b.width + 0.12 * size, y0),
                ],
                t,
            ));
            out.place(&b, dx + sign_w + 0.06 * size, 0.0);
            out.width = dx + sign_w + b.width + 0.18 * size;
            out.ascent = out.ascent.max(top + t / 2.0);
            out.descent = bottom + t;
            out
        }
        Node::Scripts { base, sup, sub } => {
            let b = layout(ctx, base, st);
            let ss = st.script();
            let sp = sup.as_ref().map(|s| layout(ctx, s, ss));
            let sb = sub.as_ref().map(|s| layout(ctx, s, ss));
            let limits = match base.as_ref() {
                Node::BigOp { limits, .. } | Node::Func { limits, .. } => match limits {
                    Limits::Always => true,
                    Limits::DisplayOnly => st == MStyle::Display,
                    Limits::Never => false,
                },
                _ => false,
            };
            let mut out = MathLayout::default();
            if limits {
                let w = b.width.max(sp.as_ref().map_or(0., |s| s.width)).max(sb.as_ref().map_or(0., |s| s.width));
                out.place(&b, (w - b.width) / 2.0, 0.0);
                out.ascent = b.ascent;
                out.descent = b.descent;
                if let Some(s) = &sp {
                    let y = -(b.ascent + 0.1 * size + s.descent);
                    out.place(s, (w - s.width) / 2.0, y);
                    out.ascent = -y + s.ascent;
                }
                if let Some(s) = &sb {
                    let y = b.descent + 0.1 * size + s.ascent;
                    out.place(s, (w - s.width) / 2.0, y);
                    out.descent = y + s.descent;
                }
                out.width = w;
                return out;
            }
            out.place(&b, 0.0, 0.0);
            out.ascent = b.ascent;
            out.descent = b.descent;
            let is_integral = matches!(base.as_ref(), Node::BigOp { integral: true, .. });
            let small_base = matches!(base.as_ref(), Node::Sym { .. });
            let mut u = if small_base { 0.38 * size } else { (b.ascent - 0.3 * size).max(0.38 * size) };
            let mut v = if small_base { 0.2 * size } else { (b.descent - 0.15 * size).max(0.2 * size) };
            if let (Some(p), Some(q)) = (&sp, &sb) {
                v = v.max(0.25 * size);
                let clash = 0.2 * size - ((u - p.descent) - (q.ascent - v));
                if clash > 0.0 {
                    u += clash / 2.0;
                    v += clash / 2.0;
                }
            }
            let mut w = b.width;
            if let Some(p) = &sp {
                let x = b.width + if is_integral { 0.05 * size } else { 0.03 * size };
                out.place(p, x, -u);
                out.ascent = out.ascent.max(u + p.ascent);
                w = w.max(x + p.width);
            }
            if let Some(q) = &sb {
                let x = b.width - if is_integral { 0.25 * size } else { 0.0 };
                out.place(q, x, v);
                out.descent = out.descent.max(v + q.descent);
                w = w.max(x + q.width);
            }
            out.width = w + 0.04 * size;
            out
        }
        Node::Delim { left, right, body } => {
            let b = layout(ctx, body, st);
            let half = (b.ascent - axis).max(b.descent + axis) + 0.08 * size;
            let mut out = MathLayout::default();
            let mut x = 0.0;
            let small = half <= 0.56 * size;
            let put = |out: &mut MathLayout, ctx: &mut Ctx, d: &str, x: &mut f32| {
                if d == "." {
                    *x += 0.05 * size;
                    return;
                }
                let font = if "()[]{}|".contains(d) { MFont::Upright } else { MFont::Symbol };
                let dw = (0.32 * size + 0.05 * half).min(0.7 * size);
                let top = -axis - half;
                let bot = -axis + half;
                let paths = if small { Vec::new() } else { delimiter_path(d, *x, dw, top, bot, -axis) };
                if paths.is_empty() {
                    let gs = if small { size } else { 2.0 * half / 1.02 };
                    let mut g = glyph_box(ctx, d, font, gs, false);
                    let dy = if small { 0.0 } else { (g.ascent - g.descent) / 2.0 - axis };
                    out.place(&g, *x, dy);
                    g.ascent -= dy;
                    g.descent += dy;
                    out.ascent = out.ascent.max(g.ascent);
                    out.descent = out.descent.max(g.descent);
                    *x += g.width;
                } else {
                    let lw = (0.07 * size).max(1.0);
                    for p in paths {
                        out.paths.push((p, lw));
                    }
                    out.ascent = out.ascent.max(-top + lw);
                    out.descent = out.descent.max(bot + lw);
                    *x += dw;
                }
            };
            put(&mut out, ctx, left, &mut x);
            out.place(&b, x + 0.04 * size, 0.0);
            x += b.width + 0.08 * size;
            put(&mut out, ctx, right, &mut x);
            out.width = x;
            out.ascent = out.ascent.max(b.ascent);
            out.descent = out.descent.max(b.descent);
            out
        }
        Node::Accent { kind, body } => {
            let b = layout(ctx, body, st);
            let mut out = MathLayout::default();
            out.place(&b, 0.0, 0.0);
            out.width = b.width;
            out.ascent = b.ascent;
            out.descent = b.descent;
            let w = b.width;
            let narrow = w < 0.7 * size;
            let (x0, x1) = if narrow { (w * 0.5 - 0.22 * size, w * 0.5 + 0.22 * size) } else { (0.05 * w, 0.95 * w) };
            let (x0, x1) = if narrow { (x0 + 0.06 * size, x1 + 0.06 * size) } else { (x0, x1) };
            if !matches!(kind, Accent::Overline | Accent::Underline) {
                out.width = w.max(x1);
            }
            let y = -b.ascent - 0.08 * size;
            let lw = t;
            match kind {
                Accent::Bar | Accent::Overline => {
                    let (a, z) = if matches!(kind, Accent::Overline) { (0.0, w) } else { (x0, x1) };
                    out.rules.push((v2(a, y - t), v2(z, y)));
                    out.ascent += 0.08 * size + t;
                }
                Accent::Underline => {
                    let y = b.descent + 0.08 * size;
                    out.rules.push((v2(0.0, y), v2(w, y + t)));
                    out.descent += 0.08 * size + t;
                }
                Accent::Hat => {
                    let m = (x0 + x1) / 2.0;
                    out.paths.push((vec![v2(x0, y), v2(m, y - 0.18 * size), v2(x1, y)], lw));
                    out.ascent += 0.28 * size;
                }
                Accent::Vec => {
                    let yy = y - 0.08 * size;
                    out.paths.push((vec![v2(x0, yy), v2(x1, yy)], lw));
                    out.paths.push((vec![v2(x1 - 0.12 * size, yy - 0.08 * size), v2(x1, yy), v2(x1 - 0.12 * size, yy + 0.08 * size)], lw));
                    out.ascent += 0.24 * size;
                }
                Accent::Tilde => {
                    let pts = (0..=12)
                        .map(|i| {
                            let f = i as f32 / 12.0;
                            v2(x0 + (x1 - x0) * f, y - 0.08 * size - (f * std::f32::consts::TAU).sin() * 0.05 * size)
                        })
                        .collect();
                    out.paths.push((pts, lw));
                    out.ascent += 0.22 * size;
                }
                Accent::Dot | Accent::Ddot => {
                    let r = 0.045 * size;
                    let m = (x0 + x1) / 2.0;
                    let xs: Vec<f32> = if matches!(kind, Accent::Dot) { vec![m] } else { vec![m - 0.1 * size, m + 0.1 * size] };
                    for cx in xs {
                        out.rules.push((v2(cx - r, y - 0.1 * size - r), v2(cx + r, y - 0.1 * size + r)));
                    }
                    out.ascent += 0.23 * size;
                }
            }
            out
        }
        Node::Matrix { rows, align } => {
            let cst = if st == MStyle::Display { MStyle::Text } else { st };
            let cells: Vec<Vec<MathLayout>> =
                rows.iter().map(|r| r.iter().map(|c| layout(ctx, c, cst)).collect()).collect();
            let cols = cells.iter().map(|r| r.len()).max().unwrap_or(0);
            let mut col_w = vec![0.0f32; cols];
            for r in &cells {
                for (c, b) in r.iter().enumerate() {
                    col_w[c] = col_w[c].max(b.width);
                }
            }
            let row_asc: Vec<f32> = cells.iter().map(|r| r.iter().map(|b| b.ascent).fold(0.7 * size, f32::max)).collect();
            let row_desc: Vec<f32> = cells.iter().map(|r| r.iter().map(|b| b.descent).fold(0.25 * size, f32::max)).collect();
            let gap_y = 0.3 * size;
            let gap_x = 0.9 * size;
            let col_gap = |a: char| if a == 'R' { 0.0 } else { gap_x };
            let total_h: f32 = row_asc.iter().sum::<f32>() + row_desc.iter().sum::<f32>() + gap_y * (cells.len().max(1) - 1) as f32;
            let mut y = -axis - total_h / 2.0;
            let mut out = MathLayout::default();
            for (ri, r) in cells.iter().enumerate() {
                let base = y + row_asc[ri];
                let mut x = 0.0;
                for (c, b) in r.iter().enumerate() {
                    let a = align.get(c).copied().unwrap_or('c');
                    let off = match a {
                        'l' => 0.0,
                        'r' | 'R' => col_w[c] - b.width,
                        _ => (col_w[c] - b.width) / 2.0,
                    };
                    out.place(b, x + off, base);
                    x += col_w[c] + col_gap(a);
                }
                y = base + row_desc[ri] + gap_y;
            }
            let gaps: f32 = (0..cols.saturating_sub(1)).map(|c| col_gap(align.get(c).copied().unwrap_or('c'))).sum();
            out.width = col_w.iter().sum::<f32>() + gaps;
            out.ascent = axis + total_h / 2.0;
            out.descent = total_h / 2.0 - axis;
            out
        }
    }
}

pub(crate) fn delimiter_path(d: &str, x: f32, w: f32, top: f32, bot: f32, mid: f32) -> Vec<Vec<V2>> {
    let h = bot - top;
    let opening = match d {
        ")" => "(",
        "]" => "[",
        "}" => "{",
        "⟩" => "⟨",
        "⌋" => "⌊",
        "⌉" => "⌈",
        other => other,
    };
    let is_left = opening == d;
    let mk = |pts: Vec<V2>| pts.into_iter().map(|p| if is_left { v2(x + p.x, p.y) } else { v2(x + w - p.x, p.y) }).collect::<Vec<_>>();
    match opening {
        "(" => vec![mk((0..=16)
            .map(|i| {
                let f = i as f32 / 16.0;
                v2(w * 0.8 - w * 0.55 * (f * std::f32::consts::PI).sin(), top + h * f)
            })
            .collect())],
        "[" => vec![mk(vec![v2(w * 0.8, top), v2(w * 0.3, top), v2(w * 0.3, bot), v2(w * 0.8, bot)])],
        "⌊" => vec![mk(vec![v2(w * 0.3, top), v2(w * 0.3, bot), v2(w * 0.8, bot)])],
        "⌈" => vec![mk(vec![v2(w * 0.8, top), v2(w * 0.3, top), v2(w * 0.3, bot)])],
        "{" => {
            let q = |a: V2, c: V2, b: V2| -> Vec<V2> {
                (0..=8)
                    .map(|i| {
                        let t = i as f32 / 8.0;
                        a * ((1. - t) * (1. - t)) + c * (2. * (1. - t) * t) + b * (t * t)
                    })
                    .collect()
            };
            let xm = w * 0.5;
            let mut pts = q(v2(w * 0.85, top), v2(xm, top), v2(xm, top + h * 0.12));
            pts.extend(q(v2(xm, mid - h * 0.1), v2(xm, mid), v2(w * 0.15, mid)));
            pts.extend(q(v2(w * 0.15, mid), v2(xm, mid), v2(xm, mid + h * 0.1)));
            pts.extend(q(v2(xm, bot - h * 0.12), v2(xm, bot), v2(w * 0.85, bot)));
            vec![mk(pts)]
        }
        "⟨" => vec![mk(vec![v2(w * 0.8, top), v2(w * 0.25, mid), v2(w * 0.8, bot)])],
        "|" => vec![vec![v2(x + w * 0.5, top), v2(x + w * 0.5, bot)]],
        "‖" => vec![
            vec![v2(x + w * 0.35, top), v2(x + w * 0.35, bot)],
            vec![v2(x + w * 0.65, top), v2(x + w * 0.65, bot)],
        ],
        _ => vec![],
    }
}
