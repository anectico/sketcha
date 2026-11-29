use super::*;

impl Whiteboard {
    pub fn on_mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.confirm_close = None;
        self.menu = None;
        let s = pv(ev.position);
        let w = self.view().to_world(s);
        self.cursor = s;
        if !matches!(self.drag, Drag::None) {
            self.on_mouse_up(cx);
        }

        if let Some(p) = &self.present {
            if ev.button == MouseButton::Left {
                let back = s.x < self.viewport.x * 0.25;
                let i = p.index as isize + if back { -1 } else { 1 };
                self.go_to_slide(i, true, cx);
            }
            return;
        }
        if self.preview.is_some() {
            self.drag = Drag::Panning { last: s };
            cx.notify();
            return;
        }

        if ev.button == MouseButton::Left && self.inside_edit(w) {
            if let Some(c) = self.caret_at_point(w, window) {
                let t = self.edit_text().cloned().unwrap_or_default();
                let ed = self.editing.as_mut().unwrap();
                match ev.click_count {
                    2 => {
                        let r = t.word_at(c);
                        (ed.anchor, ed.caret) = (r.start, r.end);
                    }
                    n if n >= 3 => {
                        let (l, _) = t.line_col(c);
                        let r = &t.lines()[l];
                        (ed.anchor, ed.caret) = (r.start, r.end);
                    }
                    _ => {
                        ed.caret = c;
                        if !ev.modifiers.shift {
                            ed.anchor = c;
                        }
                        self.drag = Drag::TextSelect;
                    }
                }
                ed.typing = None;
                cx.notify();
                return;
            }
        }
        let was_editing = self.editing.is_some();
        self.finish_editing();

        if ev.button == MouseButton::Middle || self.space_down || self.tool == Tool::Hand {
            self.drag = Drag::Panning { last: s };
            cx.notify();
            return;
        }
        if ev.button != MouseButton::Left {
            return;
        }
        if !matches!(self.tool, Tool::Select | Tool::Eraser) && !self.active_layer_editable() {
            self.show_toast("The active layer is hidden or locked", cx);
            return;
        }

        match self.tool {
            Tool::Hand => {}
            Tool::Select => self.select_down(ev, w, was_editing, window),
            Tool::Eraser => {
                self.begin();
                self.erasing.clear();
                let changed = self.erase_at(w);
                self.drag = Drag::Erasing { changed };
            }
            Tool::Text => self.start_text(w, false),
            Tool::Code => self.start_text(w, true),
            Tool::Math => self.start_block(w, Shape::Math),
            Tool::Table => {
                let fs = self.style.font_size.min(18.0);
                let id = self.create_table(w, Table::new(3, 3, fs));
                self.tool = Tool::Select;
                self.start_editing(Target::Cell(id, 0, 0), true);
            }
            tool => {
                let Some(shape) = tool.shape() else { return };
                self.begin();
                let pts = if shape == Shape::Pencil { vec![w] } else { vec![w, w] };
                let mut style = self.style;
                if tool == Tool::Highlighter {
                    style.width = 14.0;
                    style.opacity = 0.45;
                    style.roughness = 0.0;
                } else {
                    style.opacity = 1.0;
                }
                let snapped = if shape == Shape::Pencil { w } else { self.snap_point(w, 0, ev.modifiers.alt) };
                let pts = pts.into_iter().map(|_| snapped).collect();
                if shape == Shape::Frame {
                    style.fill = None;
                }
                let id = self.add(shape, pts, style);
                if shape.is_linear() {
                    let b = self.bind_target(w, id);
                    self.get_mut(id).unwrap().start_bind = b;
                }
                if shape == Shape::Frame {
                    let n = self.doc().elements.iter().filter(|e| e.shape == Shape::Frame).count();
                    self.get_mut(id).unwrap().text = RichText::from(format!("Frame {n}").as_str());
                }
                if tool == Tool::Pencil {
                    if let Some(p) = web::pen_pressure() {
                        self.get_mut(id).unwrap().pressures = vec![p];
                    }
                }
                self.selected = vec![id];
                self.drag = Drag::Creating { id };
            }
        }
        cx.notify();
    }

    pub(crate) fn select_down(&mut self, ev: &MouseDownEvent, w: V2, was_editing: bool, window: &mut Window) {
        if let Some((id, corner)) = self.handle_at(w) {
            let original = self.get(id).unwrap().clone();
            self.begin();
            if original.shape.is_linear() {
                let el = self.get_mut(id).unwrap();
                el.start_bind = None;
                el.end_bind = None;
            }
            self.drag = Drag::Resizing { id, corner, original };
            return;
        }
        if let Some(id) = self.hit_test(w) {
            let el = self.get(id).unwrap();
            let shape = el.shape;
            if ev.click_count >= 2 {
                match shape {
                    Shape::Text | Shape::Code | Shape::Math => {
                        self.start_editing(Target::Text(id), false);
                        if let Some(c) = self.caret_at_point(w, window) {
                            let ed = self.editing.as_mut().unwrap();
                            (ed.caret, ed.anchor) = (c, c);
                        }
                        return;
                    }
                    Shape::Table => {
                        let local = w - el.points[0];
                        if let Some((r, c)) = el.table.as_ref().unwrap().cell_at(local) {
                            self.start_editing(Target::Cell(id, r, c), false);
                            if let Some(ci) = self.caret_at_point(w, window) {
                                let ed = self.editing.as_mut().unwrap();
                                (ed.caret, ed.anchor) = (ci, ci);
                            }
                        }
                        return;
                    }
                    Shape::Frame => {
                        self.start_editing(Target::Text(id), false);
                        return;
                    }
                    s if s.is_box() && self.active_layer_editable() => {
                        self.start_text(el.bounds().center() - v2(el.style.font_size, 0.), false);
                        return;
                    }
                    _ => {}
                }
            }
            let group = el.group;
            let doc = self.doc();
            let members: Vec<u64> = match group {
                Some(g) => doc.elements.iter().filter(|e| e.group == Some(g) && doc.is_editable(e)).map(|e| e.id).collect(),
                None => vec![id],
            };
            if ev.modifiers.shift {
                if self.selected.contains(&id) {
                    self.selected.retain(|s| !members.contains(s));
                } else {
                    for m in members {
                        if !self.selected.contains(&m) {
                            self.selected.push(m);
                        }
                    }
                }
            } else if !self.selected.contains(&id) {
                self.selected = members;
                self.expand_groups();
            }
            if self.selected.contains(&id) {
                self.begin();
                let sel = self.selected.clone();
                let mut moving = sel.clone();
                moving.extend(self.carried_by(&sel, &HashSet::new()));
                for el in self.doc_mut().elements.iter_mut().filter(|e| sel.contains(&e.id)) {
                    if el.start_bind.is_some_and(|b| !moving.contains(&b)) {
                        el.start_bind = None;
                    }
                    if el.end_bind.is_some_and(|b| !moving.contains(&b)) {
                        el.end_bind = None;
                    }
                }
                let originals: Vec<(u64, Vec<V2>)> = self
                    .doc()
                    .elements
                    .iter()
                    .filter(|e| moving.contains(&e.id))
                    .map(|e| (e.id, e.points.clone()))
                    .collect();
                let bounds = self
                    .doc()
                    .elements
                    .iter()
                    .filter(|e| sel.contains(&e.id))
                    .map(|e| e.bounds())
                    .reduce(|a, b| a.union(&b))
                    .unwrap_or(Rect { min: w, max: w });
                self.drag = Drag::Moving { start: w, originals, bounds };
            }
        } else if ev.click_count >= 2 && !was_editing && self.active_layer_editable() {
            self.start_text(w, false);
        } else {
            if !ev.modifiers.shift {
                self.selected.clear();
            }
            self.marquee_base = self.selected.clone();
            self.drag = Drag::Marquee { start: w, current: w };
        }
    }

    pub(crate) fn erase_at(&mut self, w: V2) -> bool {
        let tol = 9.0 / self.view().zoom;
        let partial = self.eraser_partial;
        let mut changed = false;
        let mut replacements: Vec<(u64, Vec<Element>)> = Vec::new();
        let doc = self.doc();
        let hits: Vec<u64> = doc
            .elements
            .iter()
            .filter(|e| doc.is_editable(e) && e.hit(w, tol))
            .map(|e| e.id)
            .collect();
        for id in hits {
            let el = self.get(id).unwrap().clone();
            if partial && el.shape == Shape::Pencil {
                let step = tol * 0.5;
                let has_p = !el.pressures.is_empty();
                let pr = |i: usize| el.pressures.get(i).copied().unwrap_or(0.5);
                let mut dense = vec![(el.points[0], pr(0))];
                for (k, w2) in el.points.windows(2).enumerate() {
                    let n = ((w2[1] - w2[0]).len() / step).ceil().max(1.0) as usize;
                    for i in 1..=n {
                        let t = i as f32 / n as f32;
                        dense.push((w2[0].lerp(w2[1], t), pr(k) + (pr(k + 1) - pr(k)) * t));
                    }
                }
                let half_width = |pressure: f32| if has_p { 0.2 + pressure.clamp(0.0, 1.0) * 1.1 } else { 0.5 };
                let under_eraser = |p: &(V2, f32)| (p.0 - w).len() <= tol + el.style.width * half_width(p.1);
                if !dense.iter().any(under_eraser) {
                    continue;
                }
                let mut runs: Vec<Vec<(V2, f32)>> = vec![Vec::new()];
                for p in &dense {
                    if under_eraser(p) {
                        if !runs.last().unwrap().is_empty() {
                            runs.push(Vec::new());
                        }
                    } else {
                        runs.last_mut().unwrap().push(*p);
                    }
                }
                runs.retain(|r| r.len() >= 2);
                let pieces = runs
                    .into_iter()
                    .map(|r| {
                        let mut e = el.clone();
                        e.points = r.iter().map(|p| p.0).collect();
                        e.pressures = if has_p { r.iter().map(|p| p.1).collect() } else { Vec::new() };
                        e
                    })
                    .collect();
                replacements.push((id, pieces));
                changed = true;
            } else if !self.erasing.contains(&id) {
                self.erasing.push(id);
            }
        }
        let d = self.doc_mut();
        for (id, mut pieces) in replacements {
            for e in &mut pieces {
                e.id = d.next_id;
                d.next_id += 1;
            }
            if let Some(i) = d.elements.iter().position(|e| e.id == id) {
                d.elements.splice(i..=i, pieces);
            }
        }
        changed
    }

    pub fn on_mouse_move(&mut self, ev: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let s = pv(ev.position);
        let prev = self.view().to_world(self.cursor);
        self.cursor = s;
        let w = self.view().to_world(s);
        let zoom = self.view().zoom;
        let shift = ev.modifiers.shift;
        let alt = ev.modifiers.alt;
        match &mut self.drag {
            Drag::None => return,
            Drag::TextSelect => {
                let caret = self.caret_at_point(w, window);
                match (caret, self.editing.as_mut()) {
                    (Some(c), Some(ed)) => ed.caret = c,
                    (_, None) => self.drag = Drag::None,
                    _ => {}
                }
            }
            Drag::Creating { id } => {
                let id = *id;
                let Some(shape) = self.get(id).map(|e| e.shape) else { return };
                let target = if shape.is_linear() && !shift {
                    self.bind_target(w, id).filter(|t| Some(*t) != self.get(id).unwrap().start_bind)
                } else {
                    None
                };
                self.bind_hover = target;
                self.guides.clear();
                let p0 = self.get(id).unwrap().points[0];
                match shape {
                    Shape::Pencil => {
                        let pressure = web::pen_pressure();
                        let el = self.get_mut(id).unwrap();
                        if (*el.points.last().unwrap() - w).len() > 1.0 / zoom {
                            el.points.push(w);
                            if !el.pressures.is_empty() {
                                let last = *el.pressures.last().unwrap();
                                el.pressures.push(pressure.unwrap_or(last));
                            }
                        }
                    }
                    Shape::Line | Shape::Arrow => {
                        let mut p = w;
                        if shift {
                            let start_shape = self.get(id).unwrap().start_bind.and_then(|b| self.get(b));
                            let origin = start_shape.map_or(p0, |s| s.bounds().center());
                            let d = w - origin;
                            let step = std::f32::consts::PI / 12.0;
                            let a = (d.y.atan2(d.x) / step).round() * step;
                            p = origin + v2(a.cos(), a.sin()) * d.len();
                        } else if target.is_none() {
                            p = self.snap_point(p, id, alt);
                        }
                        self.get_mut(id).unwrap().points[1] = p;
                    }
                    _ => {
                        let mut p = w;
                        if shift {
                            let d = w - p0;
                            let m = d.x.abs().max(d.y.abs());
                            p = p0 + v2(m.copysign(d.x), m.copysign(d.y));
                        } else {
                            p = self.snap_point(p, id, alt);
                        }
                        self.get_mut(id).unwrap().points[1] = p;
                    }
                }
                let el = self.get_mut(id).unwrap();
                el.end_bind = target;
                if el.start_bind.is_some() || target.is_some() {
                    self.update_bindings();
                }
            }
            Drag::Moving { start, originals, bounds } => {
                let mut d = w - *start;
                let bounds = *bounds;
                let originals = originals.clone();
                if self.snap && !alt {
                    let ex: HashSet<u64> = originals.iter().map(|o| o.0).collect();
                    let (xs, ys) = self.snap_targets(&ex);
                    let r = Rect { min: bounds.min + d, max: bounds.max + d };
                    let (adj, guides) = self.snap_rect(r, &xs, &ys, false);
                    d = d + adj;
                    self.guides = guides;
                } else {
                    self.guides.clear();
                }
                for (id, pts) in originals {
                    if let Some(el) = self.get_mut(id) {
                        el.points = pts.iter().map(|p| *p + d).collect();
                    }
                }
                self.update_bindings();
            }
            Drag::Resizing { id, corner, original } => {
                let (id, c, original) = (*id, *corner, original.clone());
                let from = original.bounds();
                let opp = from.corners()[(c + 2) % 4];
                let left = c == 0 || c == 3;
                let top = c == 0 || c == 1;
                let mut w = w;
                if !original.shape.is_block() || original.shape == Shape::Image {
                    w = self.snap_point(w, id, alt);
                }
                if original.shape == Shape::Image && !shift && from.size().x > 1e-3 && from.size().y > 1e-3 {
                    let ratio = from.size().x / from.size().y;
                    let d = w - opp;
                    let sx = d.x.abs().max(d.y.abs() * ratio);
                    w = opp + v2(sx.copysign(if left { -1.0 } else { 1.0 }), (sx / ratio).copysign(if top { -1.0 } else { 1.0 }));
                }
                let Some(el) = self.get_mut(id) else { return };
                match el.shape {
                    Shape::Text | Shape::Code | Shape::Math => {
                        let scale = ((w.y - opp.y).abs() / from.size().y.max(1.0)).max(0.2);
                        el.style.font_size = (original.style.font_size * scale).max(4.0);
                        el.measured = V2::default();
                        el.measured_key = 0;
                        let sz = from.size() * scale;
                        el.points[0] =
                            v2(if left { opp.x - sz.x } else { opp.x }, if top { opp.y - sz.y } else { opp.y });
                    }
                    Shape::Table => {
                        let ot = original.table.as_ref().unwrap();
                        let sx = ((w.x - opp.x).abs() / from.size().x.max(1.0)).max(0.2);
                        let sy = ((w.y - opp.y).abs() / from.size().y.max(1.0)).max(0.2);
                        let t = el.table.as_mut().unwrap();
                        t.cols = ot.cols.iter().map(|c| c * sx).collect();
                        t.rows = ot.rows.iter().map(|r| r * sy).collect();
                        let sz = t.size();
                        el.points[0] =
                            v2(if left { opp.x - sz.x } else { opp.x }, if top { opp.y - sz.y } else { opp.y });
                    }
                    _ => {
                        let a = v2(if left { w.x } else { opp.x }, if top { w.y } else { opp.y });
                        let b = v2(if left { opp.x } else { w.x }, if top { opp.y } else { w.y });
                        el.remap(&original.points, from, a, b);
                    }
                }
                self.update_bindings();
            }
            Drag::Marquee { start, current } => {
                *current = w;
                let r = Rect::from_points(*start, w);
                let doc = self.doc();
                let mut selected = self.marquee_base.clone();
                selected.extend(
                    doc.elements
                        .iter()
                        .filter(|e| doc.is_editable(e) && r.contains_rect(&e.bounds()) && !self.marquee_base.contains(&e.id))
                        .map(|e| e.id),
                );
                self.selected = selected;
                self.expand_groups();
            }
            Drag::Panning { last } => {
                let d = (s - *last) * (1.0 / zoom);
                *last = s;
                let mut v = self.view();
                v.pan = v.pan + d;
                self.set_view(v);
            }
            Drag::Erasing { changed } => {
                let was = *changed;
                let steps = ((w - prev).len() * zoom / 6.0).ceil().clamp(1.0, 32.0) as usize;
                let mut now = false;
                for i in 1..=steps {
                    now |= self.erase_at(prev.lerp(w, i as f32 / steps as f32));
                }
                self.drag = Drag::Erasing { changed: was || now };
            }
        }
        cx.notify();
    }

    pub fn on_mouse_up(&mut self, cx: &mut Context<Self>) {
        self.bind_hover = None;
        self.guides.clear();
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::None => return,
            Drag::TextSelect | Drag::Marquee { .. } => {}
            Drag::Panning { .. } => self.dirty = true,
            Drag::Creating { id } => {
                let zoom = self.view().zoom;
                let tiny = self.get(id).is_some_and(|e| {
                    let sz = e.bounds().size() * zoom;
                    e.shape != Shape::Pencil && sz.x < 3.0 && sz.y < 3.0
                });
                if tiny {
                    self.doc_mut().elements.retain(|e| e.id != id);
                    self.selected.clear();
                    self.pending = None;
                } else {
                    self.commit();
                }
                if matches!(self.tool, Tool::Pencil | Tool::Highlighter) {
                    self.selected.clear();
                } else {
                    self.tool = Tool::Select;
                }
            }
            Drag::Moving { originals, .. } => {
                let changed = originals
                    .iter()
                    .any(|(id, pts)| self.get(*id).is_some_and(|e| e.points != *pts));
                if changed {
                    self.commit();
                } else if let Some(s) = self.pending.take() {
                    self.doc_mut().elements = s.elements;
                }
            }
            Drag::Resizing { id, original, .. } => {
                let unchanged = self.get(id).is_some_and(|e| {
                    let sizes = |el: &Element| el.table.as_ref().map(|t| (t.cols.clone(), t.rows.clone()));
                    e.points == original.points && e.style.font_size == original.style.font_size && sizes(e) == sizes(&original)
                });
                if unchanged {
                    if let Some(el) = self.get_mut(id) {
                        *el = original;
                    }
                    self.pending = None;
                } else {
                    self.commit();
                }
            }
            Drag::Erasing { changed } => {
                let erasing = std::mem::take(&mut self.erasing);
                self.doc_mut().elements.retain(|e| !erasing.contains(&e.id));
                let doc = self.doc();
                let alive: HashSet<u64> = doc.elements.iter().map(|e| e.id).collect();
                self.selected.retain(|id| alive.contains(id));
                if changed || !erasing.is_empty() { self.commit() } else { self.pending = None }
            }
        }
        cx.notify();
    }

    pub fn on_scroll(&mut self, ev: &ScrollEvent, cx: &mut Context<Self>) {
        if self.present.is_some() {
            return;
        }
        let d = pv(ev.delta.pixel_delta(px(20.)));
        if ev.modifiers.control || ev.modifiers.platform {
            self.zoom_at(pv(ev.position), (d.y * 0.01).exp());
        } else {
            let mut v = self.view();
            v.pan = v.pan + d * (1.0 / v.zoom);
            self.set_view(v);
        }
        cx.notify();
    }
}
