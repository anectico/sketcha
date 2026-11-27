//! Rendering: measurement, the canvas frame, text overlays and the floating UI.

use crate::app::*;
use crate::math::{MFont, Measure};
use crate::paint::{Frame, Icon, MathPaint, PaintItem, color, color_a, icon, math_font, paint_scene, text_run};
use crate::rough;
use crate::scene::*;
use crate::scene::Element;
use crate::text::{CODE_FG, Mark, RichText, highlight_code_line};
use gpui::{
    App, Context, DispatchPhase, ElementInputHandler, Entity, FontWeight, HighlightStyle,
    KeyUpEvent, MouseButton, MouseMoveEvent, MouseUpEvent, PinchEvent, Render, ScrollEvent,
    SharedString, StyledText, TextRun, Window, canvas, div, font, prelude::*, px,
};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

const ACCENT_LIGHT: u32 = 0xe0dfff;
const ISLAND_BORDER: u32 = 0xececf4;
const MUTED: u32 = 0x8b8b9a;
const TEXT: u32 = 0x1b1b1f;
const SELECTION_BG: u32 = 0xb4d5fe;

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
    let mut h = DefaultHasher::new();
    el.shape.hash(&mut h);
    el.seed.hash(&mut h);
    for p in &el.points {
        hash_f32s(&mut h, &[p.x, p.y]);
    }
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

fn measure_line(window: &Window, s: String, family: &'static str, fs: f32) -> f32 {
    if s.is_empty() {
        return 0.0;
    }
    let run = TextRun {
        len: s.len(),
        font: font(family),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(window.text_system().shape_line(SharedString::from(s), gpui::px(fs), &[run], None).width())
}

fn measure_text(window: &Window, t: &RichText, family: &'static str, fs: f32) -> V2 {
    let lines = t.lines();
    let w = lines
        .iter()
        .map(|l| measure_line(window, t.slice(l.clone()), family, fs) * 1.04)
        .fold(0.0, f32::max);
    v2(w.max(fs * 0.3), lines.len() as f32 * fs * TEXT_LINE_HEIGHT)
}

pub struct WindowMeasure<'a>(pub &'a Window);

impl crate::svg::TextMetrics for WindowMeasure<'_> {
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

/// Per-character presentation for styled lines.
#[derive(Clone, Copy, PartialEq, Default)]
struct CStyle {
    color: Option<u32>,
    bg: Option<u32>,
    bold: bool,
    selected: bool,
}

fn styled(chars: &[char], styles: &[CStyle]) -> StyledText {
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
                    color: st.color.map(color),
                    background_color: if st.selected { Some(color(SELECTION_BG)) } else { st.bg.map(color) },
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
                    color: if spec.code { code_colors[i] } else { m.color },
                    bg: if spec.code { None } else { m.highlight },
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
                    row = row.child(styled(&chars[..k], &styles[..k]));
                }
                row = row.child(div().w(px(2.)).h(px(spec.fs * 1.05)).bg(color(ACCENT)).flex_none());
                if k < chars.len() {
                    row = row.child(styled(&chars[k..], &styles[k..]));
                }
            }
            None if !chars.is_empty() => row = row.child(styled(chars, &styles)),
            None => {}
        }
        col = col.child(row);
    }
    col
}

fn island() -> gpui::Div {
    div()
        .bg(gpui::white())
        .rounded(px(10.))
        .border_1()
        .border_color(color(ISLAND_BORDER))
        .shadow_md()
        .p(px(4.))
        .occlude()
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
        .size(px(22.))
        .rounded(px(5.))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .bg(c.map(color).unwrap_or(gpui::white()))
        .border_color(color(if active { ACCENT } else { 0xdedee6 }))
        .when(active, |d| d.border_2())
        .when(!active, |d| d.border_1())
        .when(c.is_none(), |d| d.child(icon(Icon::Transparent, 0, 14.)))
}

impl Whiteboard {
    /// Measures text blocks and grows table cells to fit their content.
    fn measure(&mut self, window: &Window) {
        let mut changed = false;
        for el in &mut self.boards[self.active].elements {
            if !matches!(el.shape, Shape::Text | Shape::Code | Shape::Math | Shape::Table) {
                continue;
            }
            let mut h = DefaultHasher::new();
            el.shape.hash(&mut h);
            el.style.font_size.to_bits().hash(&mut h);
            text_key(&mut h, &el.text);
            if let Some(t) = &el.table {
                for c in t.cells.iter().flatten() {
                    text_key(&mut h, c);
                }
                (t.rows.len(), t.cols.len()).hash(&mut h);
            }
            let key = h.finish();
            if el.measured_key == key {
                continue;
            }
            el.measured_key = key;
            changed = true;
            let fs = el.style.font_size;
            match el.shape {
                Shape::Text => el.measured = measure_text(window, &el.text, HAND_FONT, fs),
                Shape::Code => el.measured = measure_text(window, &el.text, MONO_FONT, fs),
                Shape::Math => {
                    let layout = crate::math::typeset(&el.text.to_string(), fs, &mut WindowMeasure(window));
                    el.measured = v2(layout.width, layout.ascent + layout.descent);
                    self.math.insert(el.id, (key, Rc::new(layout)));
                }
                _ => {
                    let t = el.table.as_mut().unwrap();
                    for r in 0..t.rows.len() {
                        for c in 0..t.cols.len() {
                            let m = measure_text(window, &t.cells[r][c], HAND_FONT, fs);
                            let m = if t.header && r == 0 { v2(m.x * 1.08, m.y) } else { m };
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

    fn world_viewport(&self) -> Rect {
        let v = self.view();
        Rect { min: v.to_world(v2(0., 0.)), max: v.to_world(self.viewport) }.inflate(40.0 / v.zoom)
    }

    fn build_frame(&mut self) -> Frame {
        let view = self.view();
        let vp = self.world_viewport();
        let editing_id = match self.editing.as_ref().map(|e| e.target) {
            Some(Target::Text(id) | Target::Cell(id, ..)) => Some(id),
            _ => None,
        };
        let mut items = Vec::new();
        let order = self.doc().paint_order();
        for i in order {
            let el = &self.boards[self.active].elements[i];
            let b = el.bounds();
            if !vp.intersects(&b.inflate(el.style.width * 2.0)) {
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
            items.push(PaintItem { drawable, alpha, code_box: (el.shape == Shape::Code).then_some(b), math });
        }
        if self.cache.len() > self.doc().elements.len() * 2 + 64 {
            let ids: std::collections::HashSet<u64> = self.doc().elements.iter().map(|e| e.id).collect();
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
            Some(Target::Cell(id, r, c)) => self.get(id).map(|e| {
                let t = e.table.as_ref().unwrap();
                let o = e.points[0] + t.cell_origin(r, c);
                Rect { min: o, max: o + v2(t.cols[c], t.rows[r]) }
            }),
            Some(Target::Text(id)) => self.get(id).map(|e| e.bounds().inflate(pad)),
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
        }
    }

    fn text_layer(&self) -> gpui::Div {
        let view = self.view();
        let vp = self.world_viewport();
        let doc = self.doc();
        let mut layer = div().absolute().top_0().left_0().size_full();
        let edit = self.editing.as_ref();
        for i in doc.paint_order() {
            let el = &doc.elements[i];
            if !matches!(el.shape, Shape::Text | Shape::Code | Shape::Math | Shape::Table) || !vp.intersects(&el.bounds()) {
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
                        .bg(gpui::white())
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
                                .child(render_lines(LinesSpec { text: &el.text, code: false, fs: sfs, caret, sel })),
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
                            .text_color(color_a(base, alpha))
                            .child(render_lines(LinesSpec { text: &el.text, code, fs, caret, sel })),
                    );
                }
                _ => {
                    let t = el.table.as_ref().unwrap();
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
                                    .text_color(color_a(el.style.stroke, alpha))
                                    .when(t.header && r == 0, |d| d.font_weight(FontWeight::BOLD))
                                    .child(render_lines(LinesSpec { text: cell, code: false, fs, caret, sel })),
                            );
                        }
                    }
                }
            }
        }
        layer
    }

    /// A name label that turns into an inline editor when `target` is being edited.
    fn name_label(&self, target: Target, name: &str) -> gpui::AnyElement {
        match self.editing.as_ref().filter(|e| e.target == target) {
            Some(ed) => div()
                .text_size(px(13.))
                .child(render_lines(LinesSpec {
                    text: &ed.buffer,
                    code: false,
                    fs: 13.0,
                    caret: Some(ed.caret),
                    sel: ed.sel(),
                }))
                .into_any_element(),
            None => div().text_size(px(13.)).whitespace_nowrap().child(name.to_string()).into_any_element(),
        }
    }

    // ---- islands ---------------------------------------------------------------------

    fn tool_button(&self, tool: Tool, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.tool == tool;
        div()
            .id(SharedString::from(format!("tool-{tool:?}")))
            .size(px(36.))
            .rounded(px(8.))
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(active, |d| d.bg(color(ACCENT_LIGHT)))
            .when(!active, |d| d.hover(|d| d.bg(color(0xf1f0ff))))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    this.set_tool(tool);
                    window.focus(&this.focus, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(icon(Icon::Tool(tool), if active { 0x4a47b1 } else { TEXT }, 18.))
            .child(
                div()
                    .absolute()
                    .bottom(px(1.))
                    .right(px(3.))
                    .text_size(px(9.))
                    .text_color(color(MUTED))
                    .child(tool.shortcut()),
            )
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = island().flex().items_center().gap(px(1.));
        for (i, tool) in Tool::ALL.into_iter().enumerate() {
            if matches!(i, 2 | 9 | 13) {
                row = row.child(div().w(px(1.)).h(px(24.)).mx(px(3.)).bg(color(ISLAND_BORDER)));
            }
            row = row.child(self.tool_button(tool, cx));
        }
        div()
            .absolute()
            .top(px(16.))
            .left_0()
            .right_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .child(row)
            .child(div().text_size(px(12.)).text_color(color(MUTED)).child(self.hint()))
    }

    fn hint(&self) -> &'static str {
        match self.editing.as_ref().map(|e| e.target) {
            Some(Target::Cell(..)) => {
                return "Tab / Shift+Tab: next / previous cell · Enter: cell below · Shift+Enter: new line · Esc: done";
            }
            Some(Target::Text(id)) if self.get(id).is_some_and(|e| e.shape == Shape::Math) => {
                return "Type LaTeX: \\frac{a}{b} · x^2 · x_i · \\sqrt{x} · \\sum_{i=1}^{n} · \\alpha · \\begin{pmatrix}…\\end{pmatrix} · Esc to finish";
            }
            Some(Target::Text(_)) => {
                return "Select text, then pick a color, highlight or ⌘B · ⌘⇧H highlight · Esc or click outside to finish";
            }
            Some(_) => return "Enter to save the name · Esc to finish",
            None => {}
        }
        match self.tool {
            Tool::Hand => "Drag to move the canvas · Scroll to pan · Ctrl/⌘ + scroll to zoom",
            Tool::Select => {
                "Double-click: edit text or add text · Paste a Markdown/TSV table to make a table · Space+drag to pan"
            }
            Tool::Pencil => "Click and drag to draw freehand",
            Tool::Highlighter => "Drag to highlight — strokes are translucent",
            Tool::Text => "Click to add text · type a Markdown table (| a | b |) and it becomes a real table",
            Tool::Code => "Click to add a code block · syntax is highlighted as you type",
            Tool::Math => "Click to add a formula · type LaTeX and see it typeset live · paste $$…$$ to create one",
            Tool::Table => "Click to place a table · type in cells, Tab to move",
            Tool::Eraser => {
                if self.eraser_partial {
                    "Partial eraser: rubs out just the part of a freehand stroke you touch"
                } else {
                    "Whole eraser: removes any element you touch"
                }
            }
            Tool::Line | Tool::Arrow => "Drag from one shape to another to connect them · Shift snaps the angle",
            _ => "Click and drag · hold Shift for a perfect square/circle",
        }
    }

    fn properties(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let editing_text = matches!(self.editing.as_ref().map(|e| e.target), Some(Target::Text(_) | Target::Cell(..)));
        let shapes: Vec<Shape> = if !self.selected.is_empty() {
            self.selected.iter().filter_map(|id| self.get(*id)).map(|e| e.shape).collect()
        } else {
            self.tool.shape().into_iter().collect()
        };
        if shapes.is_empty() && !editing_text && self.tool != Tool::Eraser {
            return None;
        }
        let has = |f: &dyn Fn(Shape) -> bool| shapes.iter().any(|s| f(*s));
        let editing_math = matches!(self.editing.as_ref().map(|e| e.target), Some(Target::Text(id)) if self.get(id).is_some_and(|e| e.shape == Shape::Math));
        let text_ctx = (editing_text && !editing_math) || has(&|s| matches!(s, Shape::Text | Shape::Code | Shape::Table));
        let math_ctx = editing_math || has(&|s| s == Shape::Math);
        let only_text = editing_text || (!shapes.is_empty() && shapes.iter().all(|s| matches!(s, Shape::Text | Shape::Code | Shape::Math | Shape::Table)));
        let st = self.displayed_style();
        let mark = self.current_mark();

        let mut panel = island()
            .id("props")
            .absolute()
            .top(px(108.))
            .left(px(16.))
            .w(px(212.))
            .max_h(px((self.viewport.y - 200.0).max(200.0)))
            .overflow_y_scroll()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(12.));

        if self.tool == Tool::Eraser {
            let mut row = div().flex().gap(px(4.));
            for (label, partial) in [("Partial", true), ("Whole", false)] {
                row = row.child(
                    option_button(format!("er-{label}"), self.eraser_partial == partial)
                        .px(px(10.))
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.eraser_partial = partial;
                            cx.notify();
                        })),
                );
            }
            return Some(panel.child(section("Eraser").child(row)));
        }

        // Stroke / text color.
        let mut stroke_row = div().flex().flex_wrap().gap(px(4.));
        let active_color = if editing_text && !editing_math { mark.and_then(|m| m.color).unwrap_or(st.stroke) } else { st.stroke };
        for c in STROKE_COLORS {
            stroke_row = stroke_row.child(swatch(format!("stroke-{c:x}"), Some(c), active_color == c).on_click(
                cx.listener(move |this, _, _, cx| {
                    let math_edit = matches!(this.editing.as_ref().map(|e| e.target), Some(Target::Text(id)) if this.get(id).is_some_and(|e| e.shape == Shape::Math));
                    if this.editing.is_some() && !math_edit {
                        this.apply_mark(|m| m.color = Some(c));
                    } else {
                        this.apply_style(|s| s.stroke = c);
                    }
                    cx.notify();
                }),
            ));
        }
        panel = panel.child(section(if only_text { "Text color" } else { "Stroke" }).child(stroke_row));

        if text_ctx {
            let mut hl_row = div().flex().gap(px(4.));
            for c in HIGHLIGHTS {
                let active = mark.map_or(c.is_none(), |m| m.highlight == c);
                hl_row = hl_row.child(swatch(format!("hl-{c:?}"), c, active).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.apply_mark(|m| m.highlight = c);
                        cx.notify();
                    },
                )));
            }
            let bold = mark.is_some_and(|m| m.bold);
            hl_row = hl_row.child(
                option_button("bold", bold)
                    .font_weight(FontWeight::BOLD)
                    .child("B")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let on = !this.current_mark().is_some_and(|m| m.bold);
                        this.apply_mark(|m| m.bold = on);
                        cx.notify();
                    })),
            );
            panel = panel.child(section("Highlight · Bold").child(hl_row));

            let mut f_row = div().flex().gap(px(4.));
            for (label, fsz) in FONT_SIZES {
                f_row = f_row.child(
                    option_button(format!("font-{label}"), st.font_size == fsz).child(label).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.apply_style(|s| s.font_size = fsz);
                            cx.notify();
                        }),
                    ),
                );
            }
            panel = panel.child(section("Font size").child(f_row));
        }

        if math_ctx && !text_ctx {
            let mut f_row = div().flex().gap(px(4.));
            for (label, fsz) in [("S", 20.0f32), ("M", 28.0), ("L", 36.0), ("XL", 48.0)] {
                f_row = f_row.child(
                    option_button(format!("mfont-{label}"), st.font_size == fsz).child(label).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.apply_style(|s| s.font_size = fsz);
                            cx.notify();
                        }),
                    ),
                );
            }
            panel = panel.child(section("Formula size").child(f_row));
        }

        if let Some((_, cell)) = self.table_target() {
            let op = |id: &'static str, label: &'static str, cx: &mut Context<Self>| {
                option_button(id, false).px(px(7.)).child(label).on_click(cx.listener(move |this, _, _, cx| {
                    this.table_op(id);
                    cx.notify();
                }))
            };
            let header_on = self.table_target().and_then(|(id, _)| self.get(id)).is_some_and(|e| e.table.as_ref().unwrap().header);
            panel = panel.child(
                section(if cell.is_some() { "Table (at cursor)" } else { "Table" }).child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(4.))
                        .child(op("row+", "+ Row", cx))
                        .child(op("col+", "+ Col", cx))
                        .child(op("row-", "− Row", cx))
                        .child(op("col-", "− Col", cx))
                        .child(option_button("header", header_on).px(px(7.)).child("Header").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.table_op("header");
                                cx.notify();
                            },
                        ))),
                ),
            );
        }

        if has(&|s| s.is_box() || s == Shape::Table) {
            let mut fill_row = div().flex().gap(px(4.));
            for c in FILL_COLORS {
                fill_row = fill_row.child(swatch(format!("fill-{c:?}"), c, st.fill == c).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.apply_style(|s| s.fill = c);
                        cx.notify();
                    },
                )));
            }
            panel = panel.child(section(if has(&|s| s.is_box()) { "Background" } else { "Header color" }).child(fill_row));
        }
        if has(&|s| s.is_box()) {
            let mut fs_row = div().flex().gap(px(4.));
            for fs in [FillStyle::Hachure, FillStyle::CrossHatch, FillStyle::Solid] {
                fs_row = fs_row.child(
                    option_button(format!("fs-{fs:?}"), st.fill_style == fs)
                        .child(icon(Icon::Fill(fs), TEXT, 16.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.apply_style(|s| s.fill_style = fs);
                            cx.notify();
                        })),
                );
            }
            panel = panel.child(section("Fill").child(fs_row));
        }
        if !only_text {
            let mut w_row = div().flex().gap(px(4.));
            for w in [1.0f32, 2.0, 4.0] {
                w_row = w_row.child(
                    option_button(format!("w-{w}"), st.width == w).child(icon(Icon::Width(w), TEXT, 18.)).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.apply_style(|s| s.width = w);
                            cx.notify();
                        }),
                    ),
                );
            }
            panel = panel.child(section("Stroke width").child(w_row));
        }
        if has(&|s| s.is_box() || s.is_linear() || s == Shape::Table) {
            let mut r_row = div().flex().gap(px(4.));
            for r in [0.0f32, 1.0, 2.0] {
                r_row = r_row.child(
                    option_button(format!("r-{r}"), st.roughness == r).child(icon(Icon::Rough(r), TEXT, 18.)).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.apply_style(|s| s.roughness = r);
                            cx.notify();
                        }),
                    ),
                );
            }
            panel = panel.child(section("Sloppiness").child(r_row));
        }
        if has(&|s| s == Shape::Rectangle) {
            let row = div()
                .flex()
                .gap(px(4.))
                .child(option_button("sharp", !st.rounded).child(icon(Icon::Sharp, TEXT, 16.)).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.apply_style(|s| s.rounded = false);
                        cx.notify();
                    },
                )))
                .child(option_button("round", st.rounded).child(icon(Icon::Round, TEXT, 16.)).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.apply_style(|s| s.rounded = true);
                        cx.notify();
                    },
                )));
            panel = panel.child(section("Edges").child(row));
        }
        if has(&|s| s == Shape::Arrow) {
            let mut row = div().flex().gap(px(4.));
            for (i, a) in [0.5f32, 0.8, 1.3].into_iter().enumerate() {
                row = row.child(
                    option_button(format!("ah-{i}"), (st.arrowhead - a).abs() < 0.01)
                        .child(icon(Icon::Arrowhead(a), TEXT, 18.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.apply_style(|s| s.arrowhead = a);
                            cx.notify();
                        })),
                );
            }
            panel = panel.child(section("Arrowhead").child(row));
        }
        if !self.selected.is_empty() && !editing_text {
            let act = |id: &'static str, label: &'static str| option_button(id, false).px(px(8.)).child(label);
            panel = panel.child(
                section("Actions").child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(4.))
                        .child(act("act-front", "Front").on_click(cx.listener(|this, _, _, cx| {
                            this.reorder(true);
                            cx.notify();
                        })))
                        .child(act("act-back", "Back").on_click(cx.listener(|this, _, _, cx| {
                            this.reorder(false);
                            cx.notify();
                        })))
                        .child(act("act-dup", "Duplicate").on_click(cx.listener(|this, _, _, cx| {
                            this.duplicate(this.selected_elements(), v2(12., 12.));
                            cx.notify();
                        })))
                        .child(act("act-del", "Delete").on_click(cx.listener(|this, _, _, cx| {
                            this.delete_selected();
                            cx.notify();
                        }))),
                ),
            );
        }
        Some(panel)
    }

    fn layers_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let doc = self.doc();
        let small = |id: String, ic: Icon| {
            div()
                .id(SharedString::from(id))
                .size(px(24.))
                .rounded(px(5.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|d| d.bg(color(0xeceaff)))
                .child(icon(ic, TEXT, 15.))
        };
        let mut list = div().flex().flex_col().gap(px(2.));
        for layer in doc.layers.iter().rev() {
            let id = layer.id;
            let active = doc.active_layer == id;
            let count = doc.elements.iter().filter(|e| e.layer == id).count();
            list = list.child(
                div()
                    .id(SharedString::from(format!("layer-{id}")))
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .px(px(4.))
                    .py(px(2.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .when(active, |d| d.bg(color(ACCENT_LIGHT)))
                    .when(!active, |d| d.hover(|d| d.bg(color(0xf6f6f9))))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &gpui::MouseDownEvent, window, cx| {
                            this.finish_editing();
                            this.set_active_layer(id);
                            if ev.click_count >= 2 {
                                this.start_editing(Target::LayerName(id), false);
                            }
                            window.focus(&this.focus, cx);
                            cx.notify();
                        }),
                    )
                    .child(small(format!("eye-{id}"), Icon::Eye(layer.visible)).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.layer_toggle(id, false);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ))
                    .child(small(format!("lock-{id}"), Icon::Lock(layer.locked)).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.layer_toggle(id, true);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .ml(px(4.))
                            .when(!layer.visible, |d| d.opacity(0.45))
                            .child(self.name_label(Target::LayerName(id), &layer.name)),
                    )
                    .child(div().text_size(px(11.)).text_color(color(MUTED)).mr(px(4.)).child(count.to_string())),
            );
        }
        let footer = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .pt(px(6.))
            .border_t_1()
            .border_color(color(ISLAND_BORDER))
            .child(small("layer-add".into(), Icon::Plus).on_click(cx.listener(|this, _, _, cx| {
                this.add_layer();
                cx.notify();
            })))
            .child(small("layer-up".into(), Icon::Up).on_click(cx.listener(|this, _, _, cx| {
                this.move_layer(true);
                cx.notify();
            })))
            .child(small("layer-down".into(), Icon::Down).on_click(cx.listener(|this, _, _, cx| {
                this.move_layer(false);
                cx.notify();
            })))
            .when(doc.layers.len() > 1, |d| {
                d.child(small("layer-del".into(), Icon::Close).on_click(cx.listener(|this, _, _, cx| {
                    this.delete_layer();
                    cx.notify();
                })))
            })
            .child(div().flex_1())
            .when(!self.selected.is_empty(), |d| {
                d.child(option_button("layer-move", false).px(px(6.)).text_size(px(11.)).child("Move selection here").on_click(
                    cx.listener(|this, _, _, cx| {
                        this.selection_to_active_layer();
                        cx.notify();
                    }),
                ))
            });
        island()
            .absolute()
            .top(px(64.))
            .right(px(16.))
            .w(px(230.))
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(color(MUTED))
                    .px(px(4.))
                    .child("Layers · double-click to rename"),
            )
            .child(list)
            .child(footer)
    }

    fn top_right(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = island().flex().items_center().gap(px(2.));
        for p in Paper::ALL {
            row = row.child(
                option_button(format!("paper-{p:?}"), self.doc().paper == p)
                    .px(px(7.))
                    .child(p.label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_paper(p);
                        cx.notify();
                    })),
            );
        }
        row = row
            .child(div().w(px(1.)).h(px(20.)).mx(px(3.)).bg(color(ISLAND_BORDER)))
            .child(option_button("layers-toggle", self.layers_open).px(px(8.)).child("Layers").on_click(cx.listener(
                |this, _, _, cx| {
                    this.layers_open = !this.layers_open;
                    cx.notify();
                },
            )));
        div().absolute().top(px(16.)).right(px(16.)).child(row)
    }

    fn bottom_left(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let btn = |id: &'static str| {
            div()
                .id(id)
                .h(px(32.))
                .min_w(px(32.))
                .px(px(6.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(13.))
                .text_color(color(TEXT))
                .hover(|d| d.bg(color(0xf1f0ff)))
        };
        let zoom_pct = format!("{:.0}%", self.view().zoom * 100.0);
        let doc = self.doc();
        div()
            .absolute()
            .bottom(px(16.))
            .left(px(16.))
            .flex()
            .gap(px(8.))
            .child(
                island()
                    .flex()
                    .items_center()
                    .child(btn("zoom-out").child("−").on_click(cx.listener(|this, _, _, cx| {
                        this.zoom_center(1.0 / 1.2);
                        cx.notify();
                    })))
                    .child(btn("zoom-reset").min_w(px(56.)).child(zoom_pct).on_click(cx.listener(|this, _, _, cx| {
                        this.reset_zoom();
                        cx.notify();
                    })))
                    .child(btn("zoom-in").child("+").on_click(cx.listener(|this, _, _, cx| {
                        this.zoom_center(1.2);
                        cx.notify();
                    }))),
            )
            .child(
                island()
                    .flex()
                    .items_center()
                    .child(
                        btn("undo")
                            .opacity(if doc.undo.is_empty() { 0.4 } else { 1.0 })
                            .child(icon(Icon::Undo, TEXT, 18.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.undo();
                                cx.notify();
                            })),
                    )
                    .child(
                        btn("redo")
                            .opacity(if doc.redo.is_empty() { 0.4 } else { 1.0 })
                            .child(icon(Icon::Redo, TEXT, 18.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.redo();
                                cx.notify();
                            })),
                    ),
            )
    }

    fn board_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = island().flex().items_center().gap(px(2.));
        let many = self.boards.len() > 1;
        for (i, b) in self.boards.iter().enumerate() {
            let active = i == self.active;
            let confirming = self.confirm_close == Some(i);
            let mut tab = div()
                .id(SharedString::from(format!("board-{i}")))
                .flex()
                .items_center()
                .gap(px(4.))
                .h(px(30.))
                .pl(px(10.))
                .pr(px(if active && many { 4. } else { 10. }))
                .rounded(px(7.))
                .cursor_pointer()
                .text_color(color(if active { 0x3b38a0 } else { TEXT }))
                .when(active, |d| d.bg(color(ACCENT_LIGHT)))
                .when(!active, |d| d.hover(|d| d.bg(color(0xf6f6f9))))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &gpui::MouseDownEvent, window, cx| {
                        this.switch_board(i);
                        if ev.click_count >= 2 {
                            this.start_editing(Target::BoardName(i), false);
                        }
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }),
                )
                .child(self.name_label(Target::BoardName(i), &b.name));
            if active && many {
                tab = tab.child(
                    div()
                        .id(SharedString::from(format!("close-{i}")))
                        .flex()
                        .items_center()
                        .justify_center()
                        .h(px(22.))
                        .min_w(px(22.))
                        .px(px(if confirming { 6. } else { 0. }))
                        .rounded(px(5.))
                        .text_size(px(11.))
                        .when(confirming, |d| d.bg(color(0xffe3e3)).text_color(color(0xc92a2a)).child("Delete?"))
                        .when(!confirming, |d| d.hover(|d| d.bg(color(0xd9d6ff))).child(icon(Icon::Close, TEXT, 13.)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.close_board(i);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                );
            }
            row = row.child(tab);
        }
        row = row.child(
            div()
                .id("board-new")
                .size(px(30.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|d| d.bg(color(0xf1f0ff)))
                .child(icon(Icon::Plus, TEXT, 16.))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.new_board();
                    cx.notify();
                })),
        );
        div().absolute().bottom(px(16.)).left_0().right_0().flex().justify_center().child(row)
    }

    fn file_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let item = |id: &'static str, label: &'static str| option_button(id, false).px(px(9.)).child(label);
        let what = if self.selected.is_empty() { "board" } else { "selection" };
        div().absolute().top(px(16.)).left(px(16.)).child(
            island()
                .flex()
                .items_center()
                .gap(px(2.))
                .child(item("file-open", "Open").on_click(cx.listener(|this, _, _, cx| {
                    this.open_board_file(cx);
                    cx.notify();
                })))
                .child(item("file-save", "Save").on_click(cx.listener(|this, _, _, cx| {
                    this.save_board_file(cx);
                    cx.notify();
                })))
                .child(item("file-backup", "Backup all").on_click(cx.listener(|this, _, _, cx| {
                    this.backup_all(cx);
                    cx.notify();
                })))
                .child(div().w(px(1.)).h(px(20.)).mx(px(3.)).bg(color(ISLAND_BORDER)))
                .child(div().text_size(px(11.)).text_color(color(MUTED)).mr(px(2.)).child(format!("Export {what}:")))
                .child(item("export-png", "PNG").on_click(cx.listener(|this, _, window, cx| {
                    this.export_image(true, window, cx);
                    cx.notify();
                })))
                .child(item("export-svg", "SVG").on_click(cx.listener(|this, _, window, cx| {
                    this.export_image(false, window, cx);
                    cx.notify();
                }))),
        )
    }

    fn toast_view(&self) -> Option<impl IntoElement> {
        let msg = self.toast.clone()?;
        Some(
            div().absolute().bottom(px(64.)).left_0().right_0().flex().justify_center().child(
                div()
                    .px(px(14.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .bg(color(0x2b2b33))
                    .text_color(gpui::white())
                    .text_size(px(13.))
                    .shadow_md()
                    .child(msg),
            ),
        )
    }

    fn status(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let n = self.doc().elements.len();
        let saved = if !self.loaded {
            "Loading…"
        } else if !self.saved_ok {
            "NOT SAVED — use Backup all"
        } else if self.dirty {
            "Saving…"
        } else {
            "Saved in this browser"
        };
        div()
            .absolute()
            .bottom(px(16.))
            .right(px(16.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(color(if self.saved_ok { MUTED } else { 0xe03131 }))
                    .child(format!("{n} elements · {saved}")),
            )
            .child(
                island().flex().gap(px(2.))
                    .child(option_button("perf", false).px(px(8.)).child("Perf test").on_click(cx.listener(|this, _, _, cx| {
                        this.perf_board();
                        cx.notify();
                    })))
                    .child(option_button("clear", false).px(px(8.)).child("Clear").on_click(cx.listener(|this, _, _, cx| {
                        this.clear();
                        cx.notify();
                    }))),
            )
    }
}

impl Render for Whiteboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vs = window.viewport_size();
        self.viewport = v2(f32::from(vs.width), f32::from(vs.height));
        self.measure(window);
        let frame = self.build_frame();
        let entity: Entity<Self> = cx.entity();
        let focus = self.focus.clone();

        let panning = matches!(self.drag, Drag::Panning { .. });
        let surface = div()
            .id("surface")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .map(|d| {
                if panning {
                    d.cursor_grabbing()
                } else if self.space_down || self.tool == Tool::Hand {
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
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| this.on_scroll(ev, cx)))
            .on_pinch(cx.listener(|this, ev: &PinchEvent, _, cx| {
                this.zoom_at(pv(ev.position), 1.0 + ev.delta);
                cx.notify();
            }))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx: &mut App| {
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
                        paint_scene(&frame, bounds, window, cx);
                    },
                )
                .size_full(),
            );

        div()
            .size_full()
            .relative()
            .bg(gpui::white())
            .font_family(UI_FONT)
            .text_color(color(TEXT))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_key_up(cx.listener(|this, ev: &KeyUpEvent, _, cx| this.on_key_up(ev, cx)))
            .child(surface)
            .child(self.text_layer())
            .child(self.toolbar(cx))
            .children(self.properties(cx))
            .child(self.top_right(cx))
            .when(self.layers_open, |d| d.child(self.layers_panel(cx)))
            .child(self.bottom_left(cx))
            .child(self.board_tabs(cx))
            .child(self.status(cx))
            .child(self.file_menu(cx))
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
                        .bg(gpui::white())
                        .occlude()
                        .text_color(color(MUTED))
                        .child("Loading your boards…"),
                )
            })
    }
}
