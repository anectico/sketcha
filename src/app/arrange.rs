use super::*;

impl Whiteboard {
    pub fn expand_groups(&mut self) {
        let groups: HashSet<u64> = self.doc().elements.iter().filter(|e| self.selected.contains(&e.id)).filter_map(|e| e.group).collect();
        if groups.is_empty() {
            return;
        }
        let doc = self.doc();
        let extra: Vec<u64> = doc
            .elements
            .iter()
            .filter(|e| e.group.is_some_and(|g| groups.contains(&g)) && !self.selected.contains(&e.id) && doc.is_editable(e))
            .map(|e| e.id)
            .collect();
        self.selected.extend(extra);
    }

    pub fn group_selected(&mut self) {
        if self.selected.len() < 2 {
            return;
        }
        let groups: HashSet<Option<u64>> = self.selected.iter().filter_map(|id| self.get(*id)).map(|e| e.group).collect();
        if let [Some(g)] = groups.into_iter().collect::<Vec<_>>()[..] {
            if self.doc().elements.iter().filter(|e| e.group == Some(g)).count() == self.selected.len() {
                return;
            }
        }
        self.begin();
        let d = self.doc_mut();
        let gid = d.next_id;
        d.next_id += 1;
        let sel = self.selected.clone();
        for e in self.doc_mut().elements.iter_mut().filter(|e| sel.contains(&e.id)) {
            e.group = Some(gid);
        }
        self.commit();
    }

    pub fn ungroup_selected(&mut self) {
        let sel = self.selected.clone();
        if !self.doc().elements.iter().any(|e| sel.contains(&e.id) && e.group.is_some()) {
            return;
        }
        self.begin();
        for e in self.doc_mut().elements.iter_mut().filter(|e| sel.contains(&e.id)) {
            e.group = None;
        }
        self.commit();
    }

    pub fn selection_grouped(&self) -> bool {
        let els: Vec<&Element> = self.doc().elements.iter().filter(|e| self.selected.contains(&e.id)).collect();
        els.len() > 1 && els[0].group.is_some() && els.iter().all(|e| e.group == els[0].group)
    }

    pub(crate) fn units(&self) -> Vec<(Vec<u64>, Rect)> {
        let mut units: Vec<(Option<u64>, Vec<u64>, Rect)> = Vec::new();
        let selected: Vec<&Element> = self.doc().elements.iter().filter(|e| self.selected.contains(&e.id)).collect();
        let carriers: Vec<(u64, bool, Rect)> = selected
            .iter()
            .filter(|e| e.shape.is_box() || e.shape == Shape::Frame)
            .map(|e| (e.id, e.shape == Shape::Frame, e.bounds()))
            .collect();
        let carried = |e: &Element| {
            let b = e.bounds();
            let carries = |frame: bool| if frame { e.shape != Shape::Frame } else { e.shape == Shape::Text };
            carriers.iter().any(|(id, frame, r)| *id != e.id && carries(*frame) && r.contains_rect(&b))
        };
        for e in selected.iter().copied().filter(|e| !carried(e)) {
            let b = e.bounds();
            match e.group.and_then(|g| units.iter_mut().find(|u| u.0 == Some(g))) {
                Some(u) => {
                    u.1.push(e.id);
                    u.2 = u.2.union(&b);
                }
                None => units.push((e.group, vec![e.id], b)),
            }
        }
        units.into_iter().map(|(_, ids, r)| (ids, r)).collect()
    }

    pub(crate) fn carried_by(&self, ids: &[u64], claimed: &HashSet<u64>) -> Vec<u64> {
        let doc = self.doc();
        let carriers: Vec<(bool, Rect)> = doc
            .elements
            .iter()
            .filter(|e| ids.contains(&e.id) && (e.shape.is_box() || e.shape == Shape::Frame))
            .map(|e| (e.shape == Shape::Frame, e.bounds()))
            .collect();
        if carriers.is_empty() {
            return Vec::new();
        }
        doc.elements
            .iter()
            .filter(|e| !ids.contains(&e.id) && !claimed.contains(&e.id) && doc.is_editable(e))
            .filter(|e| {
                let b = e.bounds();
                carriers.iter().any(|(frame, r)| (*frame || e.shape == Shape::Text) && r.contains_rect(&b))
            })
            .map(|e| e.id)
            .collect()
    }

    fn smallest_carrier_area(&self, ids: &[u64]) -> f32 {
        self.doc()
            .elements
            .iter()
            .filter(|e| ids.contains(&e.id) && (e.shape.is_box() || e.shape == Shape::Frame))
            .map(|e| e.bounds().size().x * e.bounds().size().y)
            .fold(f32::INFINITY, f32::min)
    }

    pub(crate) fn move_units(&mut self, moves: Vec<(Vec<u64>, V2)>) {
        let mut moved: HashSet<u64> = moves.iter().flat_map(|(ids, _)| ids.iter().copied()).collect();
        let mut innermost_first: Vec<(f32, Vec<u64>, V2)> =
            moves.into_iter().map(|(ids, d)| (self.smallest_carrier_area(&ids), ids, d)).collect();
        innermost_first.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut units = Vec::new();
        for (_, ids, d) in innermost_first {
            let carried = self.carried_by(&ids, &moved);
            moved.extend(carried.iter().copied());
            units.push((ids, carried, d));
        }
        units.retain(|(_, _, d)| d.len() > 1e-4);
        if units.is_empty() {
            return;
        }
        self.begin();
        for (ids, carried, d) in units {
            for e in self.doc_mut().elements.iter_mut() {
                if carried.contains(&e.id) {
                    e.translate(d);
                    continue;
                }
                if !ids.contains(&e.id) {
                    continue;
                }
                e.translate(d);
                if e.start_bind.is_some_and(|b| !moved.contains(&b)) {
                    e.start_bind = None;
                }
                if e.end_bind.is_some_and(|b| !moved.contains(&b)) {
                    e.end_bind = None;
                }
            }
        }
        self.commit();
    }

    pub fn align(&mut self, kind: u8) {
        let units = self.units();
        if units.len() < 2 {
            return;
        }
        let all = units.iter().map(|u| u.1).reduce(|a, b| a.union(&b)).unwrap();
        let moves = units
            .into_iter()
            .map(|(ids, r)| {
                let d = match kind {
                    0 => v2(all.min.x - r.min.x, 0.),
                    1 => v2(all.center().x - r.center().x, 0.),
                    2 => v2(all.max.x - r.max.x, 0.),
                    3 => v2(0., all.min.y - r.min.y),
                    4 => v2(0., all.center().y - r.center().y),
                    _ => v2(0., all.max.y - r.max.y),
                };
                (ids, d)
            })
            .collect();
        self.move_units(moves);
    }

    pub fn distribute(&mut self, horizontal: bool) {
        let mut units = self.units();
        if units.len() < 3 {
            return;
        }
        let key = |r: &Rect| if horizontal { r.min.x } else { r.min.y };
        let len = |r: &Rect| if horizontal { r.size().x } else { r.size().y };
        units.sort_by(|a, b| key(&a.1).total_cmp(&key(&b.1)));
        let start = key(&units[0].1);
        let end = units.iter().map(|u| key(&u.1) + len(&u.1)).fold(f32::MIN, f32::max);
        let total: f32 = units.iter().map(|u| len(&u.1)).sum();
        let gap = (end - start - total) / (units.len() - 1) as f32;
        let mut pos = start;
        let moves = units
            .into_iter()
            .map(|(ids, r)| {
                let d = pos - key(&r);
                pos += len(&r) + gap;
                (ids, if horizontal { v2(d, 0.) } else { v2(0., d) })
            })
            .collect();
        self.move_units(moves);
    }

    pub(crate) fn snap_targets(&self, exclude: &HashSet<u64>) -> (Vec<(f32, Rect)>, Vec<(f32, Rect)>) {
        let v = self.view();
        let vp = Rect { min: v.to_world(v2(0., 0.)), max: v.to_world(self.viewport) }.inflate(200.0 / v.zoom);
        let doc = self.doc();
        let (mut xs, mut ys) = (Vec::new(), Vec::new());
        for e in &doc.elements {
            if exclude.contains(&e.id) || matches!(e.shape, Shape::Pencil | Shape::Line | Shape::Arrow) {
                continue;
            }
            if !doc.layer(e.layer).is_none_or(|l| l.visible) {
                continue;
            }
            let b = e.bounds();
            if !vp.intersects(&b) {
                continue;
            }
            xs.extend([(b.min.x, b), (b.center().x, b), (b.max.x, b)]);
            ys.extend([(b.min.y, b), (b.center().y, b), (b.max.y, b)]);
            if xs.len() > 6000 {
                break;
            }
        }
        (xs, ys)
    }

    pub(crate) fn snap_rect(&self, r: Rect, xs: &[(f32, Rect)], ys: &[(f32, Rect)], point: bool) -> (V2, Vec<(V2, V2)>) {
        let thr = 7.0 / self.view().zoom;
        let best = |cands: [f32; 3], targets: &[(f32, Rect)]| {
            let mut best: Option<(f32, Rect)> = None;
            for c in cands {
                for (t, tr) in targets {
                    let d = t - c;
                    if d.abs() <= thr && best.is_none_or(|(b, _)| d.abs() < b.abs()) {
                        best = Some((d, *tr));
                    }
                }
            }
            best
        };
        let cx = if point { [r.min.x; 3] } else { [r.min.x, r.center().x, r.max.x] };
        let cy = if point { [r.min.y; 3] } else { [r.min.y, r.center().y, r.max.y] };
        let bx = best(cx, xs);
        let by = best(cy, ys);
        let grid = self.doc().paper == Paper::Grid;
        let g = 20.0;
        let mut adj = v2(
            bx.map_or_else(|| if grid { (r.min.x / g).round() * g - r.min.x } else { 0.0 }, |b| b.0),
            by.map_or_else(|| if grid { (r.min.y / g).round() * g - r.min.y } else { 0.0 }, |b| b.0),
        );
        if adj.x.abs() > thr * 3.0 {
            adj.x = 0.0;
        }
        if adj.y.abs() > thr * 3.0 {
            adj.y = 0.0;
        }
        let moved = Rect { min: r.min + adj, max: r.max + adj };
        let mut guides = Vec::new();
        if let Some((d, tr)) = bx {
            let x = cx.iter().map(|c| c + d).find(|x| (x - (tr.min.x)).abs() < 0.01 || (x - tr.center().x).abs() < 0.01 || (x - tr.max.x).abs() < 0.01).unwrap_or(moved.min.x);
            guides.push((v2(x, moved.min.y.min(tr.min.y)), v2(x, moved.max.y.max(tr.max.y))));
        }
        if let Some((d, tr)) = by {
            let y = cy.iter().map(|c| c + d).find(|y| (y - tr.min.y).abs() < 0.01 || (y - tr.center().y).abs() < 0.01 || (y - tr.max.y).abs() < 0.01).unwrap_or(moved.min.y);
            guides.push((v2(moved.min.x.min(tr.min.x), y), v2(moved.max.x.max(tr.max.x), y)));
        }
        (adj, guides)
    }

    pub(crate) fn snap_point(&mut self, p: V2, exclude: u64, alt: bool) -> V2 {
        if !self.snap || alt {
            self.guides.clear();
            return p;
        }
        let ex: HashSet<u64> = [exclude].into_iter().collect();
        let (xs, ys) = self.snap_targets(&ex);
        let (adj, guides) = self.snap_rect(Rect { min: p, max: p }, &xs, &ys, true);
        self.guides = guides;
        p + adj
    }
}
