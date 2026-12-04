use super::library::unique_name;
use super::*;

impl Whiteboard {
    pub fn save_board_as_template(&mut self, cx: &mut Context<Self>) {
        self.end_preview();
        self.finish_editing();
        if !self.loaded {
            self.show_toast("Your templates are still loading — try again in a moment", cx);
            return;
        }
        if self.doc().elements.is_empty() {
            self.show_toast("The board is empty — add something before saving it as a template", cx);
            return;
        }
        let t = UserTemplate::from_board(self.doc(), self.doc().name.clone());
        let (_, name, added) = self.add_user_template(t);
        self.menu = Some(Menu::Templates);
        self.show_toast(added_message(&name, added, "Saved “{}” as a template"), cx);
    }

    fn add_user_template(&mut self, mut t: UserTemplate) -> (usize, String, bool) {
        if let Some(i) = self.templates.iter().position(|old| old.same_content(&t)) {
            return (i, self.templates[i].name.clone(), false);
        }
        t.name = unique_name(&t.name, |n| self.templates.iter().any(|t| t.name == n));
        let name = t.name.clone();
        self.templates.push(t);
        self.confirm_template_delete = None;
        self.templates_changed = true;
        (self.templates.len() - 1, name, true)
    }

    pub(crate) fn close_menu(&mut self) {
        self.menu = None;
        if matches!(self.editing.as_ref().map(|e| e.target), Some(Target::TemplateName(_))) {
            self.finish_editing();
        }
    }

    pub fn use_user_template(&mut self, i: usize) {
        let Some(t) = self.templates.get(i) else { return };
        let (doc, name) = (t.board.clone(), t.name.clone());
        self.add_board_from(doc, &name);
    }

    pub(crate) fn rename_template(&mut self, i: usize, name: String) {
        let taken = |n: &str| self.templates.iter().enumerate().any(|(j, t)| j != i && t.name == n);
        if name.is_empty() || taken(&name) {
            return;
        }
        if let Some(t) = self.templates.get_mut(i).filter(|t| t.name != name) {
            t.name = name;
            self.templates_changed = true;
        }
    }

    pub fn delete_user_template(&mut self, i: usize, cx: &mut Context<Self>) {
        if i >= self.templates.len() {
            return;
        }
        if self.confirm_template_delete != Some(i) {
            self.confirm_template_delete = Some(i);
            return;
        }
        self.finish_editing();
        self.confirm_template_delete = None;
        let removed = self.templates.remove(i);
        self.templates_changed = true;
        self.show_toast(format!("Deleted template “{}”", removed.name), cx);
    }

    pub fn export_user_template(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(t) = self.templates.get(i).cloned() else { return };
        let used = storage::files_used(&t.board.elements);
        self.with_stored_files(used, cx, move |this, files, cx| {
            let name = format!("{}.template.json", web::file_stem(&t.name));
            web::download(&name, "application/json", &storage::template_to_file(&t, &files));
            this.show_toast(format!("Saved {name}"), cx);
        });
    }

    pub fn copy_template_link(&mut self, i: usize, cx: &mut Context<Self>) {
        if !web::CAN_OPEN {
            self.show_toast("Template links work in the browser build — export the template file instead", cx);
            return;
        }
        let Some(t) = self.templates.get(i) else { return };
        let link = match storage::template_link(t) {
            Ok(link) => link,
            Err(e) => {
                self.show_toast(e, cx);
                return;
            }
        };
        let url = format!("{}#template={}", web::link_base(), link.payload);
        self.copy_link(url, link.dropped_images, "Template link copied", "export the template file", cx);
    }

    pub(crate) fn import_template(&mut self, t: UserTemplate, cx: &mut Context<Self>) {
        let (_, name, added) = self.add_user_template(t);
        self.menu = Some(Menu::Templates);
        self.show_toast(added_message(&name, added, "Added “{}” to your templates"), cx);
    }

    pub(crate) fn receive_template_link(&mut self, payload: &str, cx: &mut Context<Self>) {
        match storage::template_from_link(payload) {
            Some(t) => {
                self.close_menu();
                self.finish_editing();
                self.incoming = Some(Incoming::Template(t));
            }
            None => self.show_toast("This template link is broken or incomplete", cx),
        }
    }

    pub(crate) fn receive_board_link(&mut self, payload: &str, cx: &mut Context<Self>) {
        match storage::board_from_link(payload) {
            Some(board) => {
                self.close_menu();
                self.finish_editing();
                self.incoming = Some(Incoming::Board(board));
            }
            None => self.show_toast("This board link is broken or incomplete", cx),
        }
    }

    pub fn accept_incoming(&mut self, cx: &mut Context<Self>) {
        if !self.loaded {
            return;
        }
        match self.incoming.take() {
            Some(Incoming::Template(t)) => {
                let (i, name, added) = self.add_user_template(t);
                self.use_user_template(i);
                self.show_toast(added_message(&name, added, "Added “{}” to your templates"), cx);
            }
            Some(Incoming::Board(board)) => {
                let name = board.name.clone();
                self.add_board_from(board, &name);
                self.show_toast(format!("Opened “{}” as a new board", self.doc().name), cx);
            }
            None => {}
        }
    }

    pub fn copy_board_link(&mut self, cx: &mut Context<Self>) {
        self.end_preview();
        self.finish_editing();
        if !web::CAN_OPEN {
            self.show_toast("Board links work in the browser build — save the board to a file instead", cx);
            return;
        }
        if self.doc().elements.is_empty() {
            self.show_toast("The board is empty — add something before sharing it", cx);
            return;
        }
        let link = match storage::board_link(self.doc()) {
            Ok(link) => link,
            Err(e) => {
                self.show_toast(e, cx);
                return;
            }
        };
        let url = format!("{}#board={}", web::link_base(), link.payload);
        self.copy_link(url, link.dropped_images, "Board link copied — anyone with it can open a copy", "save the board to a file", cx);
    }

    fn copy_link(&mut self, url: String, dropped: usize, done: &'static str, keep_images: &'static str, cx: &mut Context<Self>) {
        let copied = web::copy_to_clipboard(&url);
        cx.spawn(async move |this, cx| {
            let ok = copied.await;
            let _ = this.update(cx, |this, cx| {
                let done = if ok { done } else { "Copy the link from the dialog" };
                let msg = match dropped {
                    0 => done.to_string(),
                    n => format!("{done} — {n} image(s) can't travel in a link, {keep_images} to keep them"),
                };
                this.show_toast(msg, cx);
            });
        })
        .detach();
    }

    pub(crate) fn flush_templates(&mut self, cx: &mut Context<Self>) {
        if !self.templates_changed || !self.loaded || self.templates_saving {
            return;
        }
        self.templates_changed = false;
        self.templates_saving = true;
        let items = self.templates.clone();
        cx.spawn(async move |this, cx| {
            let saved = storage::save_templates(&items).await;
            let _ = this.update(cx, |this, cx| {
                this.templates_saving = false;
                if saved {
                    this.templates_save_failed = false;
                    return;
                }
                this.templates_changed = true;
                if !std::mem::replace(&mut this.templates_save_failed, true) {
                    this.show_toast("Couldn't save your templates — will keep retrying", cx);
                }
            });
        })
        .detach();
    }
}

fn added_message(name: &str, added: bool, template: &str) -> String {
    if added { template.replace("{}", name) } else { format!("“{name}” is already in your templates") }
}
