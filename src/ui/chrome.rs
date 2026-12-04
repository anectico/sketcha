use super::*;

impl Whiteboard {
    pub(crate) fn close_menu_on_outside_click(
        menu: Menu,
        cx: &mut Context<Self>,
    ) -> impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _, _, cx| {
            if this.menu == Some(menu) {
                this.close_menu();
                cx.notify();
            }
        })
    }

    pub(crate) fn top_right(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let paper = self.doc().paper;
        let toggle = |id: &'static str, on: bool, ic: Icon, label: String| {
            option_button(id, on).px(px(6.)).child(icon(ic, TEXT, 16.)).tooltip(tip(label))
        };
        let side = self.side;
        let (more_icon, more_label) = if self.toolbar_open { (Icon::Collapse, "Hide options") } else { (Icon::More, "Board options") };
        let more = toggle("toolbar-more", false, more_icon, more_label.into()).on_click(cx.listener(|this, _, _, cx| {
            this.toolbar_open = !this.toolbar_open;
            if this.menu == Some(Menu::Paper) {
                this.menu = None;
            }
            cx.notify();
        }));
        let row = island().flex().items_center().gap(px(2.));
        if !self.toolbar_open {
            return div().absolute().top(px(16.)).right(px(16.)).child(row.child(more));
        }
        let row = row
            .child(
                toggle("paper", self.menu == Some(Menu::Paper), Icon::Paper, format!("Background: {}", paper.label()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.preview.is_some() {
                            return;
                        }
                        this.menu = if this.menu == Some(Menu::Paper) { None } else { Some(Menu::Paper) };
                        cx.notify();
                    })),
            )
            .child(toggle("snap", self.snap, Icon::Snap, if self.snap { "Snapping on (')" } else { "Snapping off (')" }.into()).on_click(cx.listener(|this, _, _, cx| {
                this.snap = !this.snap;
                let msg = if this.snap { "Snapping on (hold Alt to skip)" } else { "Snapping off" };
                this.show_toast(msg, cx);
            })))
            .child(div().w(px(1.)).h(px(20.)).mx(px(3.)).bg(color(ISLAND_BORDER)))
            .child(toggle("side-layers", side == Some(Side::Layers), Icon::Layers, "Layers".into()).on_click(cx.listener(
                |this, _, _, cx| {
                    this.end_preview();
                    this.menu = None;
                    this.side = if this.side == Some(Side::Layers) { None } else { Some(Side::Layers) };
                    cx.notify();
                },
            )))
            .child(toggle("side-library", side == Some(Side::Library), Icon::Books, "Library".into()).on_click(cx.listener(|this, _, _, cx| {
                this.end_preview();
                this.menu = None;
                this.side = if this.side == Some(Side::Library) { None } else { Some(Side::Library) };
                cx.notify();
            })))
            .child(toggle("side-history", side == Some(Side::History), Icon::Clock, "Version history".into()).on_click(cx.listener(|this, _, _, cx| {
                this.menu = None;
                if this.side == Some(Side::History) {
                    this.side = None;
                    this.end_preview();
                } else {
                    this.open_history(cx);
                }
                cx.notify();
            })))
            .child(toggle("dark", false, if self.dark { Icon::Sun } else { Icon::Moon }, if self.dark { "Light mode (⌥⇧D)" } else { "Dark mode (⌥⇧D)" }.into()).on_click(cx.listener(|this, _, _, cx| {
                this.set_dark(!this.dark);
                cx.notify();
            })))
            .child(div().w(px(1.)).h(px(20.)).mx(px(3.)).bg(color(ISLAND_BORDER)))
            .child(
                div()
                    .id("present")
                    .h(px(28.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .cursor_pointer()
                    .bg(paint::color(ACCENT))
                    .text_color(gpui::white())
                    .text_size(px(12.))
                    .hover(|d| d.opacity(0.9))
                    .child(icon(Icon::Play, if self.dark { TEXT } else { 0xffffff }, 12.))
                    .child("Present")
                    .tooltip(tip("Present frames as slides (F5)"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.start_presenting(cx);
                        cx.notify();
                    })),
            )
            .child(div().w(px(1.)).h(px(20.)).mx(px(3.)).bg(color(ISLAND_BORDER)))
            .child(more);
        let mut wrap = div()
            .absolute()
            .top(px(16.))
            .right(px(16.))
            .flex()
            .flex_col()
            .items_end()
            .gap(px(6.))
            .on_mouse_down_out(Self::close_menu_on_outside_click(Menu::Paper, cx))
            .child(row);
        if self.menu == Some(Menu::Paper) {
            let mut list = island().flex().flex_col().gap(px(2.)).p(px(6.)).w(px(130.));
            for p in Paper::ALL {
                list = list.child(
                    option_button(format!("paper-{p:?}"), paper == p)
                        .justify_start()
                        .px(px(10.))
                        .child(p.label())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_paper(p);
                            this.menu = None;
                            cx.notify();
                        })),
                );
            }
            wrap = wrap.child(list);
        }
        wrap
    }

    pub(crate) fn preview_banner(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let p = self.preview.as_ref()?;
        let at = self.history.get(p.index).map(|v| web::format_time(v.at)).unwrap_or_default();
        Some(
            div().absolute().top(px(72.)).left_0().right_0().flex().justify_center().child(
                island()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(6.))
                    .border_color(color(ACCENT))
                    .child(div().text_size(px(13.)).child(format!("Previewing the version from {at} (read-only)")))
                    .child(
                        div()
                            .id("ver-restore")
                            .px(px(10.))
                            .h(px(28.))
                            .flex()
                            .items_center()
                            .rounded(px(6.))
                            .cursor_pointer()
                            .bg(paint::color(ACCENT))
                            .text_color(gpui::white())
                            .text_size(px(12.))
                            .child("Restore this version")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.restore_preview(cx);
                                cx.notify();
                            })),
                    )
                    .child(option_button("ver-back", false).px(px(10.)).child("Back to current").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.end_preview();
                            cx.notify();
                        },
                    ))),
            ),
        )
    }

    pub(crate) fn present_overlay(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let p = self.present.as_ref()?;
        let name = p.frames.get(p.index).and_then(|id| self.get(*id)).map(|e| e.text.to_string()).unwrap_or_default();
        let btn = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .h(px(28.))
                .min_w(px(28.))
                .px(px(8.))
                .rounded(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(13.))
                .hover(|d| d.bg(color(0xf1f0ff)))
                .child(label)
        };
        let i = p.index as isize;
        Some(
            div().absolute().bottom(px(14.)).left_0().right_0().flex().justify_center().child(
                island()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .opacity(0.92)
                    .child(btn("pr-prev", "‹").on_click(cx.listener(move |this, _, _, cx| {
                        this.go_to_slide(i - 1, true, cx);
                        cx.notify();
                    })))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(color(MUTED))
                            .px(px(6.))
                            .max_w(px(320.))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(if name.is_empty() {
                                format!("{} / {}", p.index + 1, p.frames.len())
                            } else {
                                format!("{} / {} · {name}", p.index + 1, p.frames.len())
                            }),
                    )
                    .child(btn("pr-next", "›").on_click(cx.listener(move |this, _, _, cx| {
                        this.go_to_slide(i + 1, true, cx);
                        cx.notify();
                    })))
                    .child(btn("pr-exit", "Exit (Esc)").on_click(cx.listener(|this, _, _, cx| {
                        this.stop_presenting();
                        cx.notify();
                    }))),
            ),
        )
    }

    fn templates_menu(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if self.menu != Some(Menu::Templates) {
            return None;
        }
        let label = |s: &'static str| div().text_size(px(11.)).text_color(color(MUTED)).child(s);
        let mut builtin = div().flex().flex_wrap().gap(px(6.));
        for (i, t) in TEMPLATES.iter().enumerate() {
            builtin = builtin.child(
                div()
                    .id(SharedString::from(format!("tpl-{i}")))
                    .w(px(152.))
                    .p(px(8.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(color(ISLAND_BORDER))
                    .cursor_pointer()
                    .hover(|d| d.bg(color(0xf1f0ff)))
                    .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(t.name))
                    .child(div().text_size(px(11.)).text_color(color(MUTED)).child(t.description))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.new_board_from(&TEMPLATES[i]);
                        cx.notify();
                    })),
            );
        }
        let mut mine = div().flex().flex_wrap().gap(px(6.));
        for i in 0..self.templates.len() {
            mine = mine.child(self.user_template_card(i, cx));
        }
        let save = option_button("tpl-save", false)
            .px(px(8.))
            .child("+ Save this board as a template")
            .on_click(cx.listener(|this, _, _, cx| {
                this.save_board_as_template(cx);
                cx.notify();
            }));
        Some(
            island()
                .id("templates-menu")
                .w(px(500.))
                .max_h(px((self.viewport.y - 140.0).max(200.0)))
                .overflow_y_scroll()
                .p(px(10.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(label("New board from a template"))
                .child(builtin)
                .child(div().flex().items_center().justify_between().pt(px(4.)).child(label("My templates")).child(save))
                .child(if self.templates.is_empty() {
                    label("Save any board as a template to reuse it. Share it as a link or a .template.json file.")
                } else {
                    label("Click to use · double-click a name to rename · share with the link or file buttons")
                })
                .child(mine),
        )
    }

    fn user_template_card(&self, i: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let t = &self.templates[i];
        let thumb_els = t.board.elements.clone();
        let confirming = self.confirm_template_delete == Some(i);
        let action = |id: String, ic: Icon| {
            div()
                .id(SharedString::from(id))
                .size(px(22.))
                .rounded(px(5.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|d| d.bg(color(0xd9d6ff)))
                .child(icon(ic, MUTED, 13.))
        };
        let delete = div()
            .id(SharedString::from(format!("utpl-del-{i}")))
            .h(px(22.))
            .min_w(px(22.))
            .px(px(if confirming { 6. } else { 0. }))
            .rounded(px(5.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_size(px(11.))
            .when(confirming, |d| d.bg(color(0xffe3e3)).text_color(color(0xc92a2a)).child("Delete?"))
            .when(!confirming, |d| d.hover(|d| d.bg(color(0xffe3e3))).child(icon(Icon::Close, MUTED, 13.)))
            .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
                if this.confirm_template_delete == Some(i) {
                    this.confirm_template_delete = None;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.delete_user_template(i, cx);
                cx.notify();
            }));
        div()
            .w(px(152.))
            .p(px(6.))
            .rounded(px(8.))
            .border_1()
            .border_color(color(ISLAND_BORDER))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .id(SharedString::from(format!("utpl-{i}")))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|d| d.bg(color(0xf1f0ff)))
                    .child(canvas(|_, _, _| {}, move |b, _, window, cx| paint::paint_thumbnail(&thumb_els, b, window, cx)).w(px(138.)).h(px(72.)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.use_user_template(i);
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id(SharedString::from(format!("utpl-name-{i}")))
                    .cursor_text()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &gpui::MouseDownEvent, window, cx| {
                            if ev.click_count >= 2 {
                                this.start_editing(Target::TemplateName(i), false);
                                window.focus(&this.focus, cx);
                                cx.notify();
                            }
                        }),
                    )
                    .child(self.name_label(Target::TemplateName(i), &t.name)),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(2.))
                    .child(action(format!("utpl-link-{i}"), Icon::Link).tooltip(tip("Copy shareable link")).on_click(cx.listener(move |this, _, _, cx| {
                        this.copy_template_link(i, cx);
                        cx.notify();
                    })))
                    .child(action(format!("utpl-file-{i}"), Icon::Download).tooltip(tip("Download template file")).on_click(cx.listener(move |this, _, _, cx| {
                        this.export_user_template(i, cx);
                        cx.notify();
                    })))
                    .child(delete),
            )
    }

    pub(crate) fn incoming_dialog(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let (kicker, name, board, outcome, accept) = match self.incoming.as_ref()? {
            Incoming::Template(t) => (
                "Someone shared a template with you",
                t.name.clone(),
                &t.board,
                "it will be added to My templates and opened as a new board.",
                "Use this template",
            ),
            Incoming::Board(b) => (
                "Someone shared a board with you",
                b.name.clone(),
                b,
                "it opens as a new board here; your changes stay with you.",
                "Open board",
            ),
        };
        let thumb_els = board.elements.clone();
        let count = board.elements.len();
        let button = |id: &'static str, primary: bool| {
            div()
                .id(id)
                .h(px(32.))
                .px(px(14.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(px(13.))
                .when(primary, |d| d.bg(paint::color(ACCENT)).text_color(gpui::white()))
                .when(!primary, |d| d.border_1().border_color(color(ISLAND_BORDER)).text_color(color(TEXT)).hover(|d| d.bg(color(0xf1f0ff))))
        };
        Some(
            div()
                .id("incoming-template")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::hsla(0., 0., 0., 0.3))
                .occlude()
                .child(
                    island()
                        .w(px(420.))
                        .max_w(px((self.viewport.x - 32.0).max(200.0)))
                        .p(px(16.))
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(div().text_size(px(11.)).text_color(color(MUTED)).child(kicker))
                        .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child(name))
                        .child(
                            div()
                                .rounded(px(8.))
                                .border_1()
                                .border_color(color(ISLAND_BORDER))
                                .p(px(6.))
                                .child(canvas(|_, _, _| {}, move |b, _, window, cx| paint::paint_thumbnail(&thumb_els, b, window, cx)).w_full().h(px(190.))),
                        )
                        .child(div().text_size(px(12.)).text_color(color(MUTED)).child(format!("{} · {outcome}", element_count(count))))
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.))
                                .child(button("incoming-cancel", false).child("Cancel").on_click(cx.listener(|this, _, _, cx| {
                                    this.incoming = None;
                                    cx.notify();
                                })))
                                .child(button("incoming-use", true).child(accept).on_click(cx.listener(|this, _, _, cx| {
                                    this.accept_incoming(cx);
                                    cx.notify();
                                }))),
                        ),
                ),
        )
    }

    pub(crate) fn bottom_left(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
        let previewing = self.preview.is_some();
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
                            .opacity(if previewing || doc.undo.is_empty() { 0.4 } else { 1.0 })
                            .child(icon(Icon::Undo, TEXT, 18.))
                            .tooltip(tip("Undo (⌘Z)"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.preview.is_some() {
                                    return;
                                }
                                this.undo();
                                cx.notify();
                            })),
                    )
                    .child(
                        btn("redo")
                            .opacity(if previewing || doc.redo.is_empty() { 0.4 } else { 1.0 })
                            .child(icon(Icon::Redo, TEXT, 18.))
                            .tooltip(tip("Redo (⌘⇧Z)"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.preview.is_some() {
                                    return;
                                }
                                this.redo();
                                cx.notify();
                            })),
                    ),
            )
    }

    pub(crate) fn board_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = island()
            .id("board-tabs")
            .flex()
            .items_center()
            .gap(px(2.))
            .max_w(px((self.viewport.x - 640.0).max(160.0)))
            .overflow_x_scroll();
        let many = self.boards.len() > 1;
        for (i, b) in self.boards.iter().enumerate() {
            let active = i == self.active;
            let confirming = self.confirm_close == Some(i);
            let mut tab = div()
                .id(SharedString::from(format!("board-{i}")))
                .flex_none()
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
                        if ev.click_count >= 2 && this.preview.is_none() {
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
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                            if this.confirm_close.take().is_some() {
                                cx.notify();
                            }
                        }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.close_board(i, cx);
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
                .flex_none()
                .size(px(30.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|d| d.bg(color(0xf1f0ff)))
                .when(self.menu == Some(Menu::Templates), |d| d.bg(color(ACCENT_LIGHT)))
                .child(icon(Icon::Plus, TEXT, 16.))
                .tooltip(tip("New board"))
                .on_click(cx.listener(|this, _, _, cx| {
                    if this.menu == Some(Menu::Templates) {
                        this.close_menu();
                    } else {
                        this.menu = Some(Menu::Templates);
                    }
                    cx.notify();
                })),
        );
        div()
            .absolute()
            .bottom(px(16.))
            .right(px(16.))
            .flex()
            .flex_col()
            .items_end()
            .gap(px(8.))
            .on_mouse_down_out(Self::close_menu_on_outside_click(Menu::Templates, cx))
            .children(self.templates_menu(cx))
            .child(div().flex().items_center().gap(px(12.)).child(self.status(cx)).child(row))
    }

    pub(crate) fn file_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.menu == Some(Menu::File);
        let what = if self.selected.is_empty() { "board" } else { "selection" };
        let mut wrap = div()
            .absolute()
            .top(px(16.))
            .left(px(16.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .on_mouse_down_out(Self::close_menu_on_outside_click(Menu::File, cx))
            .child(
            island().child(
                option_button("menu", open)
                    .size(px(32.))
                    .child(icon(Icon::Menu, TEXT, 18.))
                    .tooltip(tip("Menu"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.menu = if this.menu == Some(Menu::File) { None } else { Some(Menu::File) };
                        cx.notify();
                    })),
            ),
        );
        if open {
            let item = |id: &'static str, label: String, keys: &'static str| {
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_size(px(13.))
                    .hover(|d| d.bg(color(0xf1f0ff)))
                    .child(label)
                    .child(div().text_size(px(11.)).text_color(color(MUTED)).child(keys))
            };
            let sep = || div().h(px(1.)).my(px(3.)).bg(color(ISLAND_BORDER));
            wrap = wrap.child(
                island()
                    .w(px(250.))
                    .p(px(6.))
                    .flex()
                    .flex_col()
                    .child(item("file-open", "Open board or template…".into(), "⌘O").on_click(cx.listener(|this, _, _, cx| {
                        this.menu = None;
                        this.open_board_file(cx);
                        cx.notify();
                    })))
                    .child(item("file-save", "Save board to file".into(), "⌘S").on_click(cx.listener(|this, _, _, cx| {
                        this.menu = None;
                        this.end_preview();
                        this.save_board_file(cx);
                        cx.notify();
                    })))
                    .when(web::can_save_in_place(), |menu| {
                        menu.child(item("file-save-as", "Save board as…".into(), "⌥⌘S").on_click(cx.listener(|this, _, _, cx| {
                            this.menu = None;
                            this.end_preview();
                            this.save_board_file_as(cx);
                            cx.notify();
                        })))
                    })
                    .child(item("file-backup", "Backup all boards".into(), "⌘⇧S").on_click(cx.listener(|this, _, _, cx| {
                        this.menu = None;
                        this.end_preview();
                        this.backup_all(cx);
                        cx.notify();
                    })))
                    .child(item("file-link", "Copy link to board".into(), "").on_click(cx.listener(|this, _, _, cx| {
                        this.menu = None;
                        this.copy_board_link(cx);
                        cx.notify();
                    })))
                    .child(item("file-template", "Save board as template".into(), "").on_click(cx.listener(|this, _, _, cx| {
                        this.menu = None;
                        this.save_board_as_template(cx);
                        cx.notify();
                    })))
                    .child(sep())
                    .child(item("file-image", "Insert image…".into(), "I").on_click(cx.listener(|this, _, _, cx| {
                        this.menu = None;
                        if this.preview.is_none() {
                            this.set_tool(Tool::Image, cx);
                        }
                        cx.notify();
                    })))
                    .child(item("export-png", format!("Export {what} as PNG"), "⌘⇧E").on_click(cx.listener(|this, _, window, cx| {
                        this.menu = None;
                        this.export_image(true, window, cx);
                        cx.notify();
                    })))
                    .child(item("export-svg", format!("Export {what} as SVG"), "").on_click(cx.listener(|this, _, window, cx| {
                        this.menu = None;
                        this.export_image(false, window, cx);
                        cx.notify();
                    })))
                    .child(sep())
                    .child(item("present-menu", "Present frames".into(), "F5").on_click(cx.listener(|this, _, _, cx| {
                        this.menu = None;
                        this.start_presenting(cx);
                        cx.notify();
                    })))
                    .child(item("dark-menu", if self.dark { "Light mode".into() } else { "Dark mode".into() }, "⌥⇧D").on_click(cx.listener(|this, _, _, cx| {
                        this.menu = None;
                        this.set_dark(!this.dark);
                        cx.notify();
                    })))
                    .when(cfg!(target_family = "wasm"), |menu| {
                        menu.child(item("get-mac-app", "Get Sketcha for Mac".into(), "").on_click(cx.listener(|this, _, _, cx| {
                            this.menu = None;
                            cx.open_url(RELEASES_URL);
                            cx.notify();
                        })))
                    })
                    .child(sep())
                    .child(self.panel_mode_picker(cx)),
            );
        }
        wrap
    }

    fn panel_mode_picker(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(4.))
            .pb(px(2.))
            .child(div().px(px(6.)).py(px(4.)).text_size(px(11.)).text_color(color(MUTED)).child("Style panel"));
        for mode in PanelMode::ALL {
            list = list.child(
                option_button(format!("panel-mode-{}", mode.code()), self.panel_mode == mode)
                    .justify_start()
                    .px(px(10.))
                    .child(mode.label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_panel_mode(mode);
                        cx.notify();
                    })),
            );
        }
        list
    }

    pub(crate) fn toast_view(&self) -> Option<impl IntoElement> {
        let msg = self.toast.clone()?;
        Some(
            div().absolute().bottom(px(64.)).left_0().right_0().flex().justify_center().child(
                div()
                    .px(px(14.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .bg(color(0x2b2b33))
                    .text_color(paint::color(0xffffff))
                    .text_size(px(13.))
                    .shadow_md()
                    .child(msg),
            ),
        )
    }

    pub(crate) fn status(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let n = self.doc().elements.len();
        let saved_here = format!("Saved {}", web::STORAGE_PLACE);
        let saved = if !self.loaded {
            "Loading…"
        } else if !self.saved_ok {
            "NOT SAVED — use Backup all"
        } else if self.dirty {
            "Saving…"
        } else {
            saved_here.as_str()
        };
        div()
            .flex()
            .flex_col()
            .items_end()
            .gap(px(2.))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(color(if self.saved_ok { MUTED } else { 0xe03131 }))
                    .child(format!("{} · {saved}", element_count(n))),
            )
            .when_some(self.backup_reminder(), |row, reminder| {
                row.child(
                    div()
                        .id("backup-reminder")
                        .text_size(px(11.))
                        .text_color(color(crate::app::ACCENT))
                        .cursor_pointer()
                        .hover(|d| d.underline())
                        .child(format!("{reminder} — Back up"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.backup_all(cx);
                            cx.notify();
                        })),
                )
            })
    }
}
