use super::*;

impl Whiteboard {
    pub(crate) fn handle_inbox(&mut self, msgs: Vec<Inbox>, cx: &mut Context<Self>) {
        for m in msgs {
            match m {
                Inbox::Pinch { phase: 0, .. } if !self.touch_follows_pointer() => {}
                Inbox::Pinch { phase: 0, dist, x, y } => {
                    self.cancel_drag();
                    self.discard_touch_creation();
                    self.pinching = true;
                    self.touch_blocked = true;
                    self.pinch_last = (dist, v2(x, y));
                }
                Inbox::Pinch { phase: 1, dist, x, y } if self.pinching && self.present.is_none() => {
                    let (d0, c0) = self.pinch_last;
                    let c = v2(x, y);
                    if d0 > 1.0 && dist > 1.0 {
                        self.zoom_at(c, dist / d0);
                    }
                    let mut v = self.view();
                    v.pan = v.pan + (c - c0) * (1.0 / v.zoom);
                    self.set_view(v);
                    self.pinch_last = (dist, c);
                }
                Inbox::Pinch { phase: 2, .. } => self.pinching = false,
                Inbox::Pinch { .. } => {}
                Inbox::Image { key, x, y } => {
                    self.settle_drag(cx);
                    if let Some(d) = web::take_decoded(key) {
                        let at = (x.is_finite() && y.is_finite()).then_some(v2(x, y));
                        self.add_image(d, at, cx);
                    }
                }
                Inbox::Error(e) => self.show_toast(e, cx),
                Inbox::TemplateLink(payload) => self.receive_template_link(&payload, cx),
                Inbox::BoardLink(payload) => self.receive_board_link(&payload, cx),
                Inbox::Board(text) => {
                    self.settle_drag(cx);
                    self.import_opened_file(&text, cx);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn settle_drag(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.drag, Drag::None | Drag::Panning { .. }) {
            self.on_mouse_up(cx);
        }
    }

    pub(crate) fn cancel_drag(&mut self) {
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Creating { id } => {
                self.doc_mut().elements.retain(|e| e.id != id);
                self.selected.clear();
                self.pending = None;
            }
            Drag::Moving { .. } | Drag::Resizing { .. } | Drag::Erasing { .. } => {
                if let Some(s) = self.pending.take() {
                    let d = self.doc_mut();
                    d.elements = s.elements;
                    d.layers = s.layers;
                }
                self.erasing.clear();
            }
            _ => {}
        }
        self.guides.clear();
        self.bind_hover = None;
    }

    fn discard_touch_creation(&mut self) {
        let Some(tool) = self.touch_created.take() else { return };
        let Some(ed) = self.editing.as_ref().filter(|ed| ed.is_new) else { return };
        match ed.target {
            Target::Text(id) if self.get(id).is_some_and(|e| e.text.is_blank()) => self.finish_editing(),
            Target::Cell(id, ..) => {
                let blank = self.get(id).and_then(|e| e.table.as_ref()).is_some_and(|t| t.cells.iter().flatten().all(|c| c.is_blank()));
                let created_last = self.doc().undo.last().is_some_and(|s| !s.elements.iter().any(|e| e.id == id));
                if !blank || !created_last {
                    return;
                }
                self.editing = None;
                if let Some(prev) = self.doc_mut().undo.pop() {
                    self.restore(prev);
                }
            }
            _ => return,
        }
        self.tool = tool;
    }

    fn touch_follows_pointer(&self) -> bool {
        !web::pen_active() || matches!(self.drag, Drag::None | Drag::Panning { .. } | Drag::TextSelect)
    }

    pub fn on_touch_drag(&mut self, ev: &TouchDragEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev.phase {
            TouchPhase::Started => {
                self.touch_created = None;
                self.touch_blocked = self.pinching;
                if self.touch_blocked {
                    return;
                }
                let pos = ev.start_position;
                let s = pv(pos);
                let pen = web::pen_active();
                if pen && !matches!(self.drag, Drag::None) {
                    self.touch_blocked = true;
                    return;
                }
                let pans = pen || self.tool == Tool::Hand || self.preview.is_some();
                if self.present.is_none() && pans && !self.inside_edit(self.view().to_world(s)) {
                    self.finish_editing();
                    self.drag = Drag::Panning { last: s };
                    cx.notify();
                    return;
                }
                let now = web::now_ms();
                let (last_ms, last_pos, last_count) = self.last_tap;
                let click_count = if now - last_ms < 350.0 && (s - last_pos).len() < 24.0 { last_count + 1 } else { 1 };
                self.last_tap = (now, s, click_count);
                let ev = MouseDownEvent {
                    button: MouseButton::Left,
                    position: pos,
                    modifiers: Modifiers::default(),
                    click_count,
                    first_mouse: false,
                };
                let tool = self.tool;
                let editing_before = self.editing.as_ref().map(|ed| ed.target);
                self.on_mouse_down(&ev, window, cx);
                if !self.touch_follows_pointer() {
                    self.cancel_drag();
                }
                let created = self.editing.as_ref().is_some_and(|ed| ed.is_new && Some(ed.target) != editing_before);
                self.touch_created = created.then_some(tool);
            }
            TouchPhase::Moved => {
                if self.touch_blocked || !self.touch_follows_pointer() {
                    return;
                }
                let ev = MouseMoveEvent { position: ev.position, pressed_button: Some(MouseButton::Left), modifiers: Modifiers::default() };
                self.on_mouse_move(&ev, window, cx);
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                if std::mem::take(&mut self.touch_blocked) || !self.touch_follows_pointer() {
                    return;
                }
                self.on_mouse_up(cx);
            }
        }
    }
}
