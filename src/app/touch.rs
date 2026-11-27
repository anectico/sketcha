use super::*;

impl Whiteboard {
    pub(crate) fn handle_inbox(&mut self, msgs: Vec<Inbox>, cx: &mut Context<Self>) {
        for m in msgs {
            match m {
                Inbox::Pinch { phase: 0, dist, x, y } => {
                    if self.present.is_some() || self.preview.is_some() {
                        self.pinching = true;
                    } else {
                        self.cancel_drag();
                        self.pinching = true;
                    }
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
                    if let Some(d) = web::take_decoded(key) {
                        let at = (x.is_finite() && y.is_finite()).then_some(v2(x, y));
                        self.add_image(d, at, cx);
                    }
                }
                Inbox::Error(e) => self.show_toast(e, cx),
            }
        }
        cx.notify();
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

    pub fn on_touch_drag(&mut self, ev: &TouchDragEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev.phase {
            TouchPhase::Started => {
                self.touch_blocked = self.pinching;
                if self.touch_blocked {
                    return;
                }
                let pos = ev.start_position;
                let s = pv(pos);
                if self.present.is_none()
                    && self.editing.is_none()
                    && (web::pen_active() || self.tool == Tool::Hand || self.preview.is_some())
                {
                    self.finish_editing();
                    self.drag = Drag::Panning { last: s };
                    cx.notify();
                    return;
                }
                let now = web::now_ms();
                let click_count = if now - self.last_tap.0 < 350.0 && (s - self.last_tap.1).len() < 24.0 { 2 } else { 1 };
                self.last_tap = (now, s);
                let ev = MouseDownEvent {
                    button: MouseButton::Left,
                    position: pos,
                    modifiers: Modifiers::default(),
                    click_count,
                    first_mouse: false,
                };
                self.on_mouse_down(&ev, window, cx);
            }
            TouchPhase::Moved => {
                if self.touch_blocked {
                    return;
                }
                let ev = MouseMoveEvent { position: ev.position, pressed_button: Some(MouseButton::Left), modifiers: Modifiers::default() };
                self.on_mouse_move(&ev, window, cx);
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                if std::mem::take(&mut self.touch_blocked) {
                    return;
                }
                self.on_mouse_up(cx);
            }
        }
    }
}
