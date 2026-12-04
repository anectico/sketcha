use super::*;

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn word_start_before(t: &RichText, at: usize) -> usize {
    let mut i = at.min(t.len());
    while i > 0 && !is_word_char(t.chars[i - 1]) {
        i -= 1;
    }
    while i > 0 && is_word_char(t.chars[i - 1]) {
        i -= 1;
    }
    i
}

fn word_end_after(t: &RichText, at: usize) -> usize {
    let mut i = at.min(t.len());
    while i < t.len() && !is_word_char(t.chars[i]) {
        i += 1;
    }
    while i < t.len() && is_word_char(t.chars[i]) {
        i += 1;
    }
    i
}

fn word_delete_start(t: &RichText, at: usize) -> usize {
    let at = at.min(t.len());
    match t.chars[..at].iter().rposition(|c| *c == '\n') {
        Some(newline) if newline + 1 == at => newline,
        Some(newline) => word_start_before(t, at).max(newline + 1),
        None => word_start_before(t, at),
    }
}

fn word_delete_end(t: &RichText, at: usize) -> usize {
    let at = at.min(t.len());
    match t.chars[at..].iter().position(|c| *c == '\n') {
        Some(0) => at + 1,
        Some(offset) => word_end_after(t, at).min(at + offset),
        None => word_end_after(t, at),
    }
}

impl Whiteboard {
    pub fn edit_text(&self) -> Option<&RichText> {
        let ed = self.editing.as_ref()?;
        match ed.target {
            Target::Text(id) => self.get(id).map(|e| &e.text),
            Target::Cell(id, r, c) => self.get(id)?.table.as_ref()?.cells.get(r)?.get(c),
            Target::BoardName(_) | Target::LayerName(_) | Target::TemplateName(_) => Some(&ed.buffer),
        }
    }

    pub(crate) fn edit_text_mut(&mut self) -> Option<&mut RichText> {
        let target = self.editing.as_ref()?.target;
        match target {
            Target::Text(id) => self.get_mut(id).map(|e| &mut e.text),
            Target::Cell(id, r, c) => self.get_mut(id)?.table.as_mut()?.cells.get_mut(r)?.get_mut(c),
            Target::BoardName(_) | Target::LayerName(_) | Target::TemplateName(_) => Some(&mut self.editing.as_mut()?.buffer),
        }
    }

    pub fn start_editing(&mut self, target: Target, is_new: bool) {
        self.finish_editing();
        let snapshot = match target {
            Target::Text(_) | Target::Cell(..) => Some(self.snapshot()),
            _ => None,
        };
        let buffer = match target {
            Target::BoardName(i) => RichText::from(self.boards.get(i).map_or("", |b| b.name.as_str())),
            Target::LayerName(id) => RichText::from(self.doc().layer(id).map_or("", |l| l.name.as_str())),
            Target::TemplateName(i) => RichText::from(self.templates.get(i).map_or("", |t| t.name.as_str())),
            _ => RichText::default(),
        };
        if let Target::Text(id) | Target::Cell(id, ..) = target {
            self.selected = vec![id];
        }
        self.editing = Some(Editing { target, caret: 0, anchor: 0, is_new, typing: None, buffer, snapshot, composition: None });
        let n = self.edit_text().map_or(0, |t| t.len());
        let ed = self.editing.as_mut().unwrap();
        ed.caret = n;
        ed.anchor = if target.is_name() { 0 } else { n };
    }

    pub(crate) fn end_text_editing(&mut self) {
        if matches!(self.drag, Drag::TextSelect) {
            self.drag = Drag::None;
        }
        self.finish_editing();
    }

    pub fn finish_editing(&mut self) {
        let Some(ed) = self.editing.take() else { return };
        match ed.target {
            Target::Text(id) => {
                let Some(el) = self.get(id) else { return };
                let blank = el.text.is_blank();
                let shape = el.shape;
                let content = el.text.to_string();
                if shape == Shape::Frame {
                    if blank {
                        self.get_mut(id).unwrap().text = RichText::from("Frame");
                    }
                    if let Some(snap) = ed.snapshot {
                        self.push_edit_undo(snap, id);
                    }
                    self.dirty = true;
                    return;
                }
                if blank {
                    self.doc_mut().elements.retain(|e| e.id != id);
                    self.selected.retain(|s| *s != id);
                    if let Some(snap) = ed.snapshot.filter(|_| !ed.is_new) {
                        self.push_undo(snap);
                    }
                    self.update_bindings();
                    return;
                }
                if shape == Shape::Text && content.contains('|') {
                    if let Some((rows, header)) = parse_table(&content) {
                        let el = self.get_mut(id).unwrap();
                        let fs = (el.style.font_size * 0.8).max(14.0);
                        el.style.font_size = fs;
                        el.shape = Shape::Table;
                        el.table = Some(Table::from_rows(rows, header, fs));
                        el.text = RichText::default();
                    }
                }
                if let Some(snap) = ed.snapshot {
                    self.push_edit_undo(snap, id);
                }
            }
            Target::Cell(id, ..) => {
                if let Some(snap) = ed.snapshot {
                    self.push_edit_undo(snap, id);
                }
            }
            Target::BoardName(i) => {
                if let Some(board) = self.boards.get_mut(i).filter(|_| !ed.buffer.is_blank()) {
                    board.name = ed.buffer.to_string().trim().to_string();
                }
            }
            Target::TemplateName(i) => {
                let name = ed.buffer.to_string().trim().to_string();
                self.rename_template(i, name);
                return;
            }
            Target::LayerName(id) => {
                let name = ed.buffer.to_string().trim().to_string();
                let renamed = !name.is_empty() && self.doc().layer(id).is_some_and(|l| l.name != name);
                if renamed {
                    let snap = self.snapshot();
                    if let Some(l) = self.doc_mut().layers.iter_mut().find(|l| l.id == id) {
                        l.name = name;
                    }
                    self.push_undo(snap);
                }
            }
        }
        self.dirty = true;
        self.update_bindings();
    }

    fn push_edit_undo(&mut self, snap: Snapshot, id: u64) {
        let unchanged = snap
            .elements
            .iter()
            .find(|e| e.id == id)
            .zip(self.get(id))
            .is_some_and(|(before, now)| {
                before.shape == now.shape && before.text == now.text && before.table == now.table && before.style == now.style
            });
        if !unchanged {
            self.push_undo(snap);
        }
    }

    pub(crate) fn insert_text(&mut self, s: &str) {
        let Some(ed) = &self.editing else { return };
        let (sel, caret, typing) = (ed.sel(), ed.caret, ed.typing);
        let Some(t) = self.edit_text_mut() else { return };
        let mark = typing.unwrap_or_else(|| {
            if sel.is_empty() { t.mark_at(caret) } else { t.marks.get(sel.start).copied().unwrap_or_default() }
        });
        t.delete(sel.clone());
        let c = t.insert(sel.start, s, mark);
        let ed = self.editing.as_mut().unwrap();
        ed.caret = c;
        ed.anchor = c;
        self.dirty = true;
    }

    pub(crate) fn delete_back(&mut self, word: bool) {
        let Some(ed) = &self.editing else { return };
        let (mut sel, caret) = (ed.sel(), ed.caret);
        let Some(t) = self.edit_text_mut() else { return };
        if sel.is_empty() {
            if caret == 0 {
                return;
            }
            let start = if word { word_delete_start(t, caret) } else { t.prev_cluster(caret) };
            sel = start..caret;
        }
        t.delete(sel.clone());
        let ed = self.editing.as_mut().unwrap();
        ed.caret = sel.start;
        ed.anchor = sel.start;
        ed.typing = None;
        self.dirty = true;
    }

    pub(crate) fn delete_forward(&mut self, word: bool) {
        let Some(ed) = &self.editing else { return };
        let (mut sel, caret) = (ed.sel(), ed.caret);
        let Some(t) = self.edit_text_mut() else { return };
        if sel.is_empty() {
            if caret >= t.len() {
                return;
            }
            sel = caret..if word { word_delete_end(t, caret) } else { t.next_cluster(caret) };
        }
        t.delete(sel.clone());
        let ed = self.editing.as_mut().unwrap();
        ed.caret = sel.start;
        ed.anchor = sel.start;
        ed.typing = None;
        self.dirty = true;
    }

    pub(crate) fn outdent_line(&mut self) {
        let Some(ed) = &self.editing else { return };
        let (caret, anchor) = (ed.caret, ed.anchor);
        let Some(t) = self.edit_text_mut() else { return };
        let start = t.index_at(t.line_col(caret).0, 0);
        let n = t.chars[start..].iter().take(4).take_while(|c| **c == ' ').count();
        if n == 0 {
            return;
        }
        t.delete(start..start + n);
        let shift = |i: usize| if i >= start + n { i - n } else { i.min(start) };
        let ed = self.editing.as_mut().unwrap();
        ed.caret = shift(caret);
        ed.anchor = shift(anchor);
        self.dirty = true;
    }

    pub(crate) fn move_caret(&mut self, key: &str, extend: bool, word: bool) {
        let Some(t) = self.edit_text() else { return };
        let t = t.clone();
        let ed = self.editing.as_mut().unwrap();
        let sel = ed.sel();
        let (line, col) = t.line_col(ed.caret);
        let mut c = ed.caret;
        match key {
            "left" if !extend && !sel.is_empty() => c = sel.start,
            "right" if !extend && !sel.is_empty() => c = sel.end,
            "left" if word => c = word_start_before(&t, c),
            "right" if word => c = word_end_after(&t, c),
            "left" => c = t.prev_cluster(c),
            "right" => c = t.next_cluster(c),
            "up" => c = if line == 0 { 0 } else { t.index_at(line - 1, col) },
            "down" => c = if line + 1 >= t.lines().len() { t.len() } else { t.index_at(line + 1, col) },
            "home" => c = t.index_at(line, 0),
            "end" => c = t.index_at(line, usize::MAX),
            "top" => c = 0,
            "bottom" => c = t.len(),
            _ => {}
        }
        ed.caret = c;
        if !extend {
            ed.anchor = c;
        }
        ed.typing = None;
    }

    pub(crate) fn move_cell(&mut self, dr: isize, dc: isize, grow: bool) {
        let Some(Editing { target: Target::Cell(id, r, c), .. }) = self.editing else { return };
        let Some(fs) = self.get(id).filter(|e| e.table.is_some()).map(|e| e.style.font_size) else {
            self.editing = None;
            return;
        };
        let snap = self.editing.take().and_then(|ed| ed.snapshot);
        let Some(t) = self.get_mut(id).and_then(|e| e.table.as_mut()) else { return };
        let (rows, cols) = (t.rows.len() as isize, t.cols.len() as isize);
        let mut idx = r as isize * cols + c as isize;
        if dc != 0 {
            idx += dc;
        } else {
            idx += dr * cols;
        }
        if idx >= rows * cols && grow {
            t.add_row(rows as usize, fs);
        }
        let rows = t.rows.len() as isize;
        let idx = if idx >= rows * cols { r as isize * cols + c as isize } else { idx.max(0) };
        let (nr, nc) = ((idx / cols) as usize, (idx % cols) as usize);
        self.start_editing(Target::Cell(id, nr, nc), false);
        if let Some(ed) = self.editing.as_mut() {
            ed.snapshot = snap;
            ed.anchor = 0;
        }
    }

    pub fn text_frame(&self, target: Target) -> Option<(V2, &'static str, f32)> {
        match target {
            Target::Text(id) => {
                let el = self.get(id)?;
                Some(match el.shape {
                    Shape::Code => (el.points[0] + v2(CODE_PAD, CODE_PAD), MONO_FONT, el.style.font_size),
                    Shape::Math => (el.math_editor_rect().min + v2(12., 8.), MONO_FONT, MATH_SRC_FS),
                    Shape::Frame => (el.frame_label_rect().min + v2(2., 0.), UI_FONT, FRAME_LABEL_FS),
                    _ => (el.points[0], HAND_FONT, el.style.font_size),
                })
            }
            Target::Cell(id, r, c) => {
                let el = self.get(id)?;
                let o = el.points[0] + el.table.as_ref()?.cell_origin(r, c) + v2(CELL_PAD_X, CELL_PAD_Y);
                Some((o, HAND_FONT, el.style.font_size))
            }
            _ => None,
        }
    }

    pub(crate) fn caret_at_point(&self, w: V2, window: &Window) -> Option<usize> {
        let target = self.editing.as_ref()?.target;
        let (origin, family, fs) = self.text_frame(target)?;
        let t = self.edit_text()?;
        let lines = t.lines();
        let li = (((w.y - origin.y) / (fs * TEXT_LINE_HEIGHT)).floor().max(0.0) as usize).min(lines.len() - 1);
        let line = &lines[li];
        let s: String = t.slice(line.clone());
        if s.is_empty() {
            return Some(line.start);
        }
        let header_cell = matches!(target, Target::Cell(id, 0, _) if self.get(id).and_then(|e| e.table.as_ref()).is_some_and(|tb| tb.header));
        let mut runs: Vec<TextRun> = Vec::new();
        let mut last_bold = None;
        for i in line.clone() {
            let bold = header_cell || t.marks[i].bold;
            let len = t.chars[i].len_utf8();
            match runs.last_mut() {
                Some(run) if last_bold == Some(bold) => run.len += len,
                _ => {
                    let mut f = font(family);
                    if bold {
                        f.weight = gpui::FontWeight::BOLD;
                    }
                    runs.push(TextRun {
                        len,
                        font: f,
                        color: gpui::black(),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    });
                    last_bold = Some(bold);
                }
            }
        }
        let shaped = window.text_system().shape_line(SharedString::from(s.clone()), px(fs), &runs, None);
        let byte = shaped.closest_index_for_x(px(w.x - origin.x));
        Some(line.start + s.char_indices().take_while(|(i, _)| *i < byte).count())
    }

    pub(crate) fn inside_edit(&self, w: V2) -> bool {
        match self.editing.as_ref().map(|e| e.target) {
            Some(Target::Text(id)) => self.get(id).is_some_and(|e| {
                if e.shape == Shape::Frame {
                    return e.frame_label_rect().inflate(4.0).contains(w);
                }
                e.bounds().inflate(4.0).contains(w) || (e.shape == Shape::Math && e.math_editor_rect().contains(w))
            }),
            Some(Target::Cell(id, r, c)) => self.get(id).is_some_and(|e| {
                let Some(t) = e.table.as_ref().filter(|t| r < t.rows.len() && c < t.cols.len()) else { return false };
                let o = e.points[0] + t.cell_origin(r, c);
                Rect { min: o, max: o + v2(t.cols[c], t.rows[r]) }.contains(w)
            }),
            _ => false,
        }
    }

    pub(crate) fn start_text(&mut self, at: V2, code: bool) {
        self.start_block(at, if code { Shape::Code } else { Shape::Text });
    }

    pub(crate) fn start_block(&mut self, at: V2, shape: Shape) {
        let mut style = self.style;
        if style.stroke == 0xffd43b {
            style.stroke = 0x1e1e1e;
        }
        match shape {
            Shape::Code => style.font_size = style.font_size.min(16.0),
            Shape::Math => style.font_size = style.font_size.max(28.0),
            _ => {}
        }
        let origin = if shape == Shape::Text { at - v2(0., style.font_size * 0.65) } else { at };
        let id = self.add(shape, vec![origin], style);
        self.start_editing(Target::Text(id), true);
        if let Some(ed) = &mut self.editing {
            ed.snapshot.as_mut().unwrap().elements.retain(|e| e.id != id);
        }
        self.tool = Tool::Select;
    }

    pub(crate) fn create_table(&mut self, at: V2, table: Table) -> u64 {
        self.begin();
        let mut style = self.style;
        style.font_size = style.font_size.min(18.0);
        if style.stroke == 0xffd43b {
            style.stroke = 0x1e1e1e;
        }
        let id = self.add(Shape::Table, vec![at], style);
        self.get_mut(id).unwrap().table = Some(table);
        self.selected = vec![id];
        self.commit();
        id
    }

    pub(crate) fn live_composition(&self) -> Option<(usize, usize)> {
        let ed = self.editing.as_ref()?;
        let (start, end) = ed.composition?;
        let len = self.edit_text()?.len();
        (ed.caret == end && ed.anchor == end && start <= end && end <= len).then_some((start, end))
    }

    fn select_input_range(&mut self, range: Option<Range<usize>>) {
        let marked = self.live_composition();
        if let Some(ed) = self.editing.as_mut() {
            ed.composition = None;
        }
        let Some(t) = self.edit_text() else { return };
        let chars = range.map(|r| (t.utf16_to_char(r.start), t.utf16_to_char(r.end))).or(marked);
        if let (Some((a, b)), Some(ed)) = (chars, self.editing.as_mut()) {
            (ed.anchor, ed.caret) = (a, b);
        }
    }

    pub(crate) fn paste_into_editor(&mut self, text: &str) {
        let Some(ed) = &self.editing else { return };
        if text == CLIP_MARKER {
            return;
        }
        let is_name = ed.target.is_name()
            || matches!(ed.target, Target::Text(id) if self.get(id).is_some_and(|e| e.shape == Shape::Frame));
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        self.insert_text(if is_name { text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("") } else { &text });
    }

    pub(crate) fn paste_text(&mut self, text: &str) {
        if text != CLIP_MARKER && !self.active_layer_editable() {
            return;
        }
        let at = self.view().to_world(self.cursor);
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let text = normalized.as_str();
        if text == CLIP_MARKER {
            let origin = self.clipboard.iter().map(|e| e.bounds()).reduce(|a, c| a.union(&c));
            let offset = origin.map_or(v2(24., 24.), |b| at - b.min);
            let from_this_board =
                self.clipboard.iter().all(|e| self.get(e.id).is_some_and(|c| c.layer == e.layer && c.points == e.points));
            self.duplicate(self.clipboard.clone(), offset, from_this_board);
        } else if let Some(src) = crate::math::strip_math_delims(text) {
            self.start_block(at, Shape::Math);
            self.insert_text(src);
            self.finish_editing();
        } else if let Some((rows, header)) = parse_table(text) {
            let fs = self.style.font_size.min(18.0);
            self.create_table(at, Table::from_rows(rows, header, fs));
        } else if !text.trim().is_empty() {
            let looks_like_code = text.contains('{') || text.contains(';') || text.contains("def ");
            self.start_text(at, looks_like_code);
            self.insert_text(text.trim_end());
            self.finish_editing();
        }
    }

    pub(crate) fn paste_item(&mut self, item: ClipboardItem, cx: &mut Context<Self>) {
        if self.preview.is_some() || self.present.is_some() {
            return;
        }
        if self.editing.is_none() && !matches!(self.drag, Drag::Panning { .. }) {
            self.cancel_drag();
        }
        if self.editing.is_none() && self.paste_images(&item, cx) {
            return;
        }
        let Some(text) = item.text() else { return };
        if self.editing.is_some() {
            self.paste_into_editor(&text);
        } else {
            self.paste_text(&text);
        }
        cx.notify();
    }
}

impl EntityInputHandler for Whiteboard {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let t = self.edit_text()?;
        let r = t.utf16_to_char(range.start)..t.utf16_to_char(range.end);
        *adjusted = Some(t.char_to_utf16(r.start)..t.char_to_utf16(r.end));
        Some(t.slice(r))
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let ed = self.editing.as_ref()?;
        let t = self.edit_text()?;
        let sel = ed.sel();
        Some(UTF16Selection {
            range: t.char_to_utf16(sel.start)..t.char_to_utf16(sel.end),
            reversed: ed.caret < ed.anchor,
        })
    }

    fn marked_text_range(&self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        let (start, end) = self.live_composition()?;
        let t = self.edit_text()?;
        Some(t.char_to_utf16(start)..t.char_to_utf16(end))
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        if let Some(ed) = self.editing.as_mut() {
            ed.composition = None;
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editing.is_none() || text == "\n" || text == "\r" {
            return;
        }
        self.select_input_range(range);
        self.insert_text(text);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editing.is_none() {
            return;
        }
        self.select_input_range(range);
        self.insert_text(new_text);
        if let Some(ed) = self.editing.as_mut() {
            let end = ed.caret;
            let start = end.saturating_sub(new_text.chars().count());
            ed.composition = (end > start).then_some((start, end));
        }
        cx.notify();
    }

    fn paste(&mut self, item: ClipboardItem, _window: &mut Window, cx: &mut Context<Self>) {
        self.paste_item(item, cx);
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        _element_bounds: gpui::Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<gpui::Bounds<Pixels>> {
        None
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }

    fn accepts_text_input(&self, _window: &mut Window, _cx: &mut Context<Self>) -> bool {
        self.editing.is_some()
    }
}
