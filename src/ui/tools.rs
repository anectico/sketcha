use super::*;

impl Whiteboard {
    pub(crate) fn tool_button(&self, tool: Tool, cx: &mut Context<Self>) -> impl IntoElement {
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
                    cx.stop_propagation();
                    if this.preview.is_some() {
                        return;
                    }
                    this.set_tool(tool);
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
        let mut row = island().flex().items_center().gap(px(1.));
        for (i, tool) in Tool::ALL.into_iter().enumerate() {
            if matches!(i, 2 | 9 | 13 | 15) {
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

    pub(crate) fn properties(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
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
        if text_ctx && can_mark {
            let mut hl_row = div().flex().gap(px(4.));
            for c in HIGHLIGHTS.into_iter().filter(|_| !code_only) {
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
                        let on = !this.shown_mark().is_some_and(|m| m.bold);
                        this.apply_mark(|m| m.bold = on);
                        cx.notify();
                    })),
            );
            panel = panel.child(section(if code_only { "Bold" } else { "Highlight · Bold" }).child(hl_row));
        }

        if text_ctx {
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
                    option_button(format!("fs-{fs:?}"), st.fill_style == fs)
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
                    option_button(format!("w-{w}"), st.width == w)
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
                    option_button(format!("r-{r}"), st.roughness == r)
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
                .child(option_button("sharp", !st.rounded).child(icon(Icon::Sharp, TEXT, 16.)).tooltip(tip("Sharp corners")).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.apply_style(|s| s.rounded = false);
                        cx.notify();
                    },
                )))
                .child(option_button("round", st.rounded).child(icon(Icon::Round, TEXT, 16.)).tooltip(tip("Rounded corners")).on_click(cx.listener(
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
            let act = |id: &'static str, label: &'static str| option_button(id, false).px(px(8.)).child(label);
            let mut extra = div().flex().flex_wrap().gap(px(4.));
            if self.selected.len() >= 2 && !grouped {
                extra = extra.child(act("act-group", "Group ⌘G").on_click(cx.listener(|this, _, _, cx| {
                    this.group_selected();
                    cx.notify();
                })));
            }
            if any_group {
                extra = extra.child(act("act-ungroup", "Ungroup ⌘⇧G").on_click(cx.listener(|this, _, _, cx| {
                    this.ungroup_selected();
                    cx.notify();
                })));
            }
            extra = extra.child(act("act-lib", "+ Library").on_click(cx.listener(|this, _, _, cx| {
                this.add_to_library(cx);
                cx.notify();
            })));
            panel = panel.child(extra);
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
                            this.duplicate(this.selected_elements(), v2(12., 12.), true);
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
}
