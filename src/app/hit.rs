use super::*;

impl Whiteboard {
    pub(crate) fn hit_test(&self, p: V2) -> Option<u64> {
        let tol = 6.0 / self.view().zoom;
        let doc = self.doc();
        if let Some(f) = doc
            .elements
            .iter()
            .find(|e| e.shape == Shape::Frame && doc.is_editable(e) && e.frame_label_rect().contains(p))
        {
            return Some(f.id);
        }
        doc.paint_order()
            .into_iter()
            .rev()
            .map(|i| &doc.elements[i])
            .find(|e| doc.is_editable(e) && e.hit(p, tol))
            .map(|e| e.id)
    }

    pub fn selection_pad(&self) -> f32 {
        6.0 / self.view().zoom
    }

    pub(crate) fn handle_at(&self, p: V2) -> Option<(u64, usize)> {
        let [id] = self.selected.as_slice() else { return None };
        let el = self.get(*id)?;
        let b = el.bounds().inflate(self.selection_pad());
        let r = 8.0 / self.view().zoom;
        b.corners().iter().position(|c| (*c - p).len() <= r).map(|i| (*id, i))
    }
}
