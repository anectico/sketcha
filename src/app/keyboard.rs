use super::*;

impl Whiteboard {
    pub fn on_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let m = k.modifiers;
        let cmd = m.platform || m.control;
        let key = k.key.as_str();

        if let Some(p) = &self.present {
            let i = p.index as isize;
            let last = p.frames.len() as isize - 1;
            match key {
                "escape" => self.stop_presenting(),
                "right" | "down" | "space" | "pagedown" | "enter" => self.go_to_slide(i + 1, true, cx),
                "left" | "up" | "pageup" | "backspace" => self.go_to_slide(i - 1, true, cx),
                "home" => self.go_to_slide(0, true, cx),
                "end" => self.go_to_slide(last, true, cx),
                _ => return,
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.preview.is_some() {
            match key {
                "escape" => self.end_preview(),
                "0" if cmd => self.reset_zoom(),
                "=" | "+" if cmd => self.zoom_center(1.2),
                "-" if cmd => self.zoom_center(1.0 / 1.2),
                _ => return,
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if key == "escape" && self.menu.is_some() {
            self.menu = None;
            cx.stop_propagation();
            cx.notify();
            return;
        }

        if let Some(ed) = &self.editing {
            let target = ed.target;
            let is_code = matches!(target, Target::Text(id) if self.get(id).is_some_and(|e| e.shape == Shape::Code));
            let is_name = matches!(target, Target::BoardName(_) | Target::LayerName(_))
                || matches!(target, Target::Text(id) if self.get(id).is_some_and(|e| e.shape == Shape::Frame));
            match key {
                "escape" => self.finish_editing(),
                "enter" if is_name || cmd => self.finish_editing(),
                "enter" if matches!(target, Target::Cell(..)) && !m.shift => self.move_cell(1, 0, true),
                "enter" => {
                    let indent = if is_code {
                        let t = self.edit_text().unwrap();
                        let (l, _) = t.line_col(ed.caret);
                        let line = t.slice(t.lines()[l].clone());
                        line.chars().take_while(|c| *c == ' ').collect::<String>()
                    } else {
                        String::new()
                    };
                    self.insert_text(&format!("\n{indent}"));
                }
                "tab" if matches!(target, Target::Cell(..)) => {
                    self.move_cell(0, if m.shift { -1 } else { 1 }, !m.shift)
                }
                "tab" if is_code => self.insert_text("    "),
                "backspace" => self.delete_back(m.alt || cmd),
                "delete" => self.delete_forward(),
                "left" | "right" | "up" | "down" | "home" | "end" => self.move_caret(key, m.shift, m.alt),
                "a" if cmd => {
                    let n = self.edit_text().map_or(0, |t| t.len());
                    let ed = self.editing.as_mut().unwrap();
                    (ed.anchor, ed.caret) = (0, n);
                }
                "b" if cmd => {
                    let bold = !self.current_mark().unwrap_or_default().bold;
                    self.apply_mark(|mk| mk.bold = bold);
                }
                "h" if cmd && m.shift => {
                    let on = self.current_mark().unwrap_or_default().highlight.is_none();
                    self.apply_mark(|mk| mk.highlight = on.then_some(0xffec99));
                }
                "c" | "x" if cmd => {
                    let sel = ed.sel();
                    if let Some(t) = self.edit_text() {
                        if !sel.is_empty() {
                            cx.write_to_clipboard(ClipboardItem::new_string(t.slice(sel)));
                            if key == "x" {
                                self.delete_back(false);
                            }
                        }
                    }
                }
                #[cfg(not(target_family = "wasm"))]
                "v" if cmd => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                        self.insert_text(&text);
                    }
                }
                "z" | "y" if cmd => {
                    let redo = key == "y" || m.shift;
                    self.finish_editing();
                    if redo { self.redo() } else { self.undo() }
                }
                _ => return,
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }

        if cmd {
            match key {
                "z" if m.shift => self.redo(),
                "z" => self.undo(),
                "y" => self.redo(),
                "a" => {
                    let doc = self.doc();
                    self.selected = doc.elements.iter().filter(|e| doc.is_editable(e)).map(|e| e.id).collect()
                }
                "d" => self.duplicate(self.selected_elements(), v2(12., 12.)),
                "c" | "x" if !self.selected.is_empty() => {
                    self.clipboard = self.selected_elements();
                    cx.write_to_clipboard(ClipboardItem::new_string(CLIP_MARKER.to_string()));
                    if key == "x" {
                        self.delete_selected();
                    }
                }
                #[cfg(not(target_family = "wasm"))]
                "v" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                        self.paste_text(&text);
                    }
                }
                "b" => {
                    let bold = !self
                        .selected_elements()
                        .first()
                        .is_some_and(|e| e.text.marks.first().is_some_and(|m| m.bold));
                    self.apply_mark(|mk| mk.bold = bold);
                }
                "g" if m.shift => self.ungroup_selected(),
                "g" => self.group_selected(),
                "enter" if m.shift => self.start_presenting(cx),
                "'" => self.snap = !self.snap,
                "s" if m.shift => self.backup_all(cx),
                "s" => self.save_board_file(cx),
                "o" => self.open_board_file(cx),
                "e" if m.shift => self.export_image(true, _window, cx),
                "0" => self.reset_zoom(),
                "=" | "+" => self.zoom_center(1.2),
                "-" => self.zoom_center(1.0 / 1.2),
                _ => return,
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }

        let nudge = if m.shift { 10.0 } else { 1.0 };
        let digit_tool = key.parse::<usize>().ok().and_then(|d| match d {
            0 => Some(Tool::Eraser),
            d => Tool::ALL.get(d).copied(),
        });
        match key {
            "d" if m.alt && m.shift => self.set_dark(!self.dark),
            "f5" => self.start_presenting(cx),
            "space" => self.space_down = true,
            "delete" | "backspace" => self.delete_selected(),
            "escape" => {
                self.selected.clear();
                self.set_tool(Tool::Select);
            }
            "enter" => {
                if let [id] = self.selected.as_slice() {
                    let id = *id;
                    match self.get(id).map(|e| e.shape) {
                        Some(Shape::Text | Shape::Code | Shape::Math | Shape::Frame) => self.start_editing(Target::Text(id), false),
                        Some(Shape::Table) => self.start_editing(Target::Cell(id, 0, 0), false),
                        _ => {}
                    }
                }
            }
            "left" | "right" | "up" | "down" if !self.selected.is_empty() => {
                let d = match key {
                    "left" => v2(-nudge, 0.),
                    "right" => v2(nudge, 0.),
                    "up" => v2(0., -nudge),
                    _ => v2(0., nudge),
                };
                self.begin();
                let sel = self.selected.clone();
                for el in self.doc_mut().elements.iter_mut().filter(|e| sel.contains(&e.id)) {
                    el.translate(d);
                }
                self.commit();
            }
            _ => match Tool::from_key(key).or(digit_tool) {
                Some(t) => self.set_tool(t),
                None => return,
            },
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub fn on_key_up(&mut self, ev: &KeyUpEvent, cx: &mut Context<Self>) {
        if ev.keystroke.key == "space" {
            self.space_down = false;
            cx.notify();
        }
    }
}
