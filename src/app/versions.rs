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
        self.store_version(uid, v, cx);
    }

    fn store_version(&mut self, uid: String, v: Version, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let Some(h) = storage::append_history(&uid, v).await else { return };
            let board_alive = this.update(cx, |this, cx| {
                this.set_history(&uid, h);
                cx.notify();
                this.boards.iter().any(|b| b.uid == uid)
            });
            if matches!(board_alive, Ok(false)) {
                storage::delete_history(&uid).await;
            }
        })
        .detach();
    }

    fn set_history(&mut self, uid: &str, mut h: Vec<Version>) {
        if self.history_uid != uid {
            return;
        }
        if let Some(p) = &mut self.preview
            && let Some(shown) = self.history.get(p.index)
        {
            p.index = match h.iter().position(|v| v.at == shown.at) {
                Some(i) => i,
                None => {
                    let i = h.partition_point(|v| v.at < shown.at);
                    h.insert(i, shown.clone());
                    i
                }
            };
        }
        self.history = h;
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
                    if this.history.is_empty() {
                        this.set_history(&uid, h);
                    }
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
        self.cancel_drag();
        let (stash, active_layer) = match self.preview.take() {
            Some(p) => (p.stash, p.active_layer),
            None => {
                let d = self.doc_mut();
                ((std::mem::take(&mut d.elements), std::mem::take(&mut d.layers), d.paper), d.active_layer)
            }
        };
        let d = self.doc_mut();
        d.elements = v.elements;
        d.layers = v.layers;
        d.paper = v.paper;
        d.active_layer = if d.layer(active_layer).is_some() { active_layer } else { d.layers[0].id };
        self.preview = Some(Preview { index, stash, active_layer });
        self.invalidate_math();
    }

    pub fn end_preview(&mut self) {
        if let Some(p) = self.preview.take() {
            let d = self.doc_mut();
            (d.elements, d.layers, d.paper) = p.stash;
            d.active_layer = if d.layer(p.active_layer).is_some() { p.active_layer } else { d.layers[0].id };
            self.invalidate_math();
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
        self.store_version(uid, before, cx);
        let d = self.doc_mut();
        let max = d.elements.iter().flat_map(|e| std::iter::once(e.id).chain(e.group)).max().unwrap_or(0);
        d.next_id = d.next_id.max(max + 1);
        self.push_undo(Snapshot { elements: p.stash.0, layers: p.stash.1 });
        self.update_bindings();
        self.show_toast(format!("Restored the version from {}", web::format_time(at)), cx);
    }
}
