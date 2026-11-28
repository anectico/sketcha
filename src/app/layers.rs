use super::*;

impl Whiteboard {
    pub fn add_layer(&mut self) {
        self.finish_editing();
        self.begin();
        let d = self.doc_mut();
        let id = d.layers.iter().map(|l| l.id).max().unwrap_or(0).saturating_add(1);
        let at = d.layer_index(d.active_layer) + 1;
        d.layers.insert(at, Layer { id, name: format!("Layer {id}"), visible: true, locked: false });
        d.active_layer = id;
        self.commit();
    }

    pub fn layer_toggle(&mut self, id: u32, lock: bool) {
        if self.doc().layer(id).is_none() {
            return;
        }
        self.finish_editing();
        self.begin();
        if let Some(l) = self.doc_mut().layers.iter_mut().find(|l| l.id == id) {
            if lock { l.locked = !l.locked } else { l.visible = !l.visible }
        }
        let doc = self.doc();
        let keep: Vec<u64> = self
            .selected
            .iter()
            .copied()
            .filter(|s| doc.elements.iter().any(|e| e.id == *s && doc.is_editable(e)))
            .collect();
        self.selected = keep;
        self.commit();
    }

    pub fn delete_layer(&mut self) {
        if self.doc().layers.len() < 2 {
            return;
        }
        self.finish_editing();
        self.begin();
        let d = self.doc_mut();
        let id = d.active_layer;
        d.layers.retain(|l| l.id != id);
        d.elements.retain(|e| e.layer != id);
        d.active_layer = d.layers.last().unwrap().id;
        self.selected.clear();
        self.commit();
    }

    pub fn move_layer(&mut self, up: bool) {
        let d = self.doc();
        let i = d.layer_index(d.active_layer);
        let j = if up { i + 1 } else { i.wrapping_sub(1) };
        if j >= d.layers.len() {
            return;
        }
        self.finish_editing();
        self.begin();
        self.doc_mut().layers.swap(i, j);
        self.commit();
    }

    pub fn selection_to_active_layer(&mut self) {
        if !self.active_layer_editable() {
            return;
        }
        self.finish_editing();
        let sel = self.selected.clone();
        let layer = self.doc().active_layer;
        if !self.doc().elements.iter().any(|e| sel.contains(&e.id) && e.layer != layer) {
            return;
        }
        self.begin();
        let d = self.doc_mut();
        for el in d.elements.iter_mut().filter(|e| sel.contains(&e.id)) {
            el.layer = layer;
        }
        self.commit();
        let d = self.doc();
        let editable: Vec<u64> = d.elements.iter().filter(|e| d.is_editable(e)).map(|e| e.id).collect();
        self.selected.retain(|id| editable.contains(id));
    }

    pub(crate) fn active_layer_editable(&self) -> bool {
        let d = self.doc();
        d.layer(d.active_layer).is_none_or(|l| l.visible && !l.locked)
    }

    pub fn set_active_layer(&mut self, id: u32) {
        self.doc_mut().active_layer = id;
        self.dirty = true;
    }
}
