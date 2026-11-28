use super::*;

impl Whiteboard {
    pub(crate) fn snapshot(&self) -> Snapshot {
        Snapshot { elements: self.doc().elements.clone(), layers: self.doc().layers.clone() }
    }

    pub(crate) fn begin(&mut self) {
        self.pending = Some(self.snapshot());
    }

    pub(crate) fn push_undo(&mut self, snap: Snapshot) {
        let d = self.doc_mut();
        d.undo.push(snap);
        if d.undo.len() > 200 {
            d.undo.remove(0);
        }
        d.redo.clear();
        let uid = d.uid.clone();
        self.edited.insert(uid);
        self.dirty = true;
    }

    pub(crate) fn commit(&mut self) {
        if let Some(snap) = self.pending.take() {
            self.push_undo(snap);
        }
        self.update_bindings();
    }

    pub(crate) fn restore(&mut self, s: Snapshot) -> Snapshot {
        let cur = self.snapshot();
        let d = self.doc_mut();
        d.elements = s.elements;
        d.layers = s.layers;
        if d.layer(d.active_layer).is_none() {
            d.active_layer = d.layers.last().map_or(1, |l| l.id);
        }
        let ids: Vec<u64> = self.doc().elements.iter().map(|e| e.id).collect();
        self.selected.retain(|id| ids.contains(id));
        self.dirty = true;
        cur
    }

    pub fn undo(&mut self) {
        self.cancel_drag();
        self.finish_editing();
        if let Some(prev) = self.doc_mut().undo.pop() {
            let cur = self.restore(prev);
            self.doc_mut().redo.push(cur);
        }
    }

    pub fn redo(&mut self) {
        self.cancel_drag();
        self.finish_editing();
        if let Some(next) = self.doc_mut().redo.pop() {
            let cur = self.restore(next);
            self.doc_mut().undo.push(cur);
        }
    }
}
