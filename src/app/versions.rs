use super::*;

impl Whiteboard {
    pub(crate) fn version_tick(&mut self, cx: &mut Context<Self>) {
        if !self.loaded || self.preview.is_some() || self.edited.is_empty() {
            return;
        }
        let now = web::now_ms();
        let due: Vec<usize> = (0..self.boards.len())
            .filter(|i| {
                let uid = &self.boards[*i].uid;
                self.edited.contains(uid) && now - self.last_version.get(uid).copied().unwrap_or(0.0) >= VERSION_EVERY_MS
            })
            .collect();
        for i in due {
            self.record_version(i, None, cx);
        }
    }

    pub fn record_version(&mut self, idx: usize, name: Option<String>, cx: &mut Context<Self>) {
        if self.preview.is_some() && idx == self.active {
            return;
        }
        let now = web::now_ms();
        let d = &self.boards[idx];
        let v = Version { at: now, name, elements: d.elements.clone(), layers: d.layers.clone(), paper: d.paper };
        let uid = d.uid.clone();
        self.edited.remove(&uid);
        self.last_version.insert(uid.clone(), now);
        cx.spawn(async move |this, cx| {
            let mut h = storage::load_history(&uid).await;
            h.push(v);
            storage::thin_history(&mut h, now);
            storage::save_history(&uid, &h).await;
            let _ = this.update(cx, |this, cx| {
                if this.history_uid == uid {
                    this.history = h;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn open_history(&mut self, cx: &mut Context<Self>) {
        self.side = Some(Side::History);
        let uid = self.doc().uid.clone();
        if self.history_uid == uid && !self.history.is_empty() {
            return;
        }
        self.history_uid = uid.clone();
        self.history.clear();
        self.history_loading = true;
        cx.spawn(async move |this, cx| {
            let h = storage::load_history(&uid).await;
            let _ = this.update(cx, |this, cx| {
                if this.history_uid == uid {
                    this.history = h;
                    this.history_loading = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn preview_version(&mut self, index: usize) {
        let Some(v) = self.history.get(index).cloned() else { return };
        self.finish_editing();
        self.selected.clear();
        self.drag = Drag::None;
        let stash = match self.preview.take() {
            Some(p) => p.stash,
            None => {
                let d = self.doc_mut();
                (std::mem::take(&mut d.elements), std::mem::take(&mut d.layers), d.paper)
            }
        };
        let d = self.doc_mut();
        d.elements = v.elements;
        d.layers = v.layers;
        d.paper = v.paper;
        if d.layer(d.active_layer).is_none() {
            d.active_layer = d.layers[0].id;
        }
        self.preview = Some(Preview { index, stash });
    }

    pub fn end_preview(&mut self) {
        if let Some(p) = self.preview.take() {
            let d = self.doc_mut();
            (d.elements, d.layers, d.paper) = p.stash;
            if d.layer(d.active_layer).is_none() {
                d.active_layer = d.layers[0].id;
            }
        }
    }

    pub fn restore_preview(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.preview.take() else { return };
        let at = self.history.get(p.index).map(|v| v.at).unwrap_or(0.0);
        let now = web::now_ms();
        let uid = self.doc().uid.clone();
        let before = Version {
            at: now,
            name: Some("Before restore".into()),
            elements: p.stash.0.clone(),
            layers: p.stash.1.clone(),
            paper: p.stash.2,
        };
        cx.spawn(async move |this, cx| {
            let mut h = storage::load_history(&uid).await;
            h.push(before);
            storage::thin_history(&mut h, now);
            storage::save_history(&uid, &h).await;
            let _ = this.update(cx, |this, cx| {
                if this.history_uid == uid {
                    this.history = h;
                    cx.notify();
                }
            });
        })
        .detach();
        self.push_undo(Snapshot { elements: p.stash.0, layers: p.stash.1 });
        self.update_bindings();
        self.show_toast(format!("Restored the version from {}", web::format_time(at)), cx);
    }
}
