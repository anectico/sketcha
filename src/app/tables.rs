use super::*;

impl Whiteboard {
    pub fn table_target(&self) -> Option<(u64, Option<(usize, usize)>)> {
        if let Some(Editing { target: Target::Cell(id, r, c), .. }) = &self.editing {
            return Some((*id, Some((*r, *c))));
        }
        match self.selected.as_slice() {
            [id] if self.get(*id).is_some_and(|e| e.shape == Shape::Table) => Some((*id, None)),
            _ => None,
        }
    }

    pub fn table_op(&mut self, op: &str) {
        let Some((id, cell)) = self.table_target() else { return };
        let Some(el) = self.get(id) else { return };
        let fs = el.style.font_size;
        let before = el.table.clone();
        let editing_snapshot = self.editing.as_mut().and_then(|ed| ed.snapshot.take());
        let snap = editing_snapshot.unwrap_or_else(|| self.snapshot());
        let Some(t) = self.get_mut(id).and_then(|e| e.table.as_mut()) else {
            if let Some(ed) = &mut self.editing {
                ed.snapshot = Some(snap);
            }
            return;
        };
        let (r, c) = cell.unwrap_or((t.rows.len() - 1, t.cols.len() - 1));
        match op {
            "row+" => t.add_row(r + 1, fs),
            "col+" => t.add_col(c + 1),
            "row-" => t.remove_row(r),
            "col-" => t.remove_col(c),
            "header" => t.header = !t.header,
            _ => {}
        }
        let (rows, cols) = (t.rows.len(), t.cols.len());
        if before.as_ref() == Some(&*t) {
            if let Some(ed) = &mut self.editing {
                ed.snapshot = Some(snap);
            }
            return;
        }
        self.push_undo(snap);
        let after = self.snapshot();
        if let Some(ed) = &mut self.editing {
            ed.snapshot = Some(after);
            if let Target::Cell(_, r, c) = &mut ed.target {
                *r = (*r).min(rows - 1);
                *c = (*c).min(cols - 1);
                if matches!(op, "row-" | "col-") {
                    ed.caret = 0;
                    ed.anchor = 0;
                }
            }
        }
        self.update_bindings();
    }
}
