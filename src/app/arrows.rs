use super::*;

impl Whiteboard {
    pub fn update_bindings(&mut self) {
        let d = self.doc_mut();
        if !d.elements.iter().any(|e| e.start_bind.is_some() || e.end_bind.is_some()) {
            return;
        }
        let index: HashMap<u64, usize> = d.elements.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
        for e in d.elements.iter_mut() {
            if e.start_bind.is_some_and(|b| !index.contains_key(&b)) {
                e.start_bind = None;
            }
            if e.end_bind.is_some_and(|b| !index.contains_key(&b)) {
                e.end_bind = None;
            }
        }
        for i in 0..d.elements.len() {
            let el = &d.elements[i];
            if !el.shape.is_linear() || (el.start_bind.is_none() && el.end_bind.is_none()) {
                continue;
            }
            let s_shape = el.start_bind.and_then(|b| index.get(&b)).map(|j| d.elements[*j].clone());
            let e_shape = el.end_bind.and_then(|b| index.get(&b)).map(|j| d.elements[*j].clone());
            let last = el.points.len() - 1;
            let s_ref = s_shape.as_ref().map_or(el.points[0], |s| s.bounds().center());
            let e_ref = e_shape.as_ref().map_or(el.points[last], |s| s.bounds().center());
            let el = &mut d.elements[i];
            if let Some(s) = &s_shape {
                el.points[0] = s.boundary_toward(e_ref, 6.0);
            }
            if let Some(s) = &e_shape {
                el.points[last] = s.boundary_toward(s_ref, 6.0);
            }
        }
    }

    pub(crate) fn bind_target(&self, w: V2, exclude: u64) -> Option<u64> {
        let tol = 4.0 / self.view().zoom;
        let doc = self.doc();
        doc.paint_order()
            .into_iter()
            .rev()
            .map(|i| &doc.elements[i])
            .find(|e| {
                e.id != exclude
                    && e.shape.bindable()
                    && doc.is_editable(e)
                    && (e.bounds().inflate(tol).contains(w))
            })
            .map(|e| e.id)
    }
}
