use super::*;

impl Whiteboard {
    pub fn leave_board(&mut self) {
        self.end_preview();
        self.stop_presenting();
        self.menu = None;
        self.history.clear();
        self.history_uid.clear();
        self.history_loading = false;
        if self.side == Some(Side::History) {
            self.side = None;
        }
        self.finish_editing();
        self.selected.clear();
        self.cancel_drag();
        self.cache.clear();
        self.invalidate_math();
        self.confirm_close = None;
    }

    pub fn switch_board(&mut self, i: usize) {
        if i != self.active && i < self.boards.len() {
            self.leave_board();
            self.active = i;
            self.dirty = true;
        }
    }

    pub fn close_board(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.boards.len() < 2 || i >= self.boards.len() {
            return;
        }
        if !self.boards[i].elements.is_empty() && self.confirm_close != Some(i) {
            self.confirm_close = Some(i);
            return;
        }
        self.leave_board();
        let removed = self.boards.remove(i);
        if self.active >= i && self.active > 0 {
            self.active -= 1;
        }
        self.save();
        let uid = removed.uid;
        web::unlink_file(&uid);
        self.edited.remove(&uid);
        self.last_version.remove(&uid);
        cx.spawn(async move |_, _| storage::delete_history(&uid).await).detach();
    }

    pub fn perf_board(&mut self) {
        self.leave_board();
        let doc = crate::content::demo::perf_board(10_000);
        self.last_version.insert(doc.uid.clone(), web::now_ms());
        self.boards.push(doc);
        self.active = self.boards.len() - 1;
        self.save();
    }
}
