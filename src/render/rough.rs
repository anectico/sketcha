use crate::model::scene::{Element, FillStyle, Rect, Shape, V2, v2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[derive(Clone, Copy, Debug)]
pub enum Seg {
    Move(V2),
    Line(V2),
    Quad { ctrl: V2, to: V2 },
}

#[derive(Default)]
pub struct Drawable {
    pub stroke: Vec<Seg>,
    pub stroke_detail: Vec<Seg>,
    pub extent: f32,
    pub stroke_width: f32,
    pub stroke_color: u32,
    pub solids: Vec<(Vec<V2>, u32)>,
    pub hachure: Vec<Seg>,
    pub hachure_color: u32,
    pub hachure_width: f32,
    pub hachure_gap: f32,
    pub hachure_area: Vec<Vec<V2>>,
    pub ribbons: Vec<(Vec<V2>, u32)>,
    pub screen: std::cell::RefCell<Option<crate::render::paint::ScreenPaths>>,
}

pub fn pressure_outline(raw_pts: &[V2], raw_pressures: &[f32], width: f32) -> Vec<V2> {
    let mut pts: Vec<V2> = Vec::with_capacity(raw_pts.len());
    let mut pressures: Vec<f32> = Vec::with_capacity(raw_pts.len());
    for (i, p) in raw_pts.iter().enumerate() {
        if pts.last().is_none_or(|q| (*p - *q).len() > 1e-3) {
            pts.push(*p);
            pressures.push(raw_pressures.get(i).copied().unwrap_or(0.5));
        }
    }
    let n = pts.len();
    if n == 0 {
        return Vec::new();
    }
    let radius = |i: usize| {
        let p = pressures[i];
        let p = if p.is_finite() { p.clamp(0.0, 1.0) } else { 0.5 };
        width * (0.2 + p * 1.1)
    };
    if n == 1 {
        let r = radius(0).max(0.5);
        return (0..16).map(|i| pts[0] + v2(1.0, 0.0).rotate(i as f32 / 16.0 * TAU) * r).collect();
    }
    let sm: Vec<V2> = (0..n)
        .map(|i| {
            if i == 0 || i == n - 1 { pts[i] } else { (pts[i - 1] + pts[i] * 2.0 + pts[i + 1]) * 0.25 }
        })
        .collect();
    let rs: Vec<f32> = (0..n)
        .map(|i| {
            let a = radius(i.saturating_sub(1));
            let b = radius((i + 1).min(n - 1));
            (a + radius(i) * 2.0 + b) * 0.25
        })
        .collect();
    let normal = |i: usize| {
        let d = if i == 0 { sm[1] - sm[0] } else if i == n - 1 { sm[n - 1] - sm[n - 2] } else { sm[i + 1] - sm[i - 1] };
        d.perp().norm()
    };
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    for i in 0..n {
        let nm = normal(i);
        left.push(sm[i] + nm * rs[i]);
        right.push(sm[i] - nm * rs[i]);
    }
    let mut out = left;
    let end_dir = (sm[n - 1] - sm[n - 2]).norm();
    let ne = normal(n - 1);
    for k in 1..8 {
        let a = k as f32 / 8.0 * PI;
        out.push(sm[n - 1] + (ne * a.cos() + end_dir * a.sin()) * rs[n - 1]);
    }
    out.extend(right.into_iter().rev());
    let start_dir = (sm[0] - sm[1]).norm();
    let ns = normal(0) * -1.0;
    for k in 1..8 {
        let a = k as f32 / 8.0 * PI;
        out.push(sm[0] + (ns * a.cos() + start_dir * a.sin()) * rs[0]);
    }
    out
}

pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(seed.max(1))
    }
    pub fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x as f32 / u32::MAX as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }
    fn jitter(&mut self, amount: f32) -> V2 {
        v2(self.range(-amount, amount), self.range(-amount, amount))
    }
}

pub fn rough_line(out: &mut Vec<Seg>, a: V2, b: V2, roughness: f32, passes: u32, rng: &mut Rng) {
    let mut detail = Vec::new();
    rough_line_split(out, &mut detail, a, b, roughness, passes, rng);
    out.append(&mut detail);
}

fn rough_line_split(out: &mut Vec<Seg>, detail: &mut Vec<Seg>, a: V2, b: V2, roughness: f32, passes: u32, rng: &mut Rng) {
    let len = (b - a).len();
    if roughness <= 0.0 || len < 1.0 {
        out.push(Seg::Move(a));
        out.push(Seg::Line(b));
        return;
    }
    let offset = roughness * (len / 40.0).clamp(0.3, 1.6);
    let normal = (b - a).perp().norm();
    for pass in 0..passes {
        let o = if pass == 0 { offset } else { offset * 1.4 };
        let s = a + rng.jitter(o);
        let e = b + rng.jitter(o);
        let bow = rng.range(-1.0, 1.0) * roughness * (0.6 + len * 0.012);
        let ctrl = s.lerp(e, rng.range(0.4, 0.6)) + normal * bow;
        let target = if pass == 0 { &mut *out } else { &mut *detail };
        target.push(Seg::Move(s));
        target.push(Seg::Quad { ctrl, to: e });
    }
}

fn rough_polygon(out: &mut Vec<Seg>, detail: &mut Vec<Seg>, pts: &[V2], roughness: f32, rng: &mut Rng) {
    for i in 0..pts.len() {
        rough_line_split(out, detail, pts[i], pts[(i + 1) % pts.len()], roughness, 2, rng);
    }
}

fn rough_rounded_rect(strokes: [&mut Vec<Seg>; 2], min: V2, max: V2, r: f32, roughness: f32, rng: &mut Rng) {
    let corners = [
        (v2(min.x + r, min.y + r), PI),
        (v2(max.x - r, min.y + r), -FRAC_PI_2),
        (v2(max.x - r, max.y - r), 0.0),
        (v2(min.x + r, max.y - r), FRAC_PI_2),
    ];
    for (pass, out) in strokes.into_iter().enumerate() {
        let j = roughness * (0.6 + pass as f32 * 0.5);
        for (i, (c, start)) in corners.iter().enumerate() {
            let p = |a: f32| *c + v2(a.cos(), a.sin()) * r;
            let a0 = p(*start);
            let a1 = p(start + FRAC_PI_2);
            let ctrl = *c + v2((start + FRAC_PI_2 * 0.5).cos(), (start + FRAC_PI_2 * 0.5).sin()) * (r * 1.414);
            out.push(Seg::Move(a0 + rng.jitter(j * 0.5)));
            out.push(Seg::Quad { ctrl: ctrl + rng.jitter(j), to: a1 + rng.jitter(j * 0.5) });
            let (nc, ns) = corners[(i + 1) % 4];
            let next = nc + v2(ns.cos(), ns.sin()) * r;
            rough_line(out, a1, next, roughness, 1, rng);
        }
    }
}

fn smooth(out: &mut Vec<Seg>, pts: &[V2]) {
    let Some(&first) = pts.first() else { return };
    if pts.iter().all(|p| *p == first) {
        out.push(Seg::Move(first));
        out.push(Seg::Line(first + v2(0.01, 0.01)));
        return;
    }
    if pts.len() < 3 {
        out.push(Seg::Move(first));
        for p in &pts[1..] {
            out.push(Seg::Line(*p));
        }
        return;
    }
    out.push(Seg::Move(pts[0]));
    for i in 1..pts.len() - 1 {
        out.push(Seg::Quad { ctrl: pts[i], to: pts[i].lerp(pts[i + 1], 0.5) });
    }
    out.push(Seg::Line(pts[pts.len() - 1]));
}

fn rough_ellipse(strokes: [&mut Vec<Seg>; 2], c: V2, r: V2, roughness: f32, rng: &mut Rng) {
    let perimeter = TAU * ((r.x * r.x + r.y * r.y) * 0.5).sqrt();
    let n = ((perimeter / 12.0) as usize).clamp(12, 64);
    for (pass, out) in strokes.into_iter().enumerate() {
        let start = rng.range(0.0, TAU);
        let overshoot = if roughness > 0.0 { rng.range(0.15, 0.5) * roughness.min(1.5) } else { 0.0 };
        let scale = 1.0 + rng.range(-0.04, 0.04) * roughness;
        let wobble = roughness * (0.5 + pass as f32 * 0.4);
        let pts: Vec<V2> = (0..=n)
            .map(|i| {
                let t = start + (i as f32 / n as f32) * (TAU + overshoot);
                v2(c.x + r.x * scale * t.cos(), c.y + r.y * scale * t.sin()) + rng.jitter(wobble)
            })
            .collect();
        smooth(out, &pts);
    }
}

fn hachure_lines(poly: &[V2], gap: f32, angle: f32) -> Vec<(V2, V2)> {
    let (s, c) = angle.sin_cos();
    let rot: Vec<V2> = poly.iter().map(|p| v2(p.x * c + p.y * s, -p.x * s + p.y * c)).collect();
    let (min_y, max_y) = rot.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.y), hi.max(p.y)));
    let unrot = |x: f32, y: f32| v2(x * c - y * s, x * s + y * c);
    let mut lines = Vec::new();
    let span = max_y - min_y;
    if !(span.is_finite() && gap > 0.0) {
        return lines;
    }
    let gap = gap.max(span / MAX_HACHURE_LINES as f32);
    let count = ((span / gap - 0.5).ceil().max(0.0) as usize).min(MAX_HACHURE_LINES);
    for k in 0..count {
        let y = min_y + gap * (k as f32 + 0.5);
        let mut xs: Vec<f32> = Vec::new();
        for i in 0..rot.len() {
            let (a, b) = (rot[i], rot[(i + 1) % rot.len()]);
            if (a.y <= y && b.y > y) || (b.y <= y && a.y > y) {
                xs.push(a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x));
            }
        }
        xs.sort_by(|a, b| a.total_cmp(b));
        for pair in xs.chunks_exact(2) {
            lines.push((unrot(pair[0], y), unrot(pair[1], y)));
        }
    }
    lines
}

const MAX_HACHURE_LINES: usize = 4000;

pub fn ink_bounds(el: &Element) -> Rect {
    let pad = el.style.width * 2.0 + el.style.roughness * 2.0;
    let body = el.bounds();
    let b = body.inflate(el.style.width * 2.0 + roughness_reach(el, body.size().x.max(body.size().y)));
    if el.shape != Shape::Arrow {
        return b;
    }
    let Some((tail, tip, len)) = arrow_tip(el) else { return b };
    arrowhead(tip, tail, len, el.style.width, el.style.arrowhead)
        .iter()
        .fold(b, |acc, wing| acc.union(&Rect::from_points(*wing, *wing).inflate(pad)))
}

fn roughness_reach(el: &Element, extent: f32) -> f32 {
    let r = el.style.roughness.max(0.0);
    match el.shape {
        Shape::Ellipse => r * (1.0 + 0.02 * extent),
        Shape::Rectangle | Shape::Diamond | Shape::Line | Shape::Arrow | Shape::Table => r * (2.6 + 0.006 * extent),
        _ => 0.0,
    }
}

fn arrow_tip(el: &Element) -> Option<(V2, V2, f32)> {
    let pts = &el.points;
    let tip = *pts.last()?;
    let len = polyline_length(pts);
    let tail = pts.iter().rev().copied().find(|p| (*p - tip).len() > 2.0)?;
    (len > 2.0).then_some((tail, tip, len))
}

fn polyline_length(pts: &[V2]) -> f32 {
    pts.windows(2).map(|w| (w[1] - w[0]).len()).sum()
}

pub fn arrowhead(tip: V2, from: V2, len: f32, width: f32, scale: f32) -> [V2; 2] {
    let dir = (from - tip).norm();
    let size = (len * 0.3).min((10.0 + width * 3.0) * scale);
    [tip + dir.rotate(0.42) * size, tip + dir.rotate(-0.42) * size]
}

fn fill_stroke(fill: u32) -> u32 {
    match fill {
        0xffc9c9 => 0xff8787,
        0xb2f2bb => 0x69db7c,
        0xa5d8ff => 0x4dabf7,
        0xffec99 => 0xfcc419,
        0xe9ecef => 0xadb5bd,
        c => c,
    }
}

pub fn generate(el: &Element) -> Drawable {
    let mut d = Drawable {
        stroke_width: el.style.width,
        stroke_color: el.style.stroke,
        hachure_width: (el.style.width * 0.5).max(1.0),
        extent: el.bounds().size().x.max(el.bounds().size().y),
        ..Default::default()
    };
    let mut rng = Rng::new(el.seed);
    let mut fill_rng = Rng::new(el.seed ^ 0x5bd1_e995);
    let r = el.style.roughness;
    let b = el.bounds();

    let fill_poly = |d: &mut Drawable, poly: Vec<V2>, fill: u32, rng: &mut Rng| match el.style.fill_style {
        FillStyle::Solid => d.solids.push((poly, fill)),
        FillStyle::Hachure | FillStyle::CrossHatch => {
            d.hachure_color = fill_stroke(fill);
            let gap = (el.style.width * 4.0).max(6.0);
            let mut angles = vec![-0.715f32];
            if el.style.fill_style == FillStyle::CrossHatch {
                angles.push(0.855);
            }
            d.hachure_gap = gap / angles.len() as f32;
            d.hachure_area.push(poly.clone());
            for a in angles {
                for (p, q) in hachure_lines(&poly, gap, a) {
                    rough_line(&mut d.hachure, p, q, r * 0.6, 1, rng);
                }
            }
        }
    };

    match el.shape {
        Shape::Rectangle | Shape::Diamond | Shape::Ellipse => {
            if let (Some(poly), Some(fill)) = (el.polygon(), el.style.fill) {
                fill_poly(&mut d, poly, fill, &mut fill_rng);
            }
        }
        Shape::Table => {
            let t = el.table.as_ref().unwrap();
            if t.header && !t.rows.is_empty() {
                let h = t.rows[0];
                let poly = vec![b.min, v2(b.max.x, b.min.y), v2(b.max.x, b.min.y + h), v2(b.min.x, b.min.y + h)];
                let fill = el.style.fill.unwrap_or(0xe9ecef);
                d.solids.push((poly, fill));
            }
        }
        _ => {}
    }

    match el.shape {
        Shape::Rectangle if el.style.rounded => {
            rough_rounded_rect([&mut d.stroke, &mut d.stroke_detail], b.min, b.max, el.corner_radius(), r, &mut rng)
        }
        Shape::Rectangle | Shape::Diamond => {
            rough_polygon(&mut d.stroke, &mut d.stroke_detail, &el.polygon().unwrap(), r, &mut rng);
        }
        Shape::Ellipse => rough_ellipse([&mut d.stroke, &mut d.stroke_detail], b.center(), b.size() * 0.5, r, &mut rng),
        Shape::Line | Shape::Arrow => {
            if let [only] = el.points[..] {
                rough_line_split(&mut d.stroke, &mut d.stroke_detail, only, only, r, 2, &mut rng);
            }
            for seg in el.points.windows(2) {
                rough_line_split(&mut d.stroke, &mut d.stroke_detail, seg[0], seg[1], r, 2, &mut rng);
            }
            if let Some((tail, tip, len)) = arrow_tip(el).filter(|_| el.shape == Shape::Arrow) {
                for wing in arrowhead(tip, tail, len, el.style.width, el.style.arrowhead) {
                    rough_line_split(&mut d.stroke, &mut d.stroke_detail, tip, wing, r * 0.5, 2, &mut rng);
                }
            }
        }
        Shape::Pencil if !el.pressures.is_empty() => {
            d.ribbons.push((pressure_outline(&el.points, &el.pressures, el.style.width), el.style.stroke));
        }
        Shape::Pencil => smooth(&mut d.stroke, &el.points),
        Shape::Frame => {
            if let Some(fill) = el.style.fill {
                d.solids.push((b.corners().to_vec(), fill));
            }
            let c = b.corners();
            for i in 0..4 {
                d.stroke.push(Seg::Move(c[i]));
                d.stroke.push(Seg::Line(c[(i + 1) % 4]));
            }
            d.stroke_width = 1.25;
            d.stroke_color = FRAME_STROKE;
        }
        Shape::Table => {
            let t = el.table.as_ref().unwrap();
            rough_polygon(&mut d.stroke, &mut d.stroke_detail, &b.corners(), r, &mut rng);
            let mut y = b.min.y;
            for h in &t.rows[..t.rows.len() - 1] {
                y += h;
                rough_line(&mut d.stroke, v2(b.min.x, y), v2(b.max.x, y), r * 0.5, 1, &mut rng);
            }
            let mut x = b.min.x;
            for w in &t.cols[..t.cols.len() - 1] {
                x += w;
                rough_line(&mut d.stroke, v2(x, b.min.y), v2(x, b.max.y), r * 0.5, 1, &mut rng);
            }
            d.stroke_width = el.style.width.min(2.0);
        }
        Shape::Text | Shape::Code | Shape::Math | Shape::Image => {}
    }
    d
}

pub const FRAME_STROKE: u32 = 0x9a9aac;
