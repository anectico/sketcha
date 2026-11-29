use super::*;

impl Whiteboard {
    pub fn set_tool(&mut self, tool: Tool) {
        self.finish_editing();
        if tool == Tool::Image {
            web::pick_image_files();
            self.tool = Tool::Select;
            return;
        }
        self.tool = tool;
        if tool != Tool::Select {
            self.selected.clear();
        }
        if tool == Tool::Highlighter {
            self.style.stroke = 0xffd43b;
        } else if self.style.stroke == 0xffd43b {
            self.style.stroke = 0x1e1e1e;
        }
    }

    pub fn displayed_style(&self) -> Style {
        match self.selected.as_slice() {
            [id] => self.get(*id).map(|e| e.style).unwrap_or(self.style),
            _ => self.style,
        }
    }

    pub fn apply_style(&mut self, f: impl Fn(&mut Style)) {
        f(&mut self.style);
        let sel = self.selected.clone();
        let changes_any = self.doc().elements.iter().filter(|e| sel.contains(&e.id)).any(|e| {
            let mut s = e.style;
            f(&mut s);
            s != e.style
        });
        if !changes_any {
            return;
        }
        let in_element_edit = matches!(self.editing.as_ref().map(|e| e.target), Some(Target::Text(_) | Target::Cell(..)));
        if !in_element_edit {
            self.begin();
        }
        for el in self.doc_mut().elements.iter_mut().filter(|e| sel.contains(&e.id)) {
            f(&mut el.style);
        }
        if in_element_edit {
            self.dirty = true;
        } else {
            self.commit();
        }
    }

    pub fn apply_mark(&mut self, f: impl Fn(&mut Mark)) {
        if let Some(ed) = &self.editing {
            let sel = ed.sel();
            if sel.is_empty() {
                let caret = ed.caret;
                let mut m = self.edit_text().map(|t| t.mark_at(caret)).unwrap_or_default();
                if let Some(t) = self.editing.as_ref().unwrap().typing {
                    m = t;
                }
                f(&mut m);
                self.editing.as_mut().unwrap().typing = Some(m);
            } else if let Some(t) = self.edit_text_mut() {
                t.apply(sel, f);
                self.dirty = true;
            }
            return;
        }
        let sel = self.selected.clone();
        let has_text = self.doc().elements.iter().any(|e| sel.contains(&e.id) && (e.text.len() > 0 || e.table.is_some()));
        if !has_text {
            return;
        }
        self.begin();
        for el in self.doc_mut().elements.iter_mut().filter(|e| sel.contains(&e.id)) {
            let n = el.text.len();
            el.text.apply(0..n, &f);
            if let Some(t) = &mut el.table {
                for cell in t.cells.iter_mut().flatten() {
                    let n = cell.len();
                    cell.apply(0..n, &f);
                }
            }
        }
        let unchanged = self.pending.as_ref().is_some_and(|snap| {
            snap.elements.iter().filter(|e| sel.contains(&e.id)).all(|before| {
                self.get(before.id).is_some_and(|now| now.text == before.text && now.table == before.table)
            })
        });
        if unchanged {
            self.pending = None;
            return;
        }
        self.commit();
    }

    pub fn current_mark(&self) -> Option<Mark> {
        let ed = self.editing.as_ref()?;
        if let Some(t) = ed.typing {
            return Some(t);
        }
        let t = self.edit_text()?;
        let sel = ed.sel();
        Some(match t.marks.get(sel.start) {
            Some(m) if !sel.is_empty() => *m,
            _ => t.mark_at(ed.caret),
        })
    }

    pub fn delete_selected(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        let sel = std::mem::take(&mut self.selected);
        if !self.doc().elements.iter().any(|e| sel.contains(&e.id)) {
            return;
        }
        self.begin();
        self.doc_mut().elements.retain(|e| !sel.contains(&e.id));
        self.commit();
    }

    pub fn duplicate(&mut self, source: Vec<Element>, offset: V2, keep_layers: bool) -> bool {
        let usable = |doc: &Doc, layer: u32| doc.layer(layer).is_some_and(|l| l.visible && !l.locked);
        let needs_active = !keep_layers || source.iter().any(|el| !usable(self.doc(), el.layer));
        if source.is_empty() || (needs_active && !self.active_layer_editable()) {
            return false;
        }
        self.begin();
        self.selected.clear();
        let mut map = HashMap::new();
        let mut groups: HashMap<u64, u64> = HashMap::new();
        for el in &source {
            let id = self.add(el.shape, el.points.clone(), el.style);
            map.insert(el.id, id);
            let group = el.group.map(|g| {
                *groups.entry(g).or_insert_with(|| {
                    let d = &mut self.boards[self.active];
                    d.next_id += 1;
                    d.next_id - 1
                })
            });
            let layer = if keep_layers && usable(self.doc(), el.layer) { el.layer } else { self.doc().active_layer };
            let new = self.get_mut(id).unwrap();
            new.layer = layer;
            new.text = el.text.clone();
            new.table = el.table.clone();
            new.file = el.file.clone();
            new.pressures = el.pressures.clone();
            new.group = group;
            new.translate(offset);
            self.selected.push(id);
        }
        for el in &source {
            let id = map[&el.id];
            let sb = el.start_bind.and_then(|b| map.get(&b).copied());
            let eb = el.end_bind.and_then(|b| map.get(&b).copied());
            let new = self.get_mut(id).unwrap();
            new.start_bind = sb;
            new.end_bind = eb;
        }
        self.commit();
        true
    }

    pub fn selected_elements(&self) -> Vec<Element> {
        self.doc().elements.iter().filter(|e| self.selected.contains(&e.id)).cloned().collect()
    }

    pub fn reorder(&mut self, to_front: bool) {
        if self.selected.is_empty() {
            return;
        }
        let sel = self.selected.clone();
        let ids = |els: &[Element]| els.iter().map(|e| e.id).collect::<Vec<u64>>();
        let before = ids(&self.doc().elements);
        self.begin();
        let (s, rest): (Vec<Element>, Vec<Element>) =
            self.doc_mut().elements.drain(..).partition(|e| sel.contains(&e.id));
        self.doc_mut().elements = if to_front { [rest, s].concat() } else { [s, rest].concat() };
        if ids(&self.doc().elements) == before {
            self.pending = None;
            return;
        }
        self.commit();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if self.doc().elements.is_empty() || self.preview.is_some() {
            return;
        }
        self.finish_editing();
        self.cancel_drag();
        self.record_version(self.active, Some("Before clear".into()), cx);
        self.begin();
        self.doc_mut().elements.clear();
        self.selected.clear();
        self.commit();
    }

    pub fn zoom_at(&mut self, screen: V2, factor: f32) {
        let mut v = self.view();
        let world = v.to_world(screen);
        v.zoom = (v.zoom * factor).clamp(0.05, 30.0);
        v.pan = screen * (1.0 / v.zoom) - world;
        self.set_view(v);
    }

    pub fn zoom_center(&mut self, factor: f32) {
        self.zoom_at(self.viewport * 0.5, factor);
    }

    pub fn reset_zoom(&mut self) {
        let mut v = self.view();
        let center = v.to_world(self.viewport * 0.5);
        v.zoom = 1.0;
        v.pan = self.viewport * 0.5 - center;
        self.set_view(v);
    }

    pub fn set_paper(&mut self, p: Paper) {
        if self.preview.is_some() || self.doc().paper == p {
            return;
        }
        self.doc_mut().paper = p;
        self.dirty = true;
    }
}
