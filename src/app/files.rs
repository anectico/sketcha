use super::*;

impl Whiteboard {
    pub fn save_board_file(&mut self, cx: &mut Context<Self>) {
        self.finish_editing();
        let name = format!("{}.board.json", web::file_stem(&self.doc().name));
        web::download(&name, "application/json", &storage::board_to_file(self.doc(), &self.files));
        self.show_toast(format!("Saved {name}"), cx);
    }

    pub fn backup_all(&mut self, cx: &mut Context<Self>) {
        self.finish_editing();
        web::download("ex-concept-backup.json", "application/json", &storage::boards_to_file(&self.boards, &self.files));
        self.show_toast(format!("Backed up {} boards", self.boards.len()), cx);
    }

    pub fn open_board_file(&mut self, cx: &mut Context<Self>) {
        if !web::CAN_OPEN {
            self.show_toast("Opening files works in the browser build", cx);
            return;
        }
        let picked = web::pick_file(".json,application/json");
        cx.spawn(async move |this, cx| {
            let Some(text) = picked.await else { return };
            let _ = this.update(cx, |this, cx| match storage::boards_from_file(&text) {
                Ok((docs, files)) => {
                    for (id, url) in files {
                        if !this.files.contains_key(&id) {
                            let (k, u) = (id.clone(), url.clone());
                            cx.spawn(async move |this, cx| {
                                if !storage::save_file_if_new(&k, &u).await {
                                    let _ = this.update(cx, |this, cx| {
                                        this.files.remove(&k);
                                        this.images.remove(&k);
                                        cx.notify();
                                    });
                                }
                            })
                            .detach();
                            if matches!(this.images.get(&id), Some(ImgState::Missing)) {
                                this.images.remove(&id);
                            }
                            this.files.insert(id, url);
                        }
                    }
                    this.leave_board();
                    let n = docs.len();
                    let first = docs[0].name.clone();
                    this.boards.extend(docs);
                    this.active = this.boards.len() - n;
                    this.save();
                    let msg = if n == 1 { format!("Opened “{first}”") } else { format!("Opened {n} boards") };
                    this.show_toast(msg, cx);
                }
                Err(e) => this.show_toast(format!("Couldn't open file: {e}"), cx),
            });
        })
        .detach();
    }

    pub fn export_image(&mut self, png: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_editing();
        let only = (!self.selected.is_empty()).then(|| self.selected.clone());
        let mut metrics = crate::ui::WindowMeasure(window);
        let Some(ex) = crate::render::svg::export(self.doc(), only.as_deref(), &self.math, &self.files, &mut metrics) else {
            self.show_toast("Nothing to export — the board is empty", cx);
            return;
        };
        let what = if only.is_some() { format!("{} selected", ex.count) } else { "board".to_string() };
        let stem = web::file_stem(&self.doc().name);
        if !png {
            web::download(&format!("{stem}.svg"), "image/svg+xml", &ex.svg);
            self.show_toast(format!("Exported {what} as SVG"), cx);
            return;
        }
        let task = web::png_from_svg(&ex.svg, ex.width, ex.height, 2.0);
        cx.spawn(async move |this, cx| {
            let bytes = task.await;
            let _ = this.update(cx, |this, cx| match bytes {
                Some(b) => {
                    web::download_bin(&format!("{stem}.png"), "image/png", &b);
                    this.show_toast(format!("Exported {what} as PNG"), cx);
                }
                None => this.show_toast("PNG export works in the browser build — use SVG here", cx),
            });
        })
        .detach();
    }
}
