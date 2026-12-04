mod chrome;
mod panels;
mod tools;

use crate::app::*;
use crate::math::{MFont, Measure};
use crate::render::paint::{self, Frame, Icon, ImagePaint, MathPaint, PaintItem, icon, math_font, paint_scene, text_run};
use crate::render::rough;
use crate::model::scene::*;
use crate::model::scene::Element;
use crate::storage::Version;
use crate::content::templates::TEMPLATES;
use crate::model::text::{CODE_FG, Mark, RichText, highlight_code_line};
use crate::render::theme;
use crate::platform as web;
use gpui::{
    App, Context, DispatchPhase, ElementInputHandler, Entity, FontWeight, HighlightStyle, Hsla,
    HitboxBehavior, KeyUpEvent, MouseButton, MouseMoveEvent, MouseUpEvent, PinchEvent, Render,
    ScrollEvent, SharedString, StyledText, TextRun, TouchDragEvent, Window, canvas, div, font,
    prelude::*, px,
};

fn color(c: u32) -> Hsla {
    paint::color(theme::ui(c))
}

fn ink_a(c: u32, a: f32) -> Hsla {
    paint::color_a(theme::canvas(c), a)
}
use crate::model::hash::FastHasher as DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

const ACCENT_LIGHT: u32 = 0xe0dfff;
const ISLAND_BORDER: u32 = 0xececf4;
const MUTED: u32 = 0x8b8b9a;
const TEXT: u32 = 0x1b1b1f;
const SELECTION_BG: u32 = 0xb4d5fe;
const CODE_SELECTION_BG: u32 = 0x2d5282;

const STROKE_COLORS: [u32; 6] = [0x1e1e1e, 0xe03131, 0x2f9e44, 0x1971c2, 0xf08c00, 0x9c36b5];
const FILL_COLORS: [Option<u32>; 5] = [None, Some(0xffc9c9), Some(0xb2f2bb), Some(0xa5d8ff), Some(0xffec99)];
const HIGHLIGHTS: [Option<u32>; 5] = [None, Some(0xffec99), Some(0xb2f2bb), Some(0xffc9c9), Some(0xa5d8ff)];
const FONT_SIZES: [(&str, f32); 4] = [("S", 16.0), ("M", 20.0), ("L", 28.0), ("XL", 36.0)];

fn hash_f32s<H: Hasher>(h: &mut H, v: &[f32]) {
    for f in v {
        f.to_bits().hash(h);
    }
}

fn drawable_key(el: &Element) -> u64 {
    let mut h = DefaultHasher::default();
    el.shape.hash(&mut h);
    el.seed.hash(&mut h);
    for p in &el.points {
        hash_f32s(&mut h, &[p.x, p.y]);
    }
    hash_f32s(&mut h, &el.pressures);
    let s = &el.style;
    (s.stroke, s.fill, s.fill_style as u8, s.rounded).hash(&mut h);
    hash_f32s(&mut h, &[s.width, s.roughness, s.arrowhead, el.measured.x, el.measured.y]);
    if let Some(t) = &el.table {
        hash_f32s(&mut h, &t.cols);
        hash_f32s(&mut h, &t.rows);
        t.header.hash(&mut h);
    }
    h.finish()
}

fn text_key<H: Hasher>(h: &mut H, t: &RichText) {
    t.chars.hash(h);
    for m in &t.marks {
        m.bold.hash(h);
    }
}

fn measure_line(window: &Window, t: &RichText, line: std::ops::Range<usize>, family: &'static str, fs: f32, bold_all: bool) -> f32 {
    if line.is_empty() {
        return 0.0;
    }
    let mut runs: Vec<TextRun> = Vec::new();
    let mut last_bold = None;
    for i in line.clone() {
        let bold = bold_all || t.marks[i].bold;
        let len = t.chars[i].len_utf8();
        match runs.last_mut() {
            Some(run) if last_bold == Some(bold) => run.len += len,
            _ => {
                let mut f = font(family);
                if bold {
                    f.weight = FontWeight::BOLD;
                }
                runs.push(text_run(len, f, gpui::black()));
                last_bold = Some(bold);
            }
        }
    }
    let s = t.slice(line);
    f32::from(window.text_system().shape_line(SharedString::from(s), gpui::px(fs), &runs, None).width())
}

fn measure_text(window: &Window, t: &RichText, family: &'static str, fs: f32, bold_all: bool) -> V2 {
    let lines = t.lines();
    let w = lines
        .iter()
        .map(|l| measure_line(window, t, l.clone(), family, fs, bold_all) * 1.04)
        .fold(0.0, f32::max);
    v2(w.max(fs * 0.3), lines.len() as f32 * fs * TEXT_LINE_HEIGHT)
}

pub struct WindowMeasure<'a>(pub &'a Window);

impl crate::render::svg::TextMetrics for WindowMeasure<'_> {
    fn width(&mut self, text: &str, f: &gpui::Font, size: f32) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let run = text_run(text.len(), f.clone(), gpui::black());
        f32::from(self.0.text_system().shape_line(SharedString::from(text.to_string()), gpui::px(size), &[run], None).width())
    }
    fn ascent_descent(&mut self, f: &gpui::Font, size: f32) -> (f32, f32) {
        let ts = self.0.text_system();
        let id = ts.resolve_font(f);
        (f32::from(ts.ascent(id, gpui::px(size))), f32::from(ts.descent(id, gpui::px(size))).abs())
    }
}

impl Measure for WindowMeasure<'_> {
    fn width(&mut self, text: &str, f: MFont, size: f32) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let run = text_run(text.len(), math_font(f), gpui::black());
        let line = self.0.text_system().shape_line(SharedString::from(text.to_string()), gpui::px(size), &[run], None);
        f32::from(line.width())
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
struct CStyle {
    color: Option<u32>,
    bg: Option<u32>,
    bold: bool,
    selected: bool,
}

fn styled(chars: &[char], styles: &[CStyle], alpha: f32, code: bool) -> StyledText {
    let s: String = chars.iter().collect();
    let mut highlights = Vec::new();
    let mut byte = 0;
    let mut i = 0;
    while i < chars.len() {
        let st = styles[i];
        let start = byte;
        while i < chars.len() && styles[i] == st {
            byte += chars[i].len_utf8();
            i += 1;
        }
        if st != CStyle::default() {
            highlights.push((
                start..byte,
                HighlightStyle {
                    color: st.color.map(|c| paint::color_a(c, alpha)),
                    background_color: match (st.selected, code) {
                        (true, true) => Some(paint::color(CODE_SELECTION_BG)),
                        (true, false) => Some(color(SELECTION_BG)),
                        _ => st.bg.map(|c| paint::color_a(c, alpha)),
                    },
                    font_weight: st.bold.then_some(FontWeight::BOLD),
                    ..Default::default()
                },
            ));
        }
    }
    StyledText::new(s).with_highlights(highlights)
}

struct LinesSpec<'a> {
    text: &'a RichText,
    code: bool,
    fs: f32,
    caret: Option<usize>,
    sel: std::ops::Range<usize>,
    alpha: f32,
}

fn render_lines(spec: LinesSpec) -> gpui::Div {
    let t = spec.text;
    let lh = spec.fs * TEXT_LINE_HEIGHT;
    let mut col = div().flex().flex_col();
    for line in t.lines() {
        let chars = &t.chars[line.clone()];
        let code_colors: Vec<Option<u32>> = if spec.code {
            let s: String = chars.iter().collect();
            let mut per_byte = vec![None; s.len()];
            for (r, c) in highlight_code_line(&s) {
                for b in &mut per_byte[r] {
                    *b = Some(c);
                }
            }
            s.char_indices().map(|(b, _)| per_byte[b]).collect()
        } else {
            Vec::new()
        };
        let styles: Vec<CStyle> = (0..chars.len())
            .map(|i| {
                let gi = line.start + i;
                let m: Mark = t.marks[gi];
                CStyle {
                    color: if spec.code { code_colors[i] } else { m.color.map(theme::canvas) },
                    bg: if spec.code { None } else { m.highlight.map(theme::canvas) },
                    bold: m.bold,
                    selected: spec.sel.contains(&gi),
                }
            })
            .collect();
        let mut row = div().flex().items_center().h(px(lh)).whitespace_nowrap();
        let caret_col = spec.caret.filter(|c| *c >= line.start && *c <= line.end).map(|c| c - line.start);
        match caret_col {
            Some(k) => {
                if k > 0 {
                    row = row.child(styled(&chars[..k], &styles[..k], spec.alpha, spec.code));
                }
                row = row.child(div().w(px(2.)).h(px(spec.fs * 1.05)).bg(color(ACCENT)).flex_none());
                if k < chars.len() {
                    row = row.child(styled(&chars[k..], &styles[k..], spec.alpha, spec.code));
                }
            }
            None if !chars.is_empty() => row = row.child(styled(chars, &styles, spec.alpha, spec.code)),
            None => {}
        }
        col = col.child(row);
    }
    col
}

fn ui_font_with_symbol_fallback() -> gpui::Font {
    let mut f = font(UI_FONT);
    f.fallbacks = Some(gpui::FontFallbacks::from_fonts(vec![MONO_FONT.to_string()]));
    f
}

fn element_count(n: usize) -> String {
    if n == 1 { "1 element".to_string() } else { format!("{n} elements") }
}

fn island() -> gpui::Div {
    div()
        .bg(color(0xffffff))
        .rounded(px(10.))
        .border_1()
        .border_color(color(ISLAND_BORDER))
        .shadow_md()
        .p(px(4.))
        .occlude()
}

struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .mt(px(14.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(6.))
            .bg(color(TEXT))
            .text_color(color(0xffffff))
            .text_size(px(12.))
            .font(font(UI_FONT))
            .child(self.0.clone())
    }
}

fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView + 'static {
    let text = text.into();
    move |_, cx| cx.new(|_| Tip(text.clone())).into()
}

fn section(label: &'static str) -> gpui::Div {
    div().flex().flex_col().gap(px(6.)).child(div().text_size(px(11.)).text_color(color(MUTED)).child(label))
}

fn option_button(id: impl Into<SharedString>, active: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.into())
        .h(px(28.))
        .min_w(px(28.))
        .px(px(4.))
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_size(px(12.))
        .text_color(color(TEXT))
        .bg(color(if active { ACCENT_LIGHT } else { 0xf6f6f9 }))
        .when(active, |d| d.border_1().border_color(color(ACCENT)))
        .hover(|d| d.bg(color(ACCENT_LIGHT)))
}

fn swatch(id: String, c: Option<u32>, active: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(SharedString::from(id))
        .size(px(28.))
        .p(px(2.))
        .rounded(px(8.))
        .border_2()
        .border_color(if active { color(ACCENT) } else { gpui::transparent_black() })
        .cursor_pointer()
        .hover(|d| d.bg(color(ACCENT_LIGHT)))
        .child(
            div()
                .size_full()
                .rounded(px(5.))
                .flex()
                .items_center()
                .justify_center()
                .bg(c.map(|c| ink_a(c, 1.0)).unwrap_or(color(0xffffff)))
                .border_1()
                .border_color(color(0xdedee6))
                .when(c.is_none(), |d| d.child(icon(Icon::Transparent, 0, 14.))),
        )
}

impl Whiteboard {
    pub(crate) fn measure(&mut self, window: &Window) {
        let mut changed = false;
        for el in &mut self.boards[self.active].elements {
            if !matches!(el.shape, Shape::Text | Shape::Code | Shape::Math | Shape::Table) {
                continue;
            }
            let mut h = DefaultHasher::default();
            el.shape.hash(&mut h);
            el.style.font_size.to_bits().hash(&mut h);
            text_key(&mut h, &el.text);
            if let Some(t) = &el.table {
                for c in t.cells.iter().flatten() {
                    text_key(&mut h, c);
                }
                (t.rows.len(), t.cols.len(), t.header).hash(&mut h);
            }
            let key = h.finish();
            if el.measured_key == key {
                continue;
            }
            el.measured_key = key;
            changed = true;
            let fs = el.style.font_size;
            match el.shape {
                Shape::Text => el.measured = measure_text(window, &el.text, HAND_FONT, fs, false),
                Shape::Code => el.measured = measure_text(window, &el.text, MONO_FONT, fs, false),
                Shape::Math => {
                    let layout = crate::math::typeset(&el.text.to_string(), fs, &mut WindowMeasure(window));
                    el.measured = v2(layout.width, layout.ascent + layout.descent);
                    self.math.insert(el.id, (key, Rc::new(layout)));
                }
                _ => {
                    let Some(t) = el.table.as_mut() else { continue };
                    for r in 0..t.rows.len() {
                        for c in 0..t.cols.len() {
                            let m = measure_text(window, &t.cells[r][c], HAND_FONT, fs, t.header && r == 0);
                            t.cols[c] = t.cols[c].max(m.x + CELL_PAD_X * 2.0);
                            t.rows[r] = t.rows[r].max(m.y + CELL_PAD_Y * 2.0);
                        }
                    }
                }
            }
        }
        if changed {
            self.update_bindings();
        }
    }

    pub(crate) fn world_viewport(&self) -> Rect {
        let v = self.view();
        Rect { min: v.to_world(v2(0., 0.)), max: v.to_world(self.viewport) }.inflate(40.0 / v.zoom)
    }

    pub(crate) fn build_frame(&mut self) -> Frame {
        let view = self.view();
        let vp = self.world_viewport();
        let editing_id = match self.editing.as_ref().map(|e| e.target) {
            Some(Target::Text(id) | Target::Cell(id, ..)) => Some(id),
            _ => None,
        };
        let mut items = Vec::new();
        let mut want = Vec::new();
        let presenting = self.present.is_some();
        let order = self.doc().paint_order();
        for i in order {
            let el = &self.boards[self.active].elements[i];
            let b = el.bounds();
            let ink = rough::ink_bounds(el);
            if !vp.intersects(&ink.inflate(el.style.width)) {
                continue;
            }
            let key = drawable_key(el);
            let drawable = match self.cache.get(&el.id) {
                Some((k, d)) if *k == key => d.clone(),
                _ => {
                    let d = Rc::new(rough::generate(el));
                    self.cache.insert(el.id, (key, d.clone()));
                    d
                }
            };
            let alpha = if self.erasing.contains(&el.id) { 0.2 } else { el.style.opacity };
            let math = (el.shape == Shape::Math).then(|| self.math.get(&el.id)).flatten().map(|(_, l)| MathPaint {
                layout: l.clone(),
                origin: el.points[0] + v2(MATH_PAD, MATH_PAD + l.ascent),
                color: el.style.stroke,
            });
            let image = (el.shape == Shape::Image).then(|| {
                let file = el.file.clone().unwrap_or_default();
                let data = match self.images.get(&file) {
                    Some(ImgState::Ready(img)) => Some(img.clone()),
                    Some(_) => None,
                    None => {
                        want.push(file);
                        None
                    }
                };
                ImagePaint { rect: b, data }
            });
            let no_stroke = presenting && el.shape == Shape::Frame;
            let texts = if editing_id == Some(el.id) { Vec::new() } else { paint::element_texts(el) };
            let code_box = (el.shape == Shape::Code).then_some(b);
            let bitmap = el.shape != Shape::Frame;
            items.push(PaintItem { id: el.id, ink, bitmap, drawable, alpha, code_box, math, image, texts, no_stroke });
        }
        self.want_images = want;
        if self.cache.len() > self.doc().elements.len() * 2 + 64 {
            let ids: std::collections::HashSet<u64, std::hash::BuildHasherDefault<DefaultHasher>> = self.doc().elements.iter().map(|e| e.id).collect();
            self.cache.retain(|id, _| ids.contains(id));
        }

        let pad = self.selection_pad();
        let sel: Vec<Rect> = self
            .doc()
            .elements
            .iter()
            .filter(|e| self.selected.contains(&e.id) && Some(e.id) != editing_id)
            .map(|e| e.bounds().inflate(pad))
            .collect();
        let union = sel.iter().copied().reduce(|a, b| a.union(&b));
        let show_handles = self.selected.len() == 1
            && editing_id.is_none()
            && !matches!(self.drag, Drag::Moving { .. } | Drag::Creating { .. });
        let edit_cell = match self.editing.as_ref().map(|e| e.target) {
            Some(Target::Cell(id, r, c)) => self.get(id).and_then(|e| {
                let t = e.table.as_ref().filter(|t| r < t.rows.len() && c < t.cols.len())?;
                let o = e.points[0] + t.cell_origin(r, c);
                Some(Rect { min: o, max: o + v2(t.cols[c], t.rows[r]) })
            }),
            Some(Target::Text(id)) => self.get(id).map(|e| {
                if e.shape == Shape::Frame { e.frame_label_rect() } else { e.bounds().inflate(pad) }
            }),
            _ => None,
        };
        Frame {
            items,
            view,
            paper: self.doc().paper,
            selection: sel,
            handles: if show_handles { union } else { None },
            group: if self.selected.len() > 1 { union.map(|u| u.inflate(pad)) } else { None },
            marquee: match self.drag {
                Drag::Marquee { start, current } => Some(Rect::from_points(start, current)),
                _ => None,
            },
            bind_hover: self.bind_hover.and_then(|id| self.get(id)).map(|e| e.bounds().inflate(pad)),
            edit_cell,
            guides: self.guides.clone(),
            mask: self.present_rect(),
            bitmaps: Some(self.bitmaps.clone()),
        }
    }

    pub(crate) fn present_rect(&self) -> Option<Rect> {
        let p = self.present.as_ref()?;
        self.get(*p.frames.get(p.index)?).map(|e| e.bounds())
    }

    pub(crate) fn text_layer(&self) -> gpui::Div {
        let mut view = self.view();
        let mut vp = self.world_viewport();
        let doc = self.doc();
        let clip = self.present_rect();
        let mut layer = div().absolute().top_0().left_0().size_full();
        if let Some(r) = clip {
            let (a, b) = (view.to_screen(r.min), view.to_screen(r.max));
            layer = div().absolute().left(px(a.x)).top(px(a.y)).w(px(b.x - a.x)).h(px(b.y - a.y)).overflow_hidden();
            view.pan = view.pan - a * (1.0 / view.zoom);
            vp = r;
        }
        let edit = self.editing.as_ref();
        let editing_id = match edit.map(|e| e.target) {
            Some(Target::Text(id) | Target::Cell(id, ..)) => Some(id),
            _ => None,
        };
        let numbers = doc.frames();
        for i in doc.paint_order() {
            let el = &doc.elements[i];
            if el.shape == Shape::Frame && clip.is_none() {
                let r = el.frame_label_rect();
                let label_w = el.bounds().size().x.max(60.0);
                let editing = edit.filter(|e| e.target == Target::Text(el.id));
                let reach = Rect { min: r.min, max: v2(r.min.x + label_w, r.max.y) };
                if editing.is_none() && !vp.intersects(&reach) {
                    continue;
                }
                let fs = FRAME_LABEL_FS * view.zoom;
                if fs < 4.0 && editing.is_none() {
                    continue;
                }
                let alpha = if self.erasing.contains(&el.id) { 0.2 } else { el.style.opacity };
                let o = view.to_screen(r.min + v2(2., 0.));
                let n = numbers.iter().position(|f| *f == el.id).map(|n| n + 1);
                let badge_room = if n.is_some() { fs * 2.4 } else { 0. };
                let label_room = ((label_w - 2.) * view.zoom - badge_room).max(fs);
                let mut row = div()
                    .absolute()
                    .left(px(o.x))
                    .top(px(o.y))
                    .flex()
                    .items_center()
                    .gap(px(fs * 0.4))
                    .font_family(UI_FONT)
                    .text_size(px(fs))
                    .line_height(px(fs * TEXT_LINE_HEIGHT))
                    .text_color(ink_a(0x6c6c80, alpha))
                    .whitespace_nowrap();
                row = match editing {
                    Some(e) => row.child(render_lines(LinesSpec { text: &el.text, code: false, fs, caret: Some(e.caret), sel: e.sel(), alpha: 1.0 })),
                    None => row.child(
                        div()
                            .max_w(px(label_room))
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(el.text.to_string()),
                    ),
                };
                if let Some(n) = n {
                    row = row.child(
                        div()
                            .flex_none()
                            .px(px(fs * 0.35))
                            .rounded(px(fs * 0.3))
                            .bg(ink_a(0xe9ecef, alpha))
                            .text_size(px(fs * 0.75))
                            .child(n.to_string()),
                    );
                }
                layer = layer.child(row);
                continue;
            }
            if editing_id != Some(el.id) || !matches!(el.shape, Shape::Text | Shape::Code | Shape::Math | Shape::Table) {
                continue;
            }
            let reach = if el.shape == Shape::Math { el.bounds().union(&el.math_editor_rect()) } else { el.bounds() };
            if !vp.intersects(&reach) {
                continue;
            }
            let alpha = if self.erasing.contains(&el.id) { 0.2 } else { el.style.opacity };
            let fs = el.style.font_size * view.zoom;
            if fs < 2.0 {
                continue;
            }
            let caret_for = |target: Target| {
                edit.filter(|e| e.target == target).map(|e| (Some(e.caret), e.sel())).unwrap_or((None, 0..0))
            };
            match el.shape {
                Shape::Math => {
                    let (caret, sel) = caret_for(Target::Text(el.id));
                    if caret.is_none() {
                        continue;
                    }
                    let r = el.math_editor_rect();
                    let (a, b) = (view.to_screen(r.min), view.to_screen(r.max));
                    let z = view.zoom;
                    let sfs = MATH_SRC_FS * z;
                    let mut ed = div()
                        .absolute()
                        .left(px(a.x))
                        .top(px(a.y))
                        .w(px(b.x - a.x))
                        .h(px(b.y - a.y))
                        .bg(color(0xffffff))
                        .border_1()
                        .border_color(color(ACCENT))
                        .rounded(px(6. * z))
                        .shadow_md()
                        .child(
                            div()
                                .absolute()
                                .left(px(12. * z))
                                .top(px(8. * z))
                                .font_family(MONO_FONT)
                                .text_size(px(sfs))
                                .line_height(px(sfs * TEXT_LINE_HEIGHT))
                                .text_color(color(0x343a40))
                                .child(render_lines(LinesSpec { text: &el.text, code: false, fs: sfs, caret, sel, alpha: 1.0 })),
                        )
                        .child(
                            div()
                                .absolute()
                                .right(px(8. * z))
                                .top(px(-18. * z))
                                .text_size(px(11. * z))
                                .text_color(color(ACCENT))
                                .child("LaTeX"),
                        );
                    if el.text.len() == 0 {
                        ed = ed.child(
                            div()
                                .absolute()
                                .left(px(16. * z))
                                .top(px(8. * z))
                                .font_family(MONO_FONT)
                                .text_size(px(sfs))
                                .line_height(px(sfs * TEXT_LINE_HEIGHT))
                                .text_color(color(0xadb5bd))
                                .child("e.g. \\frac{a}{b}, x^2, \\sqrt{x}, \\sum_{i=1}^n"),
                        );
                    }
                    layer = layer.child(ed);
                }
                Shape::Text | Shape::Code => {
                    let code = el.shape == Shape::Code;
                    let origin = if code { el.points[0] + v2(CODE_PAD, CODE_PAD) } else { el.points[0] };
                    let o = view.to_screen(origin);
                    let (caret, sel) = caret_for(Target::Text(el.id));
                    let base = if code { CODE_FG } else { el.style.stroke };
                    layer = layer.child(
                        div()
                            .absolute()
                            .left(px(o.x))
                            .top(px(o.y))
                            .font_family(if code { MONO_FONT } else { HAND_FONT })
                            .text_size(px(fs))
                            .line_height(px(fs * TEXT_LINE_HEIGHT))
                            .text_color(if code { paint::color_a(base, alpha) } else { ink_a(base, alpha) })
                            .child(render_lines(LinesSpec { text: &el.text, code, fs, caret, sel, alpha })),
                    );
                }
                _ => {
                    let Some(t) = el.table.as_ref() else { continue };
                    for r in 0..t.rows.len() {
                        for c in 0..t.cols.len() {
                            let cell = &t.cells[r][c];
                            let (caret, sel) = caret_for(Target::Cell(el.id, r, c));
                            if cell.len() == 0 && caret.is_none() {
                                continue;
                            }
                            let o = view.to_screen(el.points[0] + t.cell_origin(r, c) + v2(CELL_PAD_X, CELL_PAD_Y));
                            let w = (t.cols[c] - CELL_PAD_X * 2.0 + 4.0) * view.zoom;
                            layer = layer.child(
                                div()
                                    .absolute()
                                    .left(px(o.x))
                                    .top(px(o.y))
                                    .w(px(w.max(4.0)))
                                    .overflow_hidden()
                                    .font_family(HAND_FONT)
                                    .text_size(px(fs))
                                    .line_height(px(fs * TEXT_LINE_HEIGHT))
                                    .text_color(ink_a(el.style.stroke, alpha))
                                    .when(t.header && r == 0, |d| d.font_weight(FontWeight::BOLD))
                                    .child(render_lines(LinesSpec { text: cell, code: false, fs, caret, sel, alpha })),
                            );
                        }
                    }
                }
            }
        }
        layer
    }

    pub(crate) fn name_label(&self, target: Target, name: &str) -> gpui::AnyElement {
        match self.editing.as_ref().filter(|e| e.target == target) {
            Some(ed) => div()
                .text_size(px(13.))
                .child(render_lines(LinesSpec {
                    text: &ed.buffer,
                    code: false,
                    fs: 13.0,
                    caret: Some(ed.caret),
                    sel: ed.sel(),
                    alpha: 1.0,
                }))
                .into_any_element(),
            None => div()
                .text_size(px(13.))
                .whitespace_nowrap()
                .max_w(px(200.))
                .overflow_hidden()
                .text_ellipsis()
                .child(name.to_string())
                .into_any_element(),
        }
    }
}

impl Render for Whiteboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vs = window.viewport_size();
        self.viewport = v2(f32::from(vs.width), f32::from(vs.height));
        self.refit_slide(cx);
        self.measure(window);
        self.sync_panel_open();
        let frame = self.build_frame();
        if !self.want_images.is_empty() {
            let ids = std::mem::take(&mut self.want_images);
            self.load_images(ids, cx);
        }
        let entity: Entity<Self> = cx.entity();
        let focus = self.focus.clone();

        let panning = matches!(self.drag, Drag::Panning { .. });
        let presenting = self.present.is_some();
        let surface = div()
            .id("surface")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .map(|d| {
                if panning {
                    d.cursor_grabbing()
                } else if presenting {
                    d.cursor_pointer()
                } else if self.space_down || self.tool == Tool::Hand || self.preview.is_some() {
                    d.cursor_grab()
                } else {
                    match self.tool {
                        Tool::Select => d.cursor_default(),
                        Tool::Text | Tool::Code => d.cursor_text(),
                        _ => d.cursor_crosshair(),
                    }
                }
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_mouse_down))
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| {
                if this.present.is_none() {
                    this.on_scroll(ev, cx)
                }
            }))
            .on_pinch(cx.listener(|this, ev: &PinchEvent, _, cx| {
                if this.present.is_none() {
                    this.zoom_at(pv(ev.position), 1.0 + ev.delta);
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                    move |bounds, hitbox, window, cx: &mut App| {
                        window.handle_input(&focus, ElementInputHandler::new(bounds, entity.clone()), cx);
                        let e = entity.clone();
                        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                            if phase == DispatchPhase::Bubble {
                                e.update(cx, |this, cx| this.on_mouse_move(ev, window, cx));
                            }
                        });
                        let e = entity.clone();
                        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Bubble {
                                e.update(cx, |this, cx| this.on_mouse_up(cx));
                            }
                        });
                        let e = entity.clone();
                        window.on_mouse_event(move |ev: &TouchDragEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble {
                                return;
                            }
                            if ev.phase == gpui::TouchPhase::Started {
                                if !hitbox.is_hovered(window) {
                                    return;
                                }
                                window.prevent_default();
                            }
                            e.update(cx, |this, cx| this.on_touch_drag(ev, window, cx));
                        });
                        paint_scene(&frame, bounds, window, cx);
                    },
                )
                .size_full(),
            );

        let root = div()
            .size_full()
            .relative()
            .bg(paint::color(theme::bg()))
            .font_family(UI_FONT)
            .text_color(color(TEXT))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_key_up(cx.listener(|this, ev: &KeyUpEvent, _, cx| this.on_key_up(ev, cx)))
            .child(surface)
            .child(self.text_layer());
        #[cfg(not(target_family = "wasm"))]
        let root = self
            .menu_actions(root, cx)
            .on_drop(cx.listener(|_, dropped: &gpui::ExternalPaths, _, _| web::open_paths(dropped.paths().to_vec())));
        let chrome = div().absolute().top_0().left_0().size_full().font(ui_font_with_symbol_fallback());
        if presenting {
            return root.child(chrome.children(self.present_overlay(cx)).children(self.toast_view()));
        }
        let previewing = self.preview.is_some();
        let chrome = chrome
            .child(self.toolbar(cx))
            .when(!previewing, |d| d.children(self.properties(cx)))
            .children(self.panel_trigger(cx))
            .children(self.side_panel(cx))
            .child(self.top_right(cx))
            .child(self.bottom_left(cx))
            .child(self.board_tabs(cx))
            .child(self.file_menu(cx))
            .children(self.preview_banner(cx))
            .children(self.incoming_dialog(cx))
            .children(self.toast_view())
            .when(!self.loaded, |d| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(paint::color(theme::bg()))
                        .occlude()
                        .text_color(color(MUTED))
                        .child("Loading your boards…"),
                )
            });
        root.child(chrome)
    }
}
