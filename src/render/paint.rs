use crate::app::{ACCENT, View};
use crate::math::{MFont, MathLayout};
use crate::render::rough::{Drawable, Seg};
use crate::model::scene::{Element, FillStyle, Paper, Rect, Shape, Tool, V2, v2};
use crate::model::text::{CODE_BG, CODE_FG, RichText, highlight_code_line};
use crate::render::raster::RasterPass;
use crate::render::theme;
use gpui::{
    App, BorderStyle, Bounds, ContentMask, Corners, FillOptions, FillRule, Font, FontStyle, FontWeight, Hsla, LineCap,
    LineJoin, Path, PathBuilder, PathStyle, Pixels, Point, RenderImage, SharedString, StrokeOptions, TextAlign,
    TextRun, Window, canvas, font, point, prelude::*, px, quad, rgb, size,
};
use std::sync::Arc;

pub const MATH_FONT: &str = "STIX Two Text";
pub const SYMBOL_FONT: &str = "Noto Sans Math";

pub fn math_font(f: MFont) -> Font {
    match f {
        MFont::Upright => font(MATH_FONT),
        MFont::Italic => {
            let mut x = font(MATH_FONT);
            x.style = FontStyle::Italic;
            x
        }
        MFont::Bold => {
            let mut x = font(MATH_FONT);
            x.weight = FontWeight::BOLD;
            x
        }
        MFont::Symbol => font(SYMBOL_FONT),
    }
}

pub fn text_run(len: usize, f: Font, c: Hsla) -> TextRun {
    TextRun { len, font: f, color: c, background_color: None, underline: None, strikethrough: None }
}

pub struct MathPaint {
    pub layout: Rc<MathLayout>,
    pub origin: V2,
    pub color: u32,
}
use std::rc::Rc;

pub fn color(c: u32) -> Hsla {
    rgb(c).into()
}

pub fn color_a(c: u32, a: f32) -> Hsla {
    let mut h: Hsla = rgb(c).into();
    h.a *= a;
    h
}

pub(crate) fn ink(c: u32, a: f32) -> Hsla {
    color_a(theme::canvas(c), a)
}

fn spx(view: &View, p: V2) -> Point<Pixels> {
    let s = view.to_screen(p);
    point(px(s.x), px(s.y))
}

fn rect_bounds(a: V2, b: V2) -> Bounds<Pixels> {
    Bounds { origin: point(px(a.x), px(a.y)), size: size(px(b.x - a.x), px(b.y - a.y)) }
}

pub struct ImagePaint {
    pub rect: Rect,
    pub data: Option<Arc<RenderImage>>,
}

pub struct PaintItem {
    pub id: u64,
    pub ink: Rect,
    pub bitmap: bool,
    pub drawable: Rc<Drawable>,
    pub alpha: f32,
    pub code_box: Option<Rect>,
    pub math: Option<MathPaint>,
    pub image: Option<ImagePaint>,
    pub texts: Vec<TextPaint>,
    pub no_stroke: bool,
}

#[derive(Clone, Copy)]
pub enum TextKind {
    Hand(u32, bool),
    Code,
}

pub struct TextPaint {
    pub text: RichText,
    pub origin: V2,
    pub kind: TextKind,
    pub font_size: f32,
    pub clip: Option<Rect>,
}

pub fn element_texts(el: &Element) -> Vec<TextPaint> {
    let block = |text: &RichText, origin: V2, kind: TextKind| TextPaint {
        text: text.clone(),
        origin,
        kind,
        font_size: el.style.font_size,
        clip: None,
    };
    match el.shape {
        Shape::Text => vec![block(&el.text, el.points[0], TextKind::Hand(el.style.stroke, false))],
        Shape::Code => {
            let pad = crate::model::scene::CODE_PAD;
            vec![block(&el.text, el.points[0] + v2(pad, pad), TextKind::Code)]
        }
        Shape::Table => {
            let Some(t) = el.table.as_ref() else { return Vec::new() };
            let pad = v2(crate::model::scene::CELL_PAD_X, crate::model::scene::CELL_PAD_Y);
            let mut out = Vec::new();
            for (r, row) in t.cells.iter().enumerate() {
                for (c, cell) in row.iter().enumerate() {
                    if cell.len() > 0 {
                        let kind = TextKind::Hand(el.style.stroke, t.header && r == 0);
                        let cell_min = el.points[0] + t.cell_origin(r, c);
                        let cell_rect = Rect { min: cell_min, max: cell_min + v2(t.cols[c], t.rows[r]) };
                        out.push(TextPaint { clip: Some(cell_rect), ..block(cell, cell_min + pad, kind) });
                    }
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

pub struct Frame {
    pub items: Vec<PaintItem>,
    pub view: View,
    pub paper: Paper,
    pub selection: Vec<Rect>,
    pub handles: Option<Rect>,
    pub group: Option<Rect>,
    pub marquee: Option<Rect>,
    pub bind_hover: Option<Rect>,
    pub edit_cell: Option<Rect>,
    pub guides: Vec<(V2, V2)>,
    pub mask: Option<Rect>,
    pub bitmaps: Option<Rc<std::cell::RefCell<crate::render::raster::BitmapCache>>>,
}

pub fn stroke_options(width: f32) -> PathStyle {
    PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        miter_limit: 4.0,
    })
}

fn segs_paths(segs: &[Seg], view: &View, width: f32) -> Vec<Path> {
    let r = width * 0.5;
    let mut b = PathBuilder::fill().with_style(PathStyle::Fill(FillOptions { fill_rule: FillRule::NonZero }));
    let mut any = false;
    let mut chain: Vec<(V2, V2, V2)> = Vec::new();
    let mut at = v2(0., 0.);
    for seg in segs {
        match *seg {
            Seg::Move(p) => {
                any |= outline_chain(&mut b, &chain, r);
                chain.clear();
                at = view.to_screen(p);
            }
            Seg::Line(p) => push_piece(&mut chain, &mut at, None, view.to_screen(p)),
            Seg::Quad { ctrl, to } => push_piece(&mut chain, &mut at, Some(view.to_screen(ctrl)), view.to_screen(to)),
        }
    }
    any |= outline_chain(&mut b, &chain, r);
    if !any {
        return Vec::new();
    }
    b.build().ok().into_iter().collect()
}

fn push_piece(chain: &mut Vec<(V2, V2, V2)>, at: &mut V2, ctrl: Option<V2>, to: V2) {
    let short = |a: V2, b: V2| (b - a).len() < MIN_PIECE_PX;
    match chain.last_mut() {
        Some(last) if short(last.0, last.2) && short(*at, to) => {
            last.2 = to;
            last.1 = (last.0 + to) * 0.5;
        }
        _ => chain.push((*at, ctrl.unwrap_or((*at + to) * 0.5), to)),
    }
    *at = to;
}

struct Offset {
    start: V2,
    end: V2,
    ctrl: V2,
    n0: V2,
    n2: V2,
    k: V2,
    t0: V2,
    t2: V2,
}

fn unit(d: V2) -> Option<V2> {
    (d.len() > 1e-3).then(|| d.norm())
}

fn offset(&(p0, c, p2): &(V2, V2, V2), r: f32) -> Option<Offset> {
    let t0 = unit(c - p0).or_else(|| unit(p2 - p0))?;
    let t2 = unit(p2 - c).or_else(|| unit(p2 - p0))?;
    let (n0, n2) = (t0.perp(), t2.perp());
    let bis = unit(n0 + n2).unwrap_or(n0);
    let k = bis * (r / (bis.x * n0.x + bis.y * n0.y).max(0.35));
    Some(Offset { start: p0, end: p2, ctrl: c, n0, n2, k, t0, t2 })
}

fn outline_chain(b: &mut PathBuilder, chain: &[(V2, V2, V2)], r: f32) -> bool {
    let pt = |v: V2| point(px(v.x), px(v.y));
    let segs: Vec<Offset> = chain.iter().filter_map(|s| offset(s, r)).collect();
    let (Some(first), Some(last)) = (segs.first(), segs.last()) else {
        let Some(&(p, _, _)) = chain.first() else { return false };
        b.move_to(pt(p + v2(r, 0.)));
        b.curve_to(pt(p + v2(0., r)), pt(p + v2(r, r)));
        b.curve_to(pt(p - v2(r, 0.)), pt(p + v2(-r, r)));
        b.curve_to(pt(p - v2(0., r)), pt(p - v2(r, r)));
        b.curve_to(pt(p + v2(r, 0.)), pt(p + v2(r, -r)));
        b.close();
        return true;
    };
    b.move_to(pt(first.start + first.n0 * r));
    let mut cur = first.start + first.n0 * r;
    for s in &segs {
        let from = s.start + s.n0 * r;
        if (from - cur).len() > 1e-3 {
            b.line_to(pt(from));
        }
        cur = s.end + s.n2 * r;
        b.curve_to(pt(cur), pt(s.ctrl + s.k));
    }
    let (e, n, t) = (last.end, last.n2, last.t2);
    b.curve_to(pt(e + t * r), pt(e + (n + t) * r));
    b.curve_to(pt(e - n * r), pt(e + (t - n) * r));
    cur = e - n * r;
    for s in segs.iter().rev() {
        let from = s.end - s.n2 * r;
        if (from - cur).len() > 1e-3 {
            b.line_to(pt(from));
        }
        cur = s.start - s.n0 * r;
        b.curve_to(pt(cur), pt(s.ctrl - s.k));
    }
    let (p, n, t) = (first.start, first.n0, first.t0);
    b.curve_to(pt(p - t * r), pt(p - (n + t) * r));
    b.curve_to(pt(p + n * r), pt(p + (n - t) * r));
    b.close();
    true
}

fn polygon_path(poly: &[V2], view: &View, rule: Option<FillRule>) -> Option<Path> {
    let mut b = match rule {
        Some(fill_rule) => PathBuilder::fill().with_style(PathStyle::Fill(FillOptions { fill_rule })),
        None => PathBuilder::fill(),
    };
    let pts: Vec<_> = poly.iter().map(|p| spx(view, *p)).collect();
    b.add_polygon(&pts, true);
    b.build().ok()
}

pub struct ScreenPaths {
    view: (u32, u32, u32),
    solids: Vec<Option<Path>>,
    ribbons: Vec<Option<Path>>,
    hachure: Vec<Path>,
    hachure_tint: Option<f32>,
    stroke: Vec<Path>,
}

pub(crate) const HACHURE_TINT_BELOW_PX: f32 = 2.5;
pub(crate) const SINGLE_PASS_BELOW_PX: f32 = 40.0;
const MIN_PIECE_PX: f32 = 4.0;

fn view_key(view: &View) -> (u32, u32, u32) {
    (view.pan.x.to_bits(), view.pan.y.to_bits(), view.zoom.to_bits())
}

fn screen_paths(d: &Drawable, view: &View) -> ScreenPaths {
    let dense = d.hachure_gap * view.zoom < HACHURE_TINT_BELOW_PX && !d.hachure_area.is_empty();
    ScreenPaths {
        view: view_key(view),
        solids: d.solids.iter().map(|(poly, _)| polygon_path(poly, view, None)).collect(),
        ribbons: d.ribbons.iter().map(|(poly, _)| polygon_path(poly, view, Some(FillRule::NonZero))).collect(),
        hachure: if dense {
            d.hachure_area.iter().filter_map(|poly| polygon_path(poly, view, None)).collect()
        } else {
            segs_paths(&d.hachure, view, d.hachure_width * view.zoom)
        },
        hachure_tint: dense.then(|| (d.hachure_width / d.hachure_gap.max(1.0)).min(1.0)),
        stroke: if d.extent * view.zoom < SINGLE_PASS_BELOW_PX {
            segs_paths(&d.stroke, view, d.stroke_width * view.zoom)
        } else {
            let all: Vec<Seg> = d.stroke.iter().chain(&d.stroke_detail).copied().collect();
            segs_paths(&all, view, d.stroke_width * view.zoom)
        },
    }
}

fn paint_math(m: &MathPaint, alpha: f32, view: &View, window: &mut Window, cx: &mut App) {
    let z = view.zoom;
    let c = ink(m.color, alpha);
    for g in &m.layout.glyphs {
        let size = g.size * z;
        if size < 1.5 || g.text.is_empty() {
            continue;
        }
        let f = math_font(g.font);
        let col = if g.error { ink(0xe03131, alpha) } else { c };
        let ts = window.text_system().clone();
        let fid = ts.resolve_font(&f);
        let asc = ts.ascent(fid, px(size));
        let desc = ts.descent(fid, px(size)).abs();
        let line = ts.shape_line(SharedString::from(g.text.clone()), px(size), &[text_run(g.text.len(), f, col)], None);
        let p = view.to_screen(m.origin + v2(g.x, g.y));
        let _ = line.paint(point(px(p.x), px(p.y) - asc), asc + desc, TextAlign::Left, None, window, cx);
    }
    for (a, b) in &m.layout.rules {
        let (p, q) = (view.to_screen(m.origin + *a), view.to_screen(m.origin + *b));
        let q = v2(q.x.max(p.x + 1.0), q.y.max(p.y + 1.0));
        window.paint_quad(gpui::fill(rect_bounds(p, q), c));
    }
    for (pts, w) in &m.layout.paths {
        let lw = (w * z).max(1.0);
        let mut b = PathBuilder::stroke(px(lw)).with_style(PathStyle::Stroke(StrokeOptions {
            line_width: lw,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            miter_limit: 4.0,
        }));
        for (i, p) in pts.iter().enumerate() {
            let s = spx(view, m.origin + *p);
            if i == 0 { b.move_to(s) } else { b.line_to(s) }
        }
        if let Ok(path) = b.build() {
            window.paint_path(path, c);
        }
    }
}

fn paint_item(item: &PaintItem, view: &View, raster: Option<&mut RasterPass>, window: &mut Window, cx: &mut App) {
    let a = item.alpha;
    if let Some(r) = item.code_box {
        let (p, q) = (view.to_screen(r.min), view.to_screen(r.max));
        window.paint_quad(quad(
            rect_bounds(p, q),
            px(10. * view.zoom),
            color_a(CODE_BG, a),
            px(0.),
            gpui::transparent_black(),
            BorderStyle::Solid,
        ));
    }
    let shape = crate::render::raster::Shape { id: item.id, drawable: &item.drawable, ink: item.ink, alpha: a, no_stroke: item.no_stroke };
    if !(item.bitmap && raster.is_some_and(|r| r.paint(&shape, view, window))) {
        paint_vectors(item, view, window);
    }
    paint_overlays(item, view, window, cx);
}

fn paint_vectors(item: &PaintItem, view: &View, window: &mut Window) {
    let d = &item.drawable;
    let a = item.alpha;
    let mut cached = d.screen.borrow_mut();
    if cached.as_ref().is_none_or(|c| c.view != view_key(view)) {
        *cached = Some(screen_paths(d, view));
    }
    let paths = cached.as_ref().unwrap();
    for ((_, fill), path) in d.solids.iter().zip(&paths.solids) {
        if let Some(path) = path {
            window.paint_path(path.clone(), ink(*fill, a));
        }
    }
    for ((_, fill), path) in d.ribbons.iter().zip(&paths.ribbons) {
        if let Some(path) = path {
            window.paint_path(path.clone(), ink(*fill, a));
        }
    }
    let hachure_alpha = a * paths.hachure_tint.unwrap_or(1.0);
    for path in &paths.hachure {
        window.paint_path(path.clone(), ink(d.hachure_color, hachure_alpha));
    }
    if !item.no_stroke {
        for path in &paths.stroke {
            window.paint_path(path.clone(), ink(d.stroke_color, a));
        }
    }
}

fn paint_overlays(item: &PaintItem, view: &View, window: &mut Window, cx: &mut App) {
    let a = item.alpha;
    if let Some(img) = &item.image {
        let (p, q) = (view.to_screen(img.rect.min), view.to_screen(img.rect.max));
        let b = rect_bounds(p, q);
        match &img.data {
            Some(data) => {
                let _ = window.paint_image(b, b, Corners::default(), data.clone(), 0, false);
                if a < 1.0 {
                    window.paint_quad(gpui::fill(b, color_a(theme::bg(), 1.0 - a)));
                }
            }
            None => {
                window.paint_quad(quad(b, px(4.), ink(0xf1f3f5, a), px(1.), ink(0xced4da, a), BorderStyle::Solid));
                let c = b.center();
                let r = (f32::from(b.size.width).min(f32::from(b.size.height)) * 0.15).min(28.0);
                window.paint_quad(gpui::fill(
                    Bounds { origin: point(c.x - px(r), c.y - px(r)), size: size(px(r * 2.0), px(r * 2.0)) },
                    ink(0xdee2e6, a),
                ).corner_radii(px(r)));
            }
        }
    }
    if let Some(m) = &item.math {
        paint_math(m, a, view, window, cx);
    }
    for t in &item.texts {
        paint_text(t, a, view, window, cx);
    }
}

pub fn paint_thumbnail(els: &[Element], b: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    window.with_content_mask(Some(ContentMask { bounds: b }), |window| paint_thumbnail_clipped(els, b, window, cx));
}

fn hand_line_runs(t: &RichText, line: std::ops::Range<usize>, base: u32, bold_all: bool, alpha: f32) -> Vec<TextRun> {
    let mut runs: Vec<TextRun> = Vec::new();
    let mut last = None;
    for i in line {
        let m = t.marks[i];
        let bold = bold_all || m.bold;
        let style = (m.color, m.highlight, bold);
        let len = t.chars[i].len_utf8();
        match runs.last_mut() {
            Some(run) if last == Some(style) => run.len += len,
            _ => {
                let mut f = font(crate::app::HAND_FONT);
                if bold {
                    f.weight = FontWeight::BOLD;
                }
                let mut run = text_run(len, f, ink(m.color.unwrap_or(base), alpha));
                run.background_color = m.highlight.map(|c| ink(c, alpha));
                runs.push(run);
                last = Some(style);
            }
        }
    }
    runs
}

fn code_line_runs(t: &RichText, line: std::ops::Range<usize>, text: &str, alpha: f32) -> Vec<TextRun> {
    let mut colors = vec![CODE_FG; text.len()];
    for (r, c) in highlight_code_line(text) {
        colors[r].fill(c);
    }
    let mut runs: Vec<TextRun> = Vec::new();
    let mut last = None;
    for ((b, ch), i) in text.char_indices().zip(line) {
        let style = (colors[b], t.marks[i].bold);
        match runs.last_mut() {
            Some(run) if last == Some(style) => run.len += ch.len_utf8(),
            _ => {
                let mut f = font(crate::app::MONO_FONT);
                if style.1 {
                    f.weight = FontWeight::BOLD;
                }
                runs.push(text_run(ch.len_utf8(), f, color_a(style.0, alpha)));
                last = Some(style);
            }
        }
    }
    runs
}

fn paint_thumbnail_clipped(els: &[Element], b: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let Some(bb) = els.iter().map(crate::render::rough::ink_bounds).reduce(|a, c| a.union(&c)) else { return };
    let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
    let sz = bb.size();
    let zoom = (w / sz.x.max(1.0)).min(h / sz.y.max(1.0)).min(1.5);
    if !(zoom > 0.0 && zoom.is_finite()) {
        return;
    }
    let origin = v2(f32::from(b.origin.x), f32::from(b.origin.y)) + (v2(w, h) - sz * zoom) * 0.5;
    let view = View { pan: origin * (1.0 / zoom) - bb.min, zoom };
    for el in els {
        let d = Rc::new(crate::render::rough::generate(el));
        let item = PaintItem {
            id: el.id,
            ink: crate::render::rough::ink_bounds(el),
            bitmap: false,
            drawable: d,
            alpha: el.style.opacity,
            code_box: (el.shape == Shape::Code).then(|| el.bounds()),
            math: None,
            image: (el.shape == Shape::Image).then(|| ImagePaint { rect: el.bounds(), data: None }),
            texts: if el.style.font_size * zoom < 3.0 { Vec::new() } else { element_texts(el) },
            no_stroke: false,
        };
        paint_item(&item, &view, None, window, cx);
    }
}

fn paint_text(t: &TextPaint, alpha: f32, view: &View, window: &mut Window, cx: &mut App) {
    if t.font_size * view.zoom < 2.0 {
        return;
    }
    let mask = t.clip.map(|r| ContentMask { bounds: rect_bounds(view.to_screen(r.min), view.to_screen(r.max)) });
    window.with_content_mask(mask, |window| paint_text_lines(t, alpha, view, window, cx));
}

fn paint_text_lines(t: &TextPaint, alpha: f32, view: &View, window: &mut Window, cx: &mut App) {
    let fs = t.font_size * view.zoom;
    let line_h = t.font_size * crate::model::scene::TEXT_LINE_HEIGHT;
    for (i, line) in t.text.lines().into_iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let text = t.text.slice(line.clone());
        let runs = match t.kind {
            TextKind::Code => code_line_runs(&t.text, line, &text, alpha),
            TextKind::Hand(base, bold) => hand_line_runs(&t.text, line, base, bold, alpha),
        };
        let shaped = window.text_system().shape_line(SharedString::from(text), px(fs), &runs, None);
        let p = view.to_screen(t.origin + v2(0., i as f32 * line_h));
        let (at, h) = (point(px(p.x), px(p.y)), px(line_h * view.zoom));
        let line_top = t.origin.y + i as f32 * line_h;
        for (x0, x1, c) in highlight_spans(&runs, |byte| f32::from(shaped.x_for_index(byte)) / view.zoom) {
            let outline = crate::render::rough::marker_outline(t.origin.x + x0, t.origin.x + x1, line_top, line_h, crate::render::rough::marker_seed(t.origin.x + x0, line_top));
            let mut b = PathBuilder::fill();
            b.add_polygon(&outline.iter().map(|p| spx(view, *p)).collect::<Vec<_>>(), true);
            if let Ok(path) = b.build() {
                window.paint_path(path, c);
            }
        }
        let _ = shaped.paint(at, h, TextAlign::Left, None, window, cx);
    }
}

fn highlight_spans(runs: &[TextRun], x_at: impl Fn(usize) -> f32) -> Vec<(f32, f32, Hsla)> {
    let mut spans: Vec<(usize, usize, Hsla)> = Vec::new();
    let mut start = 0;
    for run in runs {
        let end = start + run.len;
        if let Some(bg) = run.background_color {
            match spans.last_mut() {
                Some(span) if span.1 == start && span.2 == bg => span.1 = end,
                _ => spans.push((start, end, bg)),
            }
        }
        start = end;
    }
    spans.into_iter().map(|(a, b, c)| (x_at(a), x_at(b), c)).collect()
}

fn paint_dashed_rect(r: Rect, view: &View, c: Hsla, window: &mut Window) {
    let mut b = PathBuilder::stroke(px(1.)).dash_array(&[px(5.), px(4.)]);
    let corners = r.corners().map(|p| spx(view, p));
    b.add_polygon(&corners, true);
    if let Ok(path) = b.build() {
        window.paint_path(path, c);
    }
}

fn paint_handle(center: V2, window: &mut Window) {
    let s = 8.0;
    window.paint_quad(quad(
        rect_bounds(center - v2(s / 2., s / 2.), center + v2(s / 2., s / 2.)),
        px(2.),
        color(theme::ui(0xffffff)),
        px(1.),
        color(ACCENT),
        BorderStyle::Solid,
    ));
}

fn paint_lines(lines: &[(V2, V2)], c: Hsla, window: &mut Window) {
    if lines.is_empty() {
        return;
    }
    let mut b = PathBuilder::stroke(px(1.));
    for (a, e) in lines {
        b.move_to(point(px(a.x), px(a.y)));
        b.line_to(point(px(e.x), px(e.y)));
    }
    if let Ok(path) = b.build() {
        window.paint_path(path, c);
    }
}

fn grid_indices(from: f32, to: f32, step: f32) -> std::ops::Range<i64> {
    let lo = (from as f64 / step as f64).floor();
    let hi = (to as f64 / step as f64).ceil();
    if !(lo.is_finite() && hi.is_finite()) {
        return 0..0;
    }
    let lo = lo as i64;
    lo..(hi as i64).clamp(lo, lo + 4096)
}

fn paint_paper(paper: Paper, view: &View, w: f32, h: f32, window: &mut Window) {
    let tl = view.to_world(v2(0., 0.));
    let br = view.to_world(v2(w, h));
    let z = view.zoom;
    match paper {
        Paper::Blank => {}
        Paper::Dots | Paper::Grid => {
            let mut step = 20.0;
            while step * z < 10.0 {
                step *= 5.0;
            }
            if paper == Paper::Dots {
                let dot = color(theme::canvas(0xcfd0da));
                for iy in grid_indices(tl.y, br.y, step) {
                    for ix in grid_indices(tl.x, br.x, step) {
                        let s = view.to_screen(v2(ix as f32 * step, iy as f32 * step));
                        window.paint_quad(gpui::fill(rect_bounds(s - v2(1., 1.), s + v2(1., 1.)), dot));
                    }
                }
            } else {
                let (mut minor, mut major) = (Vec::new(), Vec::new());
                for ix in grid_indices(tl.x, br.x, step) {
                    let sx = view.to_screen(v2(ix as f32 * step, 0.)).x;
                    let l = (v2(sx, 0.), v2(sx, h));
                    if ix.rem_euclid(5) == 0 { major.push(l) } else { minor.push(l) }
                }
                for iy in grid_indices(tl.y, br.y, step) {
                    let sy = view.to_screen(v2(0., iy as f32 * step)).y;
                    let l = (v2(0., sy), v2(w, sy));
                    if iy.rem_euclid(5) == 0 { major.push(l) } else { minor.push(l) }
                }
                paint_lines(&minor, color(theme::canvas(0xeef0f5)), window);
                paint_lines(&major, color(theme::canvas(0xdde1ea)), window);
            }
        }
        Paper::Ruled => {
            let step = 32.0;
            if step * z < 6.0 {
                return;
            }
            let lines: Vec<_> = grid_indices(tl.y, br.y, step)
                .map(|i| {
                    let sy = view.to_screen(v2(0., i as f32 * step)).y;
                    (v2(0., sy), v2(w, sy))
                })
                .collect();
            paint_lines(&lines, color(theme::canvas(0xc9dcf5)), window);
            let mx = view.to_screen(v2(-48., 0.)).x;
            if mx > 0.0 && mx < w {
                paint_lines(&[(v2(mx, 0.), v2(mx, h))], color(theme::canvas(0xf3b0b0)), window);
            }
        }
        Paper::Isometric => {
            let l = 32.0;
            if l * z < 10.0 {
                return;
            }
            let t = (30f32).to_radians().tan();
            let dx = l * 30f32.to_radians().cos();
            let mut lines: Vec<_> = grid_indices(tl.x, br.x, dx)
                .map(|i| {
                    let sx = view.to_screen(v2(i as f32 * dx, 0.)).x;
                    (v2(sx, 0.), v2(sx, h))
                })
                .collect();
            let corners = [tl, v2(br.x, tl.y), br, v2(tl.x, br.y)];
            for sign in [1.0f32, -1.0] {
                let cs = corners.map(|q| q.y - sign * t * q.x);
                let c_min = cs.iter().cloned().fold(f32::MAX, f32::min);
                let c_max = cs.iter().cloned().fold(f32::MIN, f32::max);
                for i in grid_indices(c_min, c_max + l, l) {
                    let c = i as f32 * l;
                    let a = view.to_screen(v2(tl.x, sign * t * tl.x + c));
                    let b = view.to_screen(v2(br.x, sign * t * br.x + c));
                    lines.push((a, b));
                }
            }
            paint_lines(&lines, color(theme::canvas(0xe3e6ee)), window);
        }
    }
}

pub fn paint_scene(f: &Frame, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let view = &f.view;
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    paint_paper(f.paper, view, w, h, window);

    match &f.bitmaps {
        Some(cache) => {
            let mut cache = cache.borrow_mut();
            let mut pass = cache.begin(view, window);
            for item in &f.items {
                paint_item(item, view, Some(&mut pass), window, cx);
            }
            pass.finish(window);
        }
        None => {
            for item in &f.items {
                paint_item(item, view, None, window, cx);
            }
        }
    }

    if let Some(m) = f.mask {
        let (a, b) = (view.to_screen(m.min), view.to_screen(m.max));
        let c = color(theme::bg());
        for r in [
            rect_bounds(v2(0., 0.), v2(w, a.y.max(0.))),
            rect_bounds(v2(0., b.y.min(h)), v2(w, h)),
            rect_bounds(v2(0., a.y), v2(a.x.max(0.), b.y)),
            rect_bounds(v2(b.x.min(w), a.y), v2(w, b.y)),
        ] {
            if f32::from(r.size.width) > 0.0 && f32::from(r.size.height) > 0.0 {
                window.paint_quad(gpui::fill(r, c));
            }
        }
        return;
    }

    if !f.guides.is_empty() {
        let lines: Vec<(V2, V2)> = f.guides.iter().map(|(a, b)| (view.to_screen(*a), view.to_screen(*b))).collect();
        paint_lines(&lines, color(0xf03e9a), window);
    }

    let accent = color(ACCENT);
    if let Some(r) = f.bind_hover {
        let (a, b) = (view.to_screen(r.min), view.to_screen(r.max));
        window.paint_quad(quad(rect_bounds(a, b), px(4.), color_a(ACCENT, 0.08), px(2.), accent, BorderStyle::Solid));
    }
    for r in &f.selection {
        paint_dashed_rect(*r, view, accent, window);
    }
    if let Some(g) = f.group {
        paint_dashed_rect(g, view, color_a(ACCENT, 0.6), window);
    }
    if let Some(u) = f.handles {
        for c in u.corners() {
            paint_handle(view.to_screen(c), window);
        }
    }
    if let Some(r) = f.edit_cell {
        let (a, b) = (view.to_screen(r.min), view.to_screen(r.max));
        window.paint_quad(quad(rect_bounds(a, b), px(0.), color_a(ACCENT, 0.06), px(2.), accent, BorderStyle::Solid));
    }
    if let Some(r) = f.marquee {
        let (a, b) = (view.to_screen(r.min), view.to_screen(r.max));
        window.paint_quad(quad(rect_bounds(a, b), px(0.), color_a(ACCENT, 0.08), px(1.), accent, BorderStyle::Solid));
    }
}

#[derive(Clone, Copy)]
pub enum Icon {
    Tool(Tool),
    Undo,
    Redo,
    Width(f32),
    Rough(f32),
    Fill(FillStyle),
    Transparent,
    Eye(bool),
    Lock(bool),
    Plus,
    Close,
    Up,
    Down,
    Sharp,
    Round,
    Arrowhead(f32),
    Moon,
    Sun,
    Play,
    Clock,
    Books,
    Layers,
    Menu,
    More,
    Collapse,
    Align(u8),
    Distribute(bool),
    Snap,
    Paper,
    Palette,
    Link,
    Download,
}

fn paint_icon(icon: Icon, b: Bounds<Pixels>, c: Hsla, window: &mut Window) {
    let s = f32::from(b.size.width) / 24.0;
    let (ox, oy) = (f32::from(b.origin.x), f32::from(b.origin.y));
    let p = |x: f32, y: f32| point(px(ox + x * s), px(oy + y * s));
    let mut lw = 1.6 * s;
    let mut fill: Option<Vec<Point<Pixels>>> = None;
    let mut path = PathBuilder::stroke(px(lw));
    let poly = |path: &mut PathBuilder, pts: &[(f32, f32)], closed: bool| {
        let v: Vec<_> = pts.iter().map(|(x, y)| p(*x, *y)).collect();
        path.add_polygon(&v, closed);
    };
    match icon {
        Icon::Width(w) => {
            lw = w * 1.2 * s;
            path = PathBuilder::stroke(px(lw));
            poly(&mut path, &[(4., 12.), (20., 12.)], false);
        }
        Icon::Rough(r) => {
            path.move_to(p(3., 15.));
            let n = 16;
            for i in 1..=n {
                let x = 3. + i as f32 * 18. / n as f32;
                let y = 15. - (x - 3.) * 0.35 + (i as f32 * 1.9).sin() * r * 1.6;
                path.line_to(p(x, y));
            }
        }
        Icon::Fill(fs) => {
            poly(&mut path, &[(4., 4.), (20., 4.), (20., 20.), (4., 20.)], true);
            match fs {
                FillStyle::Solid => fill = Some(vec![p(4., 4.), p(20., 4.), p(20., 20.), p(4., 20.)]),
                _ => {
                    for i in 0..4 {
                        let o = 4. + i as f32 * 4.;
                        poly(&mut path, &[(4., o + 4.), (o + 4., 4.)], false);
                        poly(&mut path, &[(o, 20.), (20., o)], false);
                    }
                    if fs == FillStyle::CrossHatch {
                        for i in 0..4 {
                            let o = 4. + i as f32 * 4.;
                            poly(&mut path, &[(o, 4.), (20., 24. - o)], false);
                        }
                    }
                }
            }
        }
        Icon::Transparent => {
            poly(&mut path, &[(5., 19.), (19., 5.)], false);
            if let Ok(pth) = path.with_style(stroke_options(lw)).build() {
                window.paint_path(pth, color(theme::ui(0xe03131)));
            }
            return;
        }
        Icon::Sharp => poly(&mut path, &[(5., 19.), (5., 5.), (19., 5.)], false),
        Icon::Round => {
            path.move_to(p(5., 19.));
            path.line_to(p(5., 12.));
            path.curve_to(p(12., 5.), p(5., 5.));
            path.line_to(p(19., 5.));
        }
        Icon::Arrowhead(scale) => {
            poly(&mut path, &[(3., 12.), (20., 12.)], false);
            let k = 4.0 + scale * 4.0;
            poly(&mut path, &[(20. - k, 12. - k * 0.75), (20., 12.), (20. - k, 12. + k * 0.75)], false);
        }
        _ => return,
    }
    if let Some(f) = fill {
        let mut fb = PathBuilder::fill();
        fb.add_polygon(&f, true);
        if let Ok(pth) = fb.build() {
            window.paint_path(pth, c);
        }
    }
    if let Ok(pth) = path.with_style(stroke_options(lw)).build() {
        window.paint_path(pth, c);
    }
}

pub fn icon(icon: Icon, c: u32, sz: f32) -> gpui::AnyElement {
    let col = color(theme::ui(c));
    match crate::render::icons::lucide_path(icon) {
        Some(name) => gpui::svg().path(format!("icons/{name}.svg")).size(px(sz)).flex_none().text_color(col).into_any_element(),
        None => canvas(|_, _, _| {}, move |b, _, window, _| paint_icon(icon, b, col, window))
            .size(px(sz))
            .flex_none()
            .into_any_element(),
    }
}
