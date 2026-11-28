use crate::app::View;
use crate::model::scene::{Rect, V2};
use crate::render::paint::{HACHURE_TINT_BELOW_PX, SINGLE_PASS_BELOW_PX, ink};
use crate::render::rough::{Drawable, Seg};
use crate::render::theme;
use gpui::{Bounds, Corners, RenderImage, Rgba, Window, point, px, size};
use std::rc::Rc;
use std::sync::Arc;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

const MAX_SIDE_PX: f32 = 4096.0;
const MAX_AREA_PX: f32 = 4_000_000.0;
const MAX_CACHED_PX: u64 = 48_000_000;
const REUSE_WHILE_ZOOMING: f32 = 1.25;
const SETTLED_TOLERANCE: f32 = 0.01;
const FRAME_BUDGET_MS: f64 = 8.0;
const KEEP_UNUSED_FRAMES: u64 = 120;

pub struct Bitmap {
    drawable: Rc<Drawable>,
    alpha: f32,
    dark: bool,
    no_stroke: bool,
    scale: f32,
    origin: V2,
    pixels: (u32, u32),
    image: Option<Arc<RenderImage>>,
    used: u64,
}

impl Bitmap {
    fn same_content(&self, d: &Rc<Drawable>, alpha: f32, no_stroke: bool) -> bool {
        Rc::ptr_eq(&self.drawable, d) && self.alpha == alpha && self.no_stroke == no_stroke && self.dark == theme::is_dark()
    }

    fn area(&self) -> u64 {
        self.pixels.0 as u64 * self.pixels.1 as u64
    }
}

#[derive(Default)]
pub struct BitmapCache {
    entries: crate::model::hash::FastMap<u64, Bitmap>,
    frame: u64,
    last_zoom: f32,
}

pub struct RasterPass<'a> {
    cache: &'a mut BitmapCache,
    scale_factor: f32,
    zooming: bool,
    deadline: f64,
    out_of_budget: bool,
    pending: bool,
}

pub struct Shape<'a> {
    pub id: u64,
    pub drawable: &'a Rc<Drawable>,
    pub ink: Rect,
    pub alpha: f32,
    pub no_stroke: bool,
}

impl BitmapCache {
    pub fn begin<'a>(&'a mut self, view: &View, window: &Window) -> RasterPass<'a> {
        self.frame += 1;
        let zooming = self.last_zoom != view.zoom;
        self.last_zoom = view.zoom;
        RasterPass {
            cache: self,
            scale_factor: window.scale_factor(),
            zooming,
            deadline: crate::platform::now_ms() + FRAME_BUDGET_MS,
            out_of_budget: false,
            pending: false,
        }
    }

}

impl RasterPass<'_> {
    pub fn paint(&mut self, s: &Shape, view: &View, window: &mut Window) -> bool {
        let target = view.zoom * self.scale_factor;
        let ink = s.ink.inflate(2.0 / target);
        let (w, h) = ((ink.size().x * target).ceil(), (ink.size().y * target).ceil());
        if !(w >= 1.0 && h >= 1.0) || w > MAX_SIDE_PX || h > MAX_SIDE_PX || w * h > MAX_AREA_PX {
            return false;
        }
        let frame = self.cache.frame;
        let current = self.cache.entries.get(&s.id).filter(|b| b.same_content(s.drawable, s.alpha, s.no_stroke));
        let has_current = current.is_some();
        let ratio = current.map(|b| b.scale / target);
        let settled = ratio.is_some_and(|r| (r - 1.0).abs() < SETTLED_TOLERANCE);
        let usable = ratio.is_some_and(|r| r < REUSE_WHILE_ZOOMING && r > 1.0 / REUSE_WHILE_ZOOMING);
        let render = !settled && !(self.zooming && usable) && self.has_budget();
        if render {
            let image = rasterize(s, ink, target, view.zoom, w as u32, h as u32);
            let fresh = Bitmap {
                drawable: s.drawable.clone(),
                alpha: s.alpha,
                dark: theme::is_dark(),
                no_stroke: s.no_stroke,
                scale: target,
                origin: ink.min,
                pixels: (w as u32, h as u32),
                image,
                used: frame,
            };
            if let Some(old) = self.cache.entries.insert(s.id, fresh).and_then(|b| b.image) {
                let _ = window.drop_image(old);
            }
        } else if !settled {
            self.pending = true;
            if !has_current {
                return false;
            }
        }
        let Some(b) = self.cache.entries.get_mut(&s.id) else { return false };
        b.used = frame;
        let Some(img) = b.image.clone() else { return true };
        let o = view.to_screen(b.origin);
        let k = view.zoom / b.scale;
        let bounds = Bounds { origin: point(px(o.x), px(o.y)), size: size(px(b.pixels.0 as f32 * k), px(b.pixels.1 as f32 * k)) };
        window.paint_image(bounds, bounds, Corners::default(), img, 0, false).is_ok()
    }

    fn has_budget(&mut self) -> bool {
        if self.out_of_budget {
            return false;
        }
        self.out_of_budget = crate::platform::now_ms() >= self.deadline;
        !self.out_of_budget
    }

    pub fn finish(self, window: &mut Window) {
        let frame = self.cache.frame;
        let mut total: u64 = self.cache.entries.values().map(Bitmap::area).sum();
        let mut stale: Vec<(u64, u64)> = self.cache.entries.iter().filter(|(_, b)| b.used < frame).map(|(id, b)| (b.used, *id)).collect();
        stale.sort();
        for (used, id) in stale {
            if used + KEEP_UNUSED_FRAMES >= frame && total <= MAX_CACHED_PX {
                continue;
            }
            if let Some(b) = self.cache.entries.remove(&id) {
                total -= b.area();
                if let Some(img) = b.image {
                    let _ = window.drop_image(img);
                }
            }
        }
        if self.pending {
            window.request_animation_frame();
        }
    }
}

fn rgba8(c: gpui::Hsla) -> (u8, u8, u8, u8) {
    let c = Rgba::from(c);
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    (b(c.r), b(c.g), b(c.b), b(c.a))
}

fn paint_of(c: gpui::Hsla) -> Paint<'static> {
    let (r, g, b, a) = rgba8(c);
    let mut p = Paint::default();
    p.set_color_rgba8(r, g, b, a);
    p.anti_alias = true;
    p
}

fn polygon(poly: &[V2], at: &impl Fn(V2) -> V2) -> Option<tiny_skia::Path> {
    let mut b = PathBuilder::new();
    for (i, p) in poly.iter().enumerate() {
        let q = at(*p);
        if i == 0 { b.move_to(q.x, q.y) } else { b.line_to(q.x, q.y) }
    }
    b.close();
    b.finish()
}

fn segments<'a>(segs: impl Iterator<Item = &'a Seg>, at: &impl Fn(V2) -> V2) -> Option<tiny_skia::Path> {
    let mut b = PathBuilder::new();
    for seg in segs {
        match *seg {
            Seg::Move(p) => {
                let q = at(p);
                b.move_to(q.x, q.y);
            }
            Seg::Line(p) => {
                let q = at(p);
                b.line_to(q.x, q.y);
            }
            Seg::Quad { ctrl, to } => {
                let (c, t) = (at(ctrl), at(to));
                b.quad_to(c.x, c.y, t.x, t.y);
            }
        }
    }
    b.finish()
}

fn round_stroke(width: f32) -> Stroke {
    Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() }
}

fn rasterize(s: &Shape, ink_rect: Rect, scale: f32, zoom: f32, w: u32, h: u32) -> Option<Arc<RenderImage>> {
    let d = s.drawable.as_ref();
    let mut pm = Pixmap::new(w, h)?;
    let at = |p: V2| (p - ink_rect.min) * scale;
    let id = Transform::identity();
    let a = s.alpha;
    let mut drew = false;
    for (poly, fill) in &d.solids {
        if let Some(path) = polygon(poly, &at) {
            pm.fill_path(&path, &paint_of(ink(*fill, a)), FillRule::Winding, id, None);
            drew = true;
        }
    }
    for (poly, fill) in &d.ribbons {
        if let Some(path) = polygon(poly, &at) {
            pm.fill_path(&path, &paint_of(ink(*fill, a)), FillRule::Winding, id, None);
            drew = true;
        }
    }
    if d.hachure_gap * zoom < HACHURE_TINT_BELOW_PX && !d.hachure_area.is_empty() {
        let tint = (d.hachure_width / d.hachure_gap.max(1.0)).min(1.0);
        for poly in &d.hachure_area {
            if let Some(path) = polygon(poly, &at) {
                pm.fill_path(&path, &paint_of(ink(d.hachure_color, a * tint)), FillRule::EvenOdd, id, None);
                drew = true;
            }
        }
    } else if let Some(path) = segments(d.hachure.iter(), &at) {
        pm.stroke_path(&path, &paint_of(ink(d.hachure_color, a)), &round_stroke(d.hachure_width * scale), id, None);
        drew = true;
    }
    if !s.no_stroke {
        let detail = d.extent * zoom >= SINGLE_PASS_BELOW_PX;
        let segs = d.stroke.iter().chain(d.stroke_detail.iter().filter(|_| detail));
        if let Some(path) = segments(segs, &at) {
            pm.stroke_path(&path, &paint_of(ink(d.stroke_color, a)), &round_stroke(d.stroke_width * scale), id, None);
            drew = true;
        }
    }
    if !drew {
        return None;
    }
    let mut buf = pm.take();
    for px in buf.chunks_exact_mut(4) {
        let alpha = px[3];
        if alpha > 0 && alpha < 255 {
            let un = |c: u8| ((c as u32 * 255 + alpha as u32 / 2) / alpha as u32).min(255) as u8;
            px[0] = un(px[0]);
            px[1] = un(px[1]);
            px[2] = un(px[2]);
        }
        px.swap(0, 2);
    }
    let img = image::RgbaImage::from_raw(w, h, buf)?;
    Some(Arc::new(RenderImage::new([image::Frame::new(img)])))
}
