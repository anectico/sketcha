use super::*;

impl Whiteboard {
    pub fn save_board_file(&mut self, cx: &mut Context<Self>) {
        self.save_board_to_file(false, cx);
    }

    pub fn save_board_file_as(&mut self, cx: &mut Context<Self>) {
        self.save_board_to_file(true, cx);
    }

    fn save_board_to_file(&mut self, choose_location: bool, cx: &mut Context<Self>) {
        self.end_preview();
        self.finish_editing();
        let uid = self.doc().uid.clone();
        let used = storage::files_used(&self.doc().elements);
        self.with_stored_files(used, cx, move |this, files, cx| {
            let Some(doc) = this.boards.iter().find(|b| b.uid == uid) else { return };
            let name = format!("{}.board.json", web::file_stem(&doc.name));
            let data = storage::board_to_file(doc, &files);
            if !web::can_save_in_place() {
                web::download(&name, "application/json", &data);
                if this.boards.len() == 1 {
                    this.record_backup(cx);
                }
                this.show_toast(format!("Saved {name}"), cx);
                return;
            }
            let saving = web::save_in_place(&uid, &name, &data, choose_location);
            cx.spawn(async move |this, cx| {
                let outcome = saving.await;
                let _ = this.update(cx, |this, cx| match outcome {
                    web::FileSave::Saved(file) => {
                        if this.boards.len() == 1 {
                            this.record_backup(cx);
                        }
                        this.show_toast(format!("Saved to {file}"), cx)
                    }
                    web::FileSave::Cancelled => {}
                    web::FileSave::Failed => {
                        web::download(&name, "application/json", &data);
                        this.show_toast(format!("Couldn't write to the file — downloaded {name} instead"), cx);
                    }
                });
            })
            .detach();
        });
    }

    pub fn backup_all(&mut self, cx: &mut Context<Self>) {
        self.end_preview();
        self.finish_editing();
        let used = storage::files_used(self.boards.iter().flat_map(|b| &b.elements));
        self.with_stored_files(used, cx, |this, files, cx| {
            web::download("sketcha-backup.json", "application/json", &storage::boards_to_file(&this.boards, &files));
            this.record_backup(cx);
            let n = this.boards.len();
            this.show_toast(if n == 1 { "Backed up 1 board".to_string() } else { format!("Backed up {n} boards") }, cx);
        });
    }

    fn record_backup(&mut self, cx: &mut Context<Self>) {
        let now = web::now_ms();
        self.last_backup = Some(now);
        cx.spawn(async move |_, _| storage::save_last_backup(now).await).detach();
    }

    pub(crate) fn backup_reminder(&self) -> Option<String> {
        const DAY_MS: f64 = 86_400_000.0;
        const REMIND_AFTER_DAYS: f64 = 7.0;
        const REMIND_UNPROTECTED_AFTER_DAYS: f64 = 3.0;
        let last = self.last_backup?;
        if self.boards.iter().all(|b| b.elements.is_empty()) {
            return None;
        }
        let days = ((web::now_ms() - last) / DAY_MS).floor();
        let due_after = if self.storage_protected { REMIND_AFTER_DAYS } else { REMIND_UNPROTECTED_AFTER_DAYS };
        if days < due_after {
            return None;
        }
        if !self.storage_protected {
            return Some("This browser may clear your boards".into());
        }
        Some(if days == 1.0 { "No backup for 1 day".into() } else { format!("No backup for {days} days") })
    }

    pub(crate) fn with_stored_files(
        &mut self,
        used: HashSet<String>,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Files, &mut Context<Self>) + 'static,
    ) {
        let mut files = Files::new();
        let mut unloaded = Vec::new();
        for id in used {
            match self.files.get(&id) {
                Some(url) => {
                    files.insert(id, url.clone());
                }
                None => unloaded.push(id),
            }
        }
        cx.spawn(async move |this, cx| {
            let mut missing = 0;
            for id in unloaded {
                match storage::load_file(&id).await {
                    Some(url) => {
                        files.insert(id, url);
                    }
                    None => missing += 1,
                }
            }
            let _ = this.update(cx, |this, cx| {
                then(this, files, cx);
                if missing > 0 {
                    this.show_toast(format!("{missing} image(s) couldn't be read and were left out"), cx);
                }
            });
        })
        .detach();
    }

    pub fn open_board_file(&mut self, cx: &mut Context<Self>) {
        if !web::CAN_OPEN {
            self.show_toast("Opening files works in the browser build", cx);
            return;
        }
        let picked = web::pick_file(".json,application/json");
        cx.spawn(async move |this, cx| {
            let Some(text) = picked.await else { return };
            let _ = this.update(cx, |this, cx| {
                let before = this.boards.len();
                this.import_board_text(&text, cx);
                if this.boards.len() == before + 1 {
                    web::link_opened_file(&this.boards[before].uid);
                }
            });
        })
        .detach();
    }

    pub(crate) fn import_board_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if !self.loaded {
            self.show_toast("Your boards are still loading — open the file again in a moment", cx);
            return;
        }
        match storage::read_import(text) {
            Ok((imported, files)) => {
                self.adopt_files(files, cx);
                match imported {
                    storage::Imported::Boards(docs) => self.open_imported_boards(docs, cx),
                    storage::Imported::Template(t) => self.import_template(t, cx),
                }
            }
            Err(e) => self.show_toast(format!("Couldn't open file: {e}"), cx),
        }
    }

    fn adopt_files(&mut self, files: Files, cx: &mut Context<Self>) {
        for (id, url) in files {
            if self.files.contains_key(&id) {
                continue;
            }
            let (k, u) = (id.clone(), url.clone());
            cx.spawn(async move |this, cx| {
                let stored = storage::save_file_if_new(&k, &u).await;
                let _ = this.update(cx, |this, cx| match stored {
                    storage::Stored::Saved => {}
                    storage::Stored::Conflict => {
                        this.files.remove(&k);
                        this.images.remove(&k);
                        cx.notify();
                    }
                    storage::Stored::Failed => this.show_toast("Couldn't store an image — use Backup all", cx),
                });
            })
            .detach();
            if matches!(self.images.get(&id), Some(ImgState::Missing)) {
                self.images.remove(&id);
            }
            self.files.insert(id, url);
        }
    }

    fn open_imported_boards(&mut self, docs: Vec<Doc>, cx: &mut Context<Self>) {
        self.leave_board();
        let n = docs.len();
        let first = docs[0].name.clone();
        let now = web::now_ms();
        for d in &docs {
            self.last_version.insert(d.uid.clone(), now);
        }
        self.boards.extend(docs);
        self.active = self.boards.len() - n;
        self.save();
        let msg = if n == 1 { format!("Opened “{first}”") } else { format!("Opened {n} boards") };
        self.show_toast(msg, cx);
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
                None if cfg!(target_family = "wasm") => this.show_toast("PNG export failed — the board may be too large, try SVG", cx),
                None => this.show_toast("PNG export works in the browser build — use SVG here", cx),
            });
        })
        .detach();
    }
}
