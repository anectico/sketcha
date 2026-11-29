use super::*;

fn binds_at(e: &Element, w: V2, tol: f32) -> bool {
    e.bounds().inflate(tol).contains(w)
        && e.polygon().is_none_or(|poly| point_in_polygon(w, &poly) || polyline_distance(&poly, true, w) <= tol)
}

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
            if e.end_bind.is_some_and(|b| !index.contains_key(&b) || e.start_bind == Some(b)) {
                e.end_bind = None;
            }
        }
        for i in 0..d.elements.len() {
            let el = &d.elements[i];
            if !el.shape.is_linear() || el.points.is_empty() || (el.start_bind.is_none() && el.end_bind.is_none()) {
                continue;
            }
            let s_shape = el.start_bind.and_then(|b| index.get(&b)).map(|j| &d.elements[*j]);
            let e_shape = el.end_bind.and_then(|b| index.get(&b)).map(|j| &d.elements[*j]);
            let last = el.points.len() - 1;
            let s_ref = s_shape.map_or(el.points[0], |s| s.bounds().center());
            let e_ref = e_shape.map_or(el.points[last], |s| s.bounds().center());
            let start = s_shape.map(|s| s.boundary_toward(e_ref, 6.0));
            let end = e_shape.map(|s| s.boundary_toward(s_ref, 6.0));
            let el = &mut d.elements[i];
            if let Some(p) = start {
                el.points[0] = p;
            }
            if let Some(p) = end {
                el.points[last] = p;
            }
        }
    }

    pub(crate) fn bind_target(&self, w: V2, exclude: u64) -> Option<u64> {
        let tol = 4.0 / self.view().zoom;
        let doc = self.doc();
        let candidates: Vec<&Element> = doc
            .paint_order()
            .into_iter()
            .rev()
            .map(|i| &doc.elements[i])
            .filter(|e| e.id != exclude && e.shape.bindable() && doc.is_editable(e) && binds_at(e, w, tol))
            .collect();
        let top = *candidates.first()?;
        if top.shape != Shape::Text {
            return Some(top.id);
        }
        let label = top.bounds();
        let container = candidates.iter().find(|e| e.shape.is_box() && e.bounds().contains_rect(&label));
        Some(container.map_or(top.id, |e| e.id))
    }
}
