use super::*;

impl Whiteboard {
    pub(crate) fn layers_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let doc = self.doc();
        let small = |id: String, ic: Icon, label: &'static str| {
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
                .tooltip(tip(label))
        };
        let mut counts: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
        for e in &doc.elements {
            *counts.entry(e.layer).or_default() += 1;
        }
        let mut list = div().flex().flex_col().gap(px(2.));
        for layer in doc.layers.iter().rev() {
            let id = layer.id;
            let active = doc.active_layer == id;
            let count = counts.get(&id).copied().unwrap_or(0);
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
                    .child(small(format!("eye-{id}"), Icon::Eye(layer.visible), if layer.visible { "Hide layer" } else { "Show layer" }).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.layer_toggle(id, false);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ))
                    .child(small(format!("lock-{id}"), Icon::Lock(layer.locked), if layer.locked { "Unlock layer" } else { "Lock layer" }).on_mouse_down(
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
        let active_index = doc.layer_index(doc.active_layer);
        let footer = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .pt(px(6.))
            .border_t_1()
            .border_color(color(ISLAND_BORDER))
            .child(small("layer-add".into(), Icon::Plus, "Add layer").on_click(cx.listener(|this, _, _, cx| {
                this.add_layer();
                cx.notify();
            })))
            .when(active_index + 1 < doc.layers.len(), |d| {
                d.child(small("layer-up".into(), Icon::Up, "Move layer up").on_click(cx.listener(|this, _, _, cx| {
                    this.move_layer(true);
                    cx.notify();
                })))
            })
            .when(active_index > 0, |d| {
                d.child(small("layer-down".into(), Icon::Down, "Move layer down").on_click(cx.listener(|this, _, _, cx| {
                    this.move_layer(false);
                    cx.notify();
                })))
            })
            .when(doc.layers.len() > 1, |d| {
                d.child(small("layer-del".into(), Icon::Close, "Delete layer").on_click(cx.listener(|this, _, _, cx| {
                    this.delete_layer();
                    cx.notify();
                })))
            })
            .child(div().flex_1())
            .when(self.active_layer_editable() && doc.elements.iter().any(|e| self.selected.contains(&e.id) && e.layer != doc.active_layer), |d| {
                d.child(option_button("layer-move", false).px(px(6.)).text_size(px(11.)).child("Move selection here").on_click(
                    cx.listener(|this, _, _, cx| {
                        this.selection_to_active_layer();
                        cx.notify();
                    }),
                ))
            });
        island()
            .id("layers")
            .absolute()
            .top(px(64.))
            .right(px(16.))
            .w(px(230.))
            .max_h(px((self.viewport.y - 150.0).max(200.0)))
            .overflow_y_scroll()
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

    pub(crate) fn side_panel(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        Some(match self.side? {
            Side::Layers => self.layers_panel(cx).into_any_element(),
            Side::Library => self.library_panel(cx).into_any_element(),
            Side::History => self.history_panel(cx).into_any_element(),
        })
    }

    pub(crate) fn panel_shell(&self, id: &'static str, title: &'static str) -> gpui::Stateful<gpui::Div> {
        island()
            .id(id)
            .absolute()
            .top(px(64.))
            .right(px(16.))
            .w(px(250.))
            .max_h(px((self.viewport.y - 150.0).max(200.0)))
            .overflow_y_scroll()
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().text_size(px(11.)).text_color(color(MUTED)).px(px(4.)).child(title))
    }

    pub(crate) fn library_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let card = |id: String, name: String, els: Vec<Element>| {
            let thumb_els = els.clone();
            div()
                .id(SharedString::from(id))
                .w(px(112.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .p(px(4.))
                .rounded(px(8.))
                .border_1()
                .border_color(color(ISLAND_BORDER))
                .cursor_pointer()
                .hover(|d| d.bg(color(0xf1f0ff)))
                .child(
                    canvas(|_, _, _| {}, move |b, _, window, cx| paint::paint_thumbnail(&thumb_els, b, window, cx))
                        .w(px(102.))
                        .h(px(64.)),
                )
                .child(div().text_size(px(11.)).text_color(color(TEXT)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(name))
        };
        let mut grid = div().flex().flex_wrap().gap(px(6.));
        for (i, item) in self.library.iter().enumerate() {
            let els = item.elements.clone();
            grid = grid.child(
                card(format!("lib-{i}"), item.name.clone(), item.elements.clone())
                    .relative()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.insert_elements(els.clone());
                        cx.notify();
                    }))
                    .child(
                        div()
                            .id(SharedString::from(format!("lib-del-{i}")))
                            .absolute()
                            .top(px(2.))
                            .right(px(2.))
                            .size(px(18.))
                            .rounded(px(4.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|d| d.bg(color(0xffe3e3)))
                            .child(icon(Icon::Close, MUTED, 11.))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_from_library(i, cx);
                                cx.stop_propagation();
                                cx.notify();
                            })),
                    ),
            );
        }
        let mut builtin = div().flex().flex_wrap().gap(px(6.));
        for (i, (name, els)) in self.builtin_library.iter().enumerate() {
            let e2 = els.clone();
            builtin = builtin.child(card(format!("blib-{i}"), name.to_string(), els.clone()).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.insert_elements(e2.clone());
                    cx.notify();
                },
            )));
        }
        let has_sel = !self.selected.is_empty();
        self.panel_shell("library", "Library · click an item to insert it")
            .child(
                option_button("lib-add", false)
                    .px(px(8.))
                    .opacity(if has_sel { 1.0 } else { 0.5 })
                    .child("+ Add selection to library")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.add_to_library(cx);
                        cx.notify();
                    })),
            )
            .when(self.library.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(11.))
                        .text_color(color(MUTED))
                        .px(px(4.))
                        .child("Your items appear here. Select shapes and add them to reuse later."),
                )
            })
            .child(grid)
            .child(div().text_size(px(11.)).text_color(color(MUTED)).px(px(4.)).pt(px(4.)).child("Built-in"))
            .child(builtin)
    }

    pub(crate) fn history_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = div().flex().flex_col().gap(px(2.));
        let previewing = self.preview.as_ref().map(|p| p.index);
        for (i, v) in self.history.iter().enumerate().rev() {
            let v: &Version = v;
            let active = previewing == Some(i);
            let label = v.name.clone().unwrap_or_else(|| "Autosave".to_string());
            list = list.child(
                div()
                    .id(SharedString::from(format!("ver-{i}")))
                    .flex()
                    .flex_col()
                    .px(px(8.))
                    .py(px(5.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .when(active, |d| d.bg(color(ACCENT_LIGHT)))
                    .when(!active, |d| d.hover(|d| d.bg(color(0xf6f6f9))))
                    .child(div().text_size(px(13.)).child(web::format_time(v.at)))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(color(MUTED))
                            .child(format!("{label} · {}", element_count(v.elements.len()))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.preview_version(i);
                        cx.notify();
                    })),
            );
        }
        let empty = self.history.is_empty();
        self.panel_shell("history", "Version history · click to preview")
            .child(option_button("ver-save", false).px(px(8.)).child("Save a version now").on_click(cx.listener(
                |this, _, _, cx| {
                    this.end_preview();
                    this.record_version(this.active, Some("Saved version".into()), cx);
                    this.show_toast("Version saved", cx);
                },
            )))
            .when(empty, |d| {
                d.child(div().text_size(px(11.)).text_color(color(MUTED)).px(px(4.)).child(if self.history_loading {
                    "Loading…"
                } else {
                    "No versions yet. While you edit, a version is kept every couple of minutes."
                }))
            })
            .child(list)
    }
}
