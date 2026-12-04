use super::*;

const TOOL_SIZE: f32 = 36.;
const TOOL_GAP: f32 = 1.;
const TOOL_SEPARATOR: f32 = 1. + 6. + TOOL_GAP;
const TOOL_GROUP_STARTS: [usize; 4] = [2, 9, 13, 15];
const ISLAND_CHROME: f32 = 2. * 4. + 2.;
const EDGE_MARGIN: f32 = 16.;
const TOOLBAR_CLEARANCE: f32 = 12.;
const TOP_LEFT_WIDTH: f32 = 32. + ISLAND_CHROME;
const TOP_RIGHT_CLOSED_WIDTH: f32 = 28. + ISLAND_CHROME;
const TOP_RIGHT_OPEN_WIDTH: f32 = 340.;

fn tool_separator() -> gpui::Div {
    div().w(px(1.)).h(px(24.)).mx(px(3.)).bg(color(ISLAND_BORDER))
}

fn toolbar_width(shown: usize, with_more: bool) -> f32 {
    let buttons = shown + usize::from(with_more);
    let separators = TOOL_GROUP_STARTS.iter().filter(|&&i| i < shown).count() + usize::from(with_more && shown > 0);
    ISLAND_CHROME + buttons as f32 * TOOL_SIZE + buttons.saturating_sub(1) as f32 * TOOL_GAP + separators as f32 * TOOL_SEPARATOR
}

impl Whiteboard {
    pub(crate) fn tool_button(&self, tool: Tool, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.tool == tool;
        div()
            .id(SharedString::from(format!("tool-{tool:?}")))
            .size(px(TOOL_SIZE))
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
                    cx.stop_propagation();
                    if this.preview.is_some() {
                        return;
                    }
                    this.set_tool(tool, cx);
                    if this.menu == Some(Menu::Tools) {
                        this.menu = None;
                    }
                    window.focus(&this.focus, cx);
                    cx.notify();
                }),
            )
            .child(icon(Icon::Tool(tool), if active { 0x4a47b1 } else { TEXT }, 18.))
            .tooltip(tip(format!("{} ({})", tool.label(), tool.shortcut())))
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

    pub(crate) fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (shown, inset_left, inset_right) = self.toolbar_layout();
        let (visible, hidden) = Tool::ALL.split_at(shown);
        let mut row = island().flex().items_center().gap(px(TOOL_GAP));
        for (i, tool) in visible.iter().enumerate() {
            if i > 0 && TOOL_GROUP_STARTS.contains(&i) {
                row = row.child(tool_separator());
            }
            row = row.child(self.tool_button(*tool, cx));
        }
        if !hidden.is_empty() {
            if shown > 0 {
                row = row.child(tool_separator());
            }
            row = row.child(self.more_tools(hidden, cx));
        }
        div()
            .absolute()
            .top(px(16.))
            .left(px(inset_left))
            .right(px(inset_right))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .child(row)
            .child(div().px(px(8.)).text_center().text_size(px(12.)).text_color(color(MUTED)).child(self.hint()))
    }

    fn toolbar_layout(&self) -> (usize, f32, f32) {
        let right_island = if self.toolbar_open { TOP_RIGHT_OPEN_WIDTH } else { TOP_RIGHT_CLOSED_WIDTH };
        let left = TOP_LEFT_WIDTH + EDGE_MARGIN + TOOLBAR_CLEARANCE;
        let right = right_island + EDGE_MARGIN + TOOLBAR_CLEARANCE;
        let all = Tool::ALL.len();
        if toolbar_width(all, false) <= self.viewport.x - 2.0 * left.max(right) {
            return (all, 0.0, 0.0);
        }
        let available = self.viewport.x - left - right;
        if toolbar_width(all, false) <= available {
            return (all, left, right);
        }
        let shown = (0..all).rev().find(|&n| toolbar_width(n, true) <= available).unwrap_or(0);
        (shown, left, right)
    }

    fn more_tools(&self, hidden: &[Tool], cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.menu == Some(Menu::Tools);
        let holds_active = hidden.contains(&self.tool);
        let trigger = div()
            .id("tools-more")
            .size(px(TOOL_SIZE))
            .rounded(px(8.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(open || holds_active, |d| d.bg(color(ACCENT_LIGHT)))
            .when(!open && !holds_active, |d| d.hover(|d| d.bg(color(0xf1f0ff))))
            .child(match (holds_active, open) {
                (true, false) => icon(Icon::Tool(self.tool), 0x4a47b1, 18.),
                (_, true) => icon(Icon::Up, TEXT, 18.),
                (false, false) => icon(Icon::Down, TEXT, 18.),
            })
            .tooltip(tip(if open { "Hide tools" } else { "More tools" }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    if this.preview.is_some() {
                        return;
                    }
                    this.menu = if this.menu == Some(Menu::Tools) { None } else { Some(Menu::Tools) };
                    window.focus(&this.focus, cx);
                    cx.notify();
                }),
            );
        let mut wrap = div().relative().on_mouse_down_out(Self::close_menu_on_outside_click(Menu::Tools, cx)).child(trigger);
        if open {
            let mut list = island().flex().flex_col().gap(px(TOOL_GAP));
            for tool in hidden {
                list = list.child(self.tool_button(*tool, cx));
            }
            wrap = wrap.child(gpui::deferred(div().absolute().top(px(TOOL_SIZE + 10.)).right(px(-5.)).child(list)).with_priority(1));
        }
        wrap
    }

    pub(crate) fn hint(&self) -> &'static str {
        match self.editing.as_ref().map(|e| e.target) {
            Some(Target::Cell(..)) => {
                return "Tab / Shift+Tab: next / previous cell · Enter: cell below · Shift+Enter: new line · Esc: done";
            }
            Some(Target::Text(id)) if self.get(id).is_some_and(|e| e.shape == Shape::Frame) => {
                return "Type the frame name · Esc or click outside to finish";
            }
            Some(Target::Text(id)) if self.get(id).is_some_and(|e| e.shape == Shape::Math) => {
                return "Type LaTeX: \\frac{a}{b} · x^2 · x_i · \\sqrt{x} · \\sum_{i=1}^{n} · \\alpha · \\begin{pmatrix}…\\end{pmatrix} · Esc to finish";
            }
            Some(Target::Text(id)) if self.get(id).is_some_and(|e| e.shape == Shape::Code) => {
                return "Tab indents · Enter keeps the indent · ⌘B bold · ⌘Enter or Esc to finish";
            }
            Some(Target::Text(_)) => {
                return "Select text, then pick a color, highlight or ⌘B · ⌘⇧H highlight · Esc or click outside to finish";
            }
            Some(_) => return "Enter to save the name · Esc to finish",
            None => {}
        }
        match self.tool {
            Tool::Hand => "Drag to move the canvas · Scroll to pan · Ctrl/⌘ + scroll to zoom",
            Tool::Select if self.snap => {
                "Double-click: edit or add text · Drag with snapping (hold Alt to skip) · ⌘G group · Space+drag to pan"
            }
            Tool::Select => "Double-click: edit or add text · Drag to move · ⌘G group · Space+drag to pan",
            Tool::Pencil => "Click and drag to draw freehand",
            Tool::Highlighter => "Drag to highlight — strokes are translucent",
            Tool::Text => "Click to add text · type a Markdown table (| a | b |) and it becomes a real table",
            Tool::Code => "Click to add a code block · syntax is highlighted as you type",
            Tool::Math => "Click to add a formula · type LaTeX and see it typeset live · paste $$…$$ to create one",
            Tool::Table => "Click to place a table · type in cells, Tab to move",
            Tool::Image => "Pick images · or paste / drag & drop them onto the board",
            Tool::Frame => "Drag to draw a frame — frames group content and become slides in Present",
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

    fn editing_shape_is(&self, f: impl Fn(Shape) -> bool) -> bool {
        match self.editing.as_ref().map(|e| e.target) {
            Some(Target::Text(id) | Target::Cell(id, ..)) => self.get(id).is_some_and(|e| f(e.shape)),
            _ => false,
        }
    }

    fn editing_marks(&self) -> bool {
        self.editing_shape_is(|s| !matches!(s, Shape::Math | Shape::Frame))
    }

    fn shown_mark(&self) -> Option<Mark> {
        self.current_mark().or_else(|| {
            let el = self.doc().elements.iter().find(|e| self.selected.contains(&e.id))?;
            el.text.marks.first().copied().or_else(|| el.table.as_ref()?.cells.iter().flatten().find_map(|c| c.marks.first().copied()))
        })
    }

    pub(crate) fn properties(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        if self.panel_behind_icon() && self.panel_open.is_none() {
            return None;
        }
        let panel = self.properties_panel(cx)?;
        match &self.panel_open {
            Some(open) if self.panel_mode == PanelMode::IconFloating => Some(
                gpui::deferred(
                    gpui::anchored()
                        .position(gpui::point(px(open.at.x), px(open.at.y)))
                        .snap_to_window_with_margin(px(12.))
                        .child(panel),
                )
                .with_priority(1)
                .into_any_element(),
            ),
            _ => Some(panel.absolute().top(px(108.)).left(px(16.)).into_any_element()),
        }
    }

    pub(crate) fn panel_trigger(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if !self.panel_behind_icon() || self.preview.is_some() || self.present.is_some() || !matches!(self.drag, Drag::None) {
            return None;
        }
        let view = self.view();
        let bounds = self.selected.iter().filter_map(|id| self.get(*id)).map(|e| e.bounds()).reduce(|a, b| a.union(&b))?;
        let pad = self.selection_pad();
        let (top_right, bottom) = (view.to_screen(v2(bounds.max.x + pad, bounds.min.y - pad)), view.to_screen(v2(0., bounds.max.y + pad)).y);
        let size = 30.0;
        let x = (top_right.x + 10.0).clamp(8.0, (self.viewport.x - size - 8.0).max(8.0));
        let y = top_right.y.clamp(8.0, (self.viewport.y - size - 8.0).max(8.0));
        if bottom < 0.0 || top_right.y > self.viewport.y {
            return None;
        }
        let open = self.panel_open.is_some();
        Some(
            div()
                .id("panel-trigger")
                .absolute()
                .left(px(x))
                .top(px(y))
                .size(px(size))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(color(if open { ACCENT_LIGHT } else { 0xffffff }))
                .border_1()
                .border_color(color(if open { ACCENT } else { ISLAND_BORDER }))
                .shadow_md()
                .occlude()
                .hover(|d| d.bg(color(ACCENT_LIGHT)))
                .child(icon(Icon::Palette, TEXT, 16.))
                .tooltip(tip(if open { "Hide style and actions" } else { "Style and actions" }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.panel_open = match this.panel_open {
                            Some(_) => None,
                            None => Some(PanelOpen { for_ids: this.selected.clone(), at: v2(x + size + 8.0, y) }),
                        };
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }),
                ),
        )
    }

    fn properties_panel(&self, cx: &mut Context<Self>) -> Option<gpui::Stateful<gpui::Div>> {
        let editing_element = self.editing_shape_is(|_| true);
        let editing_text = self.editing_shape_is(|s| s != Shape::Frame);
        let shapes: Vec<Shape> = if !self.selected.is_empty() {
            self.selected.iter().filter_map(|id| self.get(*id)).map(|e| e.shape).collect()
        } else {
            self.tool.shape().into_iter().collect()
        };
        if shapes.is_empty() && !editing_text && self.tool != Tool::Eraser {
            return None;
        }
        let has = |f: &dyn Fn(Shape) -> bool| shapes.iter().any(|s| f(*s));
        let editing_math = self.editing_shape_is(|s| s == Shape::Math);
        let text_ctx = (editing_text && !editing_math) || has(&|s| matches!(s, Shape::Text | Shape::Code | Shape::Table));
        let math_ctx = editing_math || has(&|s| s == Shape::Math);
        let only_text = editing_text || (!shapes.is_empty() && shapes.iter().all(|s| matches!(s, Shape::Text | Shape::Code | Shape::Math | Shape::Table)));
        let st = self.displayed_style();
        let mark = self.shown_mark();

        let mut panel = island()
            .id("props")
            .w(px(216.))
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
                    option_button(format!("er-{label}"), self.eraser_partial == partial).flex_1()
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

        let media_only = !shapes.is_empty() && !editing_text && shapes.iter().all(|s| matches!(s, Shape::Image | Shape::Frame));
        let code_only = !shapes.is_empty() && shapes.iter().all(|s| *s == Shape::Code);
        let mut stroke_row = div().flex().flex_wrap().gap(px(4.));
        let active_color = if editing_text && !editing_math { mark.and_then(|m| m.color).unwrap_or(st.stroke) } else { st.stroke };
        for c in STROKE_COLORS {
            stroke_row = stroke_row.child(swatch(format!("stroke-{c:x}"), Some(c), active_color == c).on_click(
                cx.listener(move |this, _, _, cx| {
                    if this.editing_marks() {
                        this.apply_mark(|m| m.color = Some(c));
                    } else {
                        this.apply_style(|s| s.stroke = c);
                    }
                    cx.notify();
                }),
            ));
        }
        if !media_only && !code_only {
            panel = panel.child(section(if only_text { "Text color" } else { "Stroke" }).child(stroke_row));
        }

        let can_mark = self.editing_marks() || !self.selected.is_empty();
        if text_ctx && can_mark && !code_only {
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
            panel = panel.child(section("Highlight").child(hl_row));
        }

        if text_ctx {
            let nearest = FONT_SIZES
                .iter()
                .map(|(_, f)| *f)
                .min_by(|a, b| (a - st.font_size).abs().total_cmp(&(b - st.font_size).abs()))
                .unwrap_or(st.font_size);
            let mut f_row = div().flex().gap(px(4.));
            for (label, fsz) in FONT_SIZES {
                f_row = f_row.child(
                    option_button(format!("font-{label}"), nearest == fsz).flex_1().child(label).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.apply_style(|s| s.font_size = fsz);
                            cx.notify();
                        }),
                    ),
                );
            }
            if can_mark {
                let bold = mark.is_some_and(|m| m.bold);
                f_row = f_row.child(div().w(px(1.)).h(px(18.)).mx(px(2.)).my_auto().bg(color(ISLAND_BORDER))).child(
                    option_button("bold", bold)
                        .flex_1()
                        .font_weight(FontWeight::BOLD)
                        .child("B")
                        .tooltip(tip("Bold"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let on = !this.shown_mark().is_some_and(|m| m.bold);
                            this.apply_mark(|m| m.bold = on);
                            cx.notify();
                        })),
                );
            }
            panel = panel.child(section(if can_mark { "Font size · Bold" } else { "Font size" }).child(f_row));
        }

        if math_ctx && !text_ctx {
            let mut f_row = div().flex().gap(px(4.));
            for (label, fsz) in [("S", 20.0f32), ("M", 28.0), ("L", 36.0), ("XL", 48.0)] {
                f_row = f_row.child(
                    option_button(format!("mfont-{label}"), st.font_size == fsz).flex_1().child(label).on_click(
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
            let table = self.table_target().and_then(|(id, _)| self.get(id)).and_then(|e| e.table.as_ref());
            let header_on = table.is_some_and(|t| t.header);
            let can_remove_row = table.is_some_and(|t| t.rows.len() > 1);
            let can_remove_col = table.is_some_and(|t| t.cols.len() > 1);
            panel = panel.child(
                section(if cell.is_some() { "Table (at cursor)" } else { "Table" }).child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(4.))
                        .child(op("row+", "+ Row", cx))
                        .child(op("col+", "+ Col", cx))
                        .when(can_remove_row, |d| d.child(op("row-", "− Row", cx)))
                        .when(can_remove_col, |d| d.child(op("col-", "− Col", cx)))
                        .child(option_button("header", header_on).px(px(7.)).child("Header").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.table_op("header");
                                cx.notify();
                            },
                        ))),
                ),
            );
        }

        if has(&|s| s == Shape::Frame) && !has(&|s| s.is_box() || s == Shape::Table) {
            let mut fill_row = div().flex().gap(px(4.));
            for c in [None, Some(0xf8f9fa), Some(0xebfbee), Some(0xfff5f5), Some(0xe7f5ff), Some(0xfff9db)] {
                fill_row = fill_row.child(swatch(format!("ffill-{c:?}"), c, st.fill == c).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.apply_style(|s| s.fill = c);
                        cx.notify();
                    },
                )));
            }
            panel = panel.child(section("Frame background").child(fill_row));
        }
        let header_fill_shows = self.selected.is_empty()
            || self.selected_elements().iter().any(|e| e.table.as_ref().is_some_and(|t| t.header));
        if has(&|s| s.is_box()) || (has(&|s| s == Shape::Table) && header_fill_shows) {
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
                    option_button(format!("fs-{fs:?}"), st.fill_style == fs).flex_1()
                        .child(icon(Icon::Fill(fs), TEXT, 16.))
                        .tooltip(tip(match fs {
                            FillStyle::Hachure => "Hatched",
                            FillStyle::CrossHatch => "Cross-hatched",
                            _ => "Solid",
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.apply_style(|s| s.fill_style = fs);
                            cx.notify();
                        })),
                );
            }
            panel = panel.child(section("Fill").child(fs_row));
        }
        let no_stroke = !shapes.is_empty() && shapes.iter().all(|s| matches!(s, Shape::Image | Shape::Frame));
        if !only_text && !no_stroke {
            let mut w_row = div().flex().gap(px(4.));
            for w in [1.0f32, 2.0, 4.0] {
                w_row = w_row.child(
                    option_button(format!("w-{w}"), st.width == w).flex_1()
                        .child(icon(Icon::Width(w), TEXT, 18.))
                        .tooltip(tip(if w < 1.5 { "Thin" } else if w < 3.0 { "Medium" } else { "Bold" }))
                        .on_click(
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
                    option_button(format!("r-{r}"), st.roughness == r).flex_1()
                        .child(icon(Icon::Rough(r), TEXT, 18.))
                        .tooltip(tip(if r < 0.5 { "Neat" } else if r < 1.5 { "Sketchy" } else { "Very sketchy" }))
                        .on_click(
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
                .child(option_button("sharp", !st.rounded).flex_1().child(icon(Icon::Sharp, TEXT, 16.)).tooltip(tip("Sharp corners")).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.apply_style(|s| s.rounded = false);
                        cx.notify();
                    },
                )))
                .child(option_button("round", st.rounded).flex_1().child(icon(Icon::Round, TEXT, 16.)).tooltip(tip("Rounded corners")).on_click(cx.listener(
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
                    option_button(format!("ah-{i}"), (st.arrowhead - a).abs() < 0.01).flex_1()
                        .child(icon(Icon::Arrowhead(a), TEXT, 18.))
                        .tooltip(tip(["Small arrowhead", "Medium arrowhead", "Large arrowhead"][i]))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.apply_style(|s| s.arrowhead = a);
                            cx.notify();
                        })),
                );
            }
            panel = panel.child(section("Arrowhead").child(row));
        }
        let units = self.units().len();
        if units >= 2 && !editing_element {
            let mut row = div().flex().flex_wrap().gap(px(4.));
            for k in 0..6u8 {
                row = row.child(option_button(format!("align-{k}"), false)
                    .child(icon(Icon::Align(k), TEXT, 18.))
                    .tooltip(tip(["Align left", "Align center", "Align right", "Align top", "Align middle", "Align bottom"][k as usize]))
                    .on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.align(k);
                        cx.notify();
                    }),
                ));
            }
            if units >= 3 {
                for h in [true, false] {
                    row = row.child(option_button(format!("dist-{h}"), false)
                        .child(icon(Icon::Distribute(h), TEXT, 18.))
                        .tooltip(tip(if h { "Distribute horizontally" } else { "Distribute vertically" }))
                        .on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.distribute(h);
                            cx.notify();
                        }),
                    ));
                }
            }
            panel = panel.child(section(if units >= 3 { "Align · Distribute" } else { "Align" }).child(row));
        }
        if !self.selected.is_empty() && !editing_element {
            let grouped = self.selection_grouped();
            let any_group = self.selected.iter().filter_map(|id| self.get(*id)).any(|e| e.group.is_some());
            let act = |id: &'static str, label: &'static str| option_button(id, false).w(px(92.)).child(label);
            let mut grid = div().flex().flex_wrap().gap(px(4.));
            grid = grid
                .child(act("act-front", "To front").on_click(cx.listener(|this, _, _, cx| {
                    this.reorder(true);
                    cx.notify();
                })))
                .child(act("act-back", "To back").on_click(cx.listener(|this, _, _, cx| {
                    this.reorder(false);
                    cx.notify();
                })))
                .child(act("act-dup", "Duplicate").on_click(cx.listener(|this, _, _, cx| {
                    this.duplicate(this.selected_elements(), v2(12., 12.), true);
                    cx.notify();
                })))
                .child(act("act-lib", "+ Library").tooltip(tip("Save to your library")).on_click(cx.listener(|this, _, _, cx| {
                    this.add_to_library(cx);
                    cx.notify();
                })));
            if self.selected.len() >= 2 && !grouped {
                grid = grid.child(act("act-group", "Group").tooltip(tip("Group  ⌘G")).on_click(cx.listener(|this, _, _, cx| {
                    this.group_selected();
                    cx.notify();
                })));
            }
            if any_group {
                grid = grid.child(act("act-ungroup", "Ungroup").tooltip(tip("Ungroup  ⌘⇧G")).on_click(cx.listener(|this, _, _, cx| {
                    this.ungroup_selected();
                    cx.notify();
                })));
            }
            grid = grid.child(
                act("act-del", "Delete")
                    .flex_grow(1.)
                    .text_color(color(0xe03131))
                    .tooltip(tip("Delete  ⌫"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.delete_selected();
                        cx.notify();
                    })),
            );
            panel = panel.child(section("Actions").child(grid));
        }
        Some(panel)
    }
}
