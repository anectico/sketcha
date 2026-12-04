use super::*;

impl Whiteboard {
    pub fn new_board_from(&mut self, t: &Template) {
        let base = if t.name == "Blank" { format!("Board {}", self.boards.len() + 1) } else { t.name.to_string() };
        self.add_board_from((t.build)(), &base);
    }

    pub(crate) fn add_board_from(&mut self, mut doc: Doc, base: &str) {
        self.leave_board();
        doc.name = unique_name(base, |n| self.boards.iter().any(|b| b.name == n));
        doc.uid = new_uid();
        doc.undo.clear();
        doc.redo.clear();
        self.last_version.insert(doc.uid.clone(), web::now_ms());
        self.boards.push(doc);
        self.active = self.boards.len() - 1;
        self.menu = None;
        self.fit_to_content();
        self.save();
    }

    pub fn fit_to_content(&mut self) {
        let Some(b) = self
            .doc()
            .elements
            .iter()
            .map(|e| if e.shape == Shape::Frame { e.bounds().union(&e.frame_label_rect()) } else { e.bounds() })
            .reduce(|a, c| a.union(&c))
        else {
            return;
        };
        let avail = self.viewport - v2(500., 220.);
        let s = b.size();
        let zoom = (avail.x.max(200.) / s.x.max(1.)).min(avail.y.max(200.) / s.y.max(1.)).clamp(0.05, 1.0);
        let center = b.center() + v2(-30. / zoom, 10. / zoom);
        self.set_view(View { zoom, pan: self.viewport * (0.5 / zoom) - center });
    }

    pub fn add_to_library(&mut self, cx: &mut Context<Self>) {
        let mut els: Vec<Element> = self.selected_elements();
        if els.is_empty() {
            return;
        }
        let b = els.iter().map(|e| e.bounds()).reduce(|a, c| a.union(&c)).unwrap();
        for e in &mut els {
            e.translate(v2(0., 0.) - b.min);
        }
        let name = els
            .iter()
            .find(|e| matches!(e.shape, Shape::Text | Shape::Frame) && !e.text.is_blank())
            .map(|e| e.text.to_string().lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(18).collect::<String>())
            .unwrap_or_else(|| format!("Item {}", self.library.len() + 1));
        self.library.push(LibItem { name: name.clone(), elements: els });
        self.side = Some(Side::Library);
        self.save_library(cx);
        self.show_toast(format!("Added “{name}” to the library"), cx);
    }

    pub fn remove_from_library(&mut self, i: usize, cx: &mut Context<Self>) {
        if i < self.library.len() {
            self.library.remove(i);
            self.save_library(cx);
        }
    }

    pub(crate) fn save_library(&mut self, cx: &mut Context<Self>) {
        let items = self.library.clone();
        cx.spawn(async move |this, cx| {
            if !storage::save_library(&items).await {
                let _ = this.update(cx, |this, cx| this.show_toast("Couldn't save the library", cx));
            }
        })
        .detach();
    }

    pub fn insert_elements(&mut self, els: Vec<Element>) {
        if els.is_empty() || self.preview.is_some() || self.present.is_some() {
            return;
        }
        self.finish_editing();
        let b = els.iter().map(|e| e.bounds()).reduce(|a, c| a.union(&c)).unwrap();
        let center = self.view().to_world(self.viewport * 0.5);
        let ungrouped = els.len() > 1 && els.iter().all(|e| e.group.is_none());
        if !self.duplicate(els, center - b.center(), false) {
            return;
        }
        if ungrouped {
            let d = self.doc_mut();
            let gid = d.next_id;
            d.next_id += 1;
            let sel = self.selected.clone();
            for e in self.doc_mut().elements.iter_mut().filter(|e| sel.contains(&e.id)) {
                e.group = Some(gid);
            }
        }
        self.use_drawing_tool(Tool::Select);
    }
}

pub(crate) fn unique_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut name = base.to_string();
    let mut n = 2;
    while taken(&name) {
        name = format!("{base} {n}");
        n += 1;
    }
    name
}
