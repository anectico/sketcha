//! Whiteboard state, commands, pointer/keyboard input and in-place text editing.

use crate::math::MathLayout;
use crate::rough::Drawable;
use crate::scene::Element;
use crate::scene::*;
use crate::storage::{self, Files, LibItem, Version};
use crate::templates::Template;
use crate::text::{Mark, RichText, parse_table};
use crate::theme;
use crate::web::{self, Decoded, Inbox};
use gpui::{
    ClipboardEntry, ClipboardItem, Context, EntityInputHandler, FocusHandle, KeyDownEvent, KeyUpEvent,
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, RenderImage, ScrollEvent,
    SharedString, TextRun, TouchDragEvent, TouchPhase, UTF16Selection, Window, font, px,
};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

pub const ACCENT: u32 = 0x6965db;
pub const UI_FONT: &str = "IBM Plex Sans";
pub const HAND_FONT: &str = "Kalam";
pub const MONO_FONT: &str = "JetBrains Mono";
const CLIP_MARKER: &str = "\u{2063}ex-concept:elements";

pub fn pv(p: Point<Pixels>) -> V2 {
    v2(f32::from(p.x), f32::from(p.y))
}

#[derive(Clone, Copy)]
pub struct View {
    pub pan: V2,
    pub zoom: f32,
}

impl View {
    pub fn to_screen(&self, p: V2) -> V2 {
        (p + self.pan) * self.zoom
    }
    pub fn to_world(&self, s: V2) -> V2 {
        s * (1.0 / self.zoom) - self.pan
    }
}

pub enum Drag {
    None,
    Creating { id: u64 },
    Moving { start: V2, originals: Vec<(u64, Vec<V2>)>, bounds: Rect },
    Resizing { id: u64, corner: usize, original: Element },
    Marquee { start: V2, current: V2 },
    Panning { last: V2 },
    Erasing { changed: bool },
    TextSelect,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    Text(u64),
    Cell(u64, usize, usize),
    BoardName(usize),
    LayerName(u32),
}

pub struct Editing {
    pub target: Target,
    pub caret: usize,
    pub anchor: usize,
    pub is_new: bool,
    pub typing: Option<Mark>,
    /// Text being edited for names (boards/layers).
    pub buffer: RichText,
    pub snapshot: Option<Snapshot>,
}

impl Editing {
    pub fn sel(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }
}

pub enum ImgState {
    Loading,
    Ready(Arc<RenderImage>),
    Missing,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Side {
    Layers,
    Library,
    History,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Menu {
    File,
    Paper,
    Templates,
}

pub struct Present {
    pub frames: Vec<u64>,
    pub index: usize,
    saved: View,
    pub fitted_for: V2,
}

pub struct Preview {
    pub index: usize,
    stash: (Vec<Element>, Vec<Layer>, Paper),
}

/// Minimum time between automatic versions of a board being edited.
const VERSION_EVERY_MS: f64 = 120_000.0;

pub fn render_image(d: &Decoded) -> Option<Arc<RenderImage>> {
    let mut buf = d.rgba.clone();
    for px in buf.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    let img = image::RgbaImage::from_raw(d.w, d.h, buf)?;
    Some(Arc::new(RenderImage::new([image::Frame::new(img)])))
}

pub struct Whiteboard {
    pub focus: FocusHandle,
    pub boards: Vec<Doc>,
    pub active: usize,
    pub selected: Vec<u64>,
    pub tool: Tool,
    pub style: Style,
    pub drag: Drag,
    pending: Option<Snapshot>,
    clipboard: Vec<Element>,
    seed: u32,
    pub editing: Option<Editing>,
    pub erasing: Vec<u64>,
    pub eraser_partial: bool,
    pub space_down: bool,
    cursor: V2,
    pub bind_hover: Option<u64>,
    pub cache: HashMap<u64, (u64, Rc<Drawable>)>,
    pub math: HashMap<u64, (u64, Rc<MathLayout>)>,
    pub confirm_close: Option<usize>,
    pub dirty: bool,
    pub saved_ok: bool,
    pub viewport: V2,
    pub side: Option<Side>,
    pub menu: Option<Menu>,
    pub loaded: bool,
    saving: bool,
    pub toast: Option<String>,
    toast_seq: u64,
    pub images: HashMap<String, ImgState>,
    pub files: Files,
    pub want_images: Vec<String>,
    pub guides: Vec<(V2, V2)>,
    pub snap: bool,
    pub dark: bool,
    pub present: Option<Present>,
    anim_seq: u64,
    pub history: Vec<Version>,
    pub history_uid: String,
    pub history_loading: bool,
    pub preview: Option<Preview>,
    edited: HashSet<String>,
    last_version: HashMap<String, f64>,
    pub library: Vec<LibItem>,
    pub builtin_library: Vec<(&'static str, Vec<Element>)>,
    pinching: bool,
    pinch_last: (f32, V2),
    touch_blocked: bool,
    last_tap: (f64, V2),
}

impl Whiteboard {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        web::install_input();
        // Touch pinch and dropped/picked images arrive through a small inbox.
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                let msgs = web::inbox();
                if msgs.is_empty() {
                    continue;
                }
                if this.update_in(cx, |this, _window, cx| this.handle_inbox(msgs, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        // Load saved boards, then autosave whenever something changed.
        cx.spawn(async move |this, cx| {
            let saved = storage::load().await;
            let library = storage::load_library().await;
            let loaded = this.update(cx, |this, cx| {
                let mut dark = None;
                match saved {
                    Some(s) => {
                        this.active = s.active.min(s.boards.len() - 1);
                        this.boards = s.boards;
                        dark = s.dark;
                    }
                    None => {
                        this.boards = vec![crate::demo::welcome_board()];
                        this.active = 0;
                        this.dirty = true;
                    }
                }
                this.set_dark(dark.unwrap_or_else(web::system_dark));
                this.library = library;
                let now = web::now_ms();
                for b in &this.boards {
                    this.last_version.insert(b.uid.clone(), now);
                }
                this.loaded = true;
                // Write once right away so data migrates to (and is verified in) IndexedDB.
                this.dirty = true;
                this.cache.clear();
                this.math.clear();
                cx.notify();
            });
            if loaded.is_err() {
                return;
            }
            web::persist();
            // Drop stored images nothing refers to any more.
            let history_files = storage::all_history_files().await;
            let used = this.update(cx, |this, _| {
                let mut used = history_files;
                used.extend(this.files.keys().cloned());
                used.extend(storage::files_used(this.boards.iter().flat_map(|b| &b.elements)));
                used.extend(storage::files_used(this.library.iter().flat_map(|l| &l.elements)));
                used
            });
            if let Ok(used) = used {
                storage::collect_garbage(used).await;
            }
            loop {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                let job = this.update(cx, |this, cx| {
                    this.version_tick(cx);
                    if this.loaded && this.dirty && !this.saving && this.preview.is_none() {
                        this.dirty = false;
                        this.saving = true;
                        Some(storage::serialize(&this.boards, this.active, this.dark))
                    } else {
                        None
                    }
                });
                let json = match job {
                    Err(_) => break,
                    Ok(None) => continue,
                    Ok(Some(json)) => json,
                };
                let ok = match json {
                    Some(json) => storage::save(json).await,
                    None => false,
                };
                let alive = this.update(cx, |this, cx| {
                    this.saving = false;
                    if this.saved_ok != ok {
                        this.saved_ok = ok;
                        cx.notify();
                    }
                    if !ok {
                        this.dirty = true;
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        let boards = vec![Doc::new("Board 1")];
        let active = 0;
        Whiteboard {
            focus,
            boards,
            active,
            selected: Vec::new(),
            tool: Tool::Select,
            style: Style::default(),
            drag: Drag::None,
            pending: None,
            clipboard: Vec::new(),
            seed: 0x2545_f491,
            editing: None,
            erasing: Vec::new(),
            eraser_partial: true,
            space_down: false,
            cursor: v2(400., 300.),
            bind_hover: None,
            cache: HashMap::new(),
            math: HashMap::new(),
            confirm_close: None,
            dirty: false,
            saved_ok: true,
            viewport: v2(1200., 800.),
            side: Some(Side::Layers),
            menu: None,
            loaded: false,
            saving: false,
            toast: None,
            toast_seq: 0,
            images: HashMap::new(),
            files: Files::new(),
            want_images: Vec::new(),
            guides: Vec::new(),
            snap: true,
            dark: false,
            present: None,
            anim_seq: 0,
            history: Vec::new(),
            history_uid: String::new(),
            history_loading: false,
            preview: None,
            edited: HashSet::new(),
            last_version: HashMap::new(),
            library: Vec::new(),
            builtin_library: crate::templates::builtin_library(),
            pinching: false,
            pinch_last: (0.0, v2(0., 0.)),
            touch_blocked: false,
            last_tap: (0.0, v2(0., 0.)),
        }
    }

    // ---- theme -------------------------------------------------------------------------

    pub fn set_dark(&mut self, on: bool) {
        self.dark = on;
        theme::set_dark(on);
        web::page_dark(on);
        self.dirty = true;
    }

    // ---- inbox (touch pinch, dropped images) ------------------------------------------

    fn handle_inbox(&mut self, msgs: Vec<Inbox>, cx: &mut Context<Self>) {
        for m in msgs {
            match m {
                Inbox::Pinch { phase: 0, dist, x, y } => {
                    if self.present.is_some() || self.preview.is_some() {
                        self.pinching = true;
                    } else {
                        self.cancel_drag();
                        self.pinching = true;
                    }
                    self.touch_blocked = true;
                    self.pinch_last = (dist, v2(x, y));
                }
                Inbox::Pinch { phase: 1, dist, x, y } if self.pinching && self.present.is_none() => {
                    let (d0, c0) = self.pinch_last;
                    let c = v2(x, y);
                    if d0 > 1.0 && dist > 1.0 {
                        self.zoom_at(c, dist / d0);
                    }
                    let mut v = self.view();
                    v.pan = v.pan + (c - c0) * (1.0 / v.zoom);
                    self.set_view(v);
                    self.pinch_last = (dist, c);
                }
                Inbox::Pinch { phase: 2, .. } => self.pinching = false,
                Inbox::Pinch { .. } => {}
                Inbox::Image { key, x, y } => {
                    if let Some(d) = web::take_decoded(key) {
                        let at = (x.is_finite() && y.is_finite()).then_some(v2(x, y));
                        self.add_image(d, at, cx);
                    }
                }
                Inbox::Error(e) => self.show_toast(e, cx),
            }
        }
        cx.notify();
    }

    /// Abandons an in-progress pointer action (a second finger turned it into a pinch).
    fn cancel_drag(&mut self) {
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Creating { id } => {
                self.doc_mut().elements.retain(|e| e.id != id);
                self.selected.clear();
                self.pending = None;
            }
            Drag::Moving { .. } | Drag::Resizing { .. } | Drag::Erasing { .. } => {
                if let Some(s) = self.pending.take() {
                    let d = self.doc_mut();
                    d.elements = s.elements;
                    d.layers = s.layers;
                }
                self.erasing.clear();
            }
            _ => {}
        }
        self.guides.clear();
        self.bind_hover = None;
    }

    pub fn on_touch_drag(&mut self, ev: &TouchDragEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev.phase {
            TouchPhase::Started => {
                self.touch_blocked = self.pinching;
                if self.touch_blocked {
                    return;
                }
                let pos = ev.start_position;
                let s = pv(pos);
                // With a pen in use, fingers only pan (palm rejection).
                if self.present.is_none()
                    && self.editing.is_none()
                    && (web::pen_active() || self.tool == Tool::Hand || self.preview.is_some())
                {
                    self.finish_editing();
                    self.drag = Drag::Panning { last: s };
                    cx.notify();
                    return;
                }
                let now = web::now_ms();
                let click_count = if now - self.last_tap.0 < 350.0 && (s - self.last_tap.1).len() < 24.0 { 2 } else { 1 };
                self.last_tap = (now, s);
                let ev = MouseDownEvent {
                    button: MouseButton::Left,
                    position: pos,
                    modifiers: Modifiers::default(),
                    click_count,
                    first_mouse: false,
                };
                self.on_mouse_down(&ev, window, cx);
            }
            TouchPhase::Moved => {
                if self.touch_blocked {
                    return;
                }
                let ev = MouseMoveEvent { position: ev.position, pressed_button: Some(MouseButton::Left), modifiers: Modifiers::default() };
                self.on_mouse_move(&ev, window, cx);
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                if std::mem::take(&mut self.touch_blocked) {
                    return;
                }
                self.on_mouse_up(cx);
            }
        }
    }

    // ---- images ----------------------------------------------------------------------

    /// Places a decoded image on the board at a screen point (or the viewport centre).
    pub fn add_image(&mut self, d: Decoded, screen: Option<V2>, cx: &mut Context<Self>) {
        if self.preview.is_some() || self.present.is_some() {
            return;
        }
        let file = storage::file_id(&d.url);
        if let Some(img) = render_image(&d) {
            self.images.insert(file.clone(), ImgState::Ready(img));
        }
        if !self.files.contains_key(&file) {
            self.files.insert(file.clone(), d.url.clone());
            let (id, url) = (file.clone(), d.url.clone());
            cx.spawn(async move |this, cx| {
                if !storage::save_file(&id, &url).await {
                    let _ = this.update(cx, |this, cx| this.show_toast("Couldn't store the image — use Backup all", cx));
                }
            })
            .detach();
        }
        self.finish_editing();
        let view = self.view();
        let at = view.to_world(screen.unwrap_or(self.viewport * 0.5));
        let (w, h) = (d.w as f32, d.h as f32);
        let max = self.viewport * (0.6 / view.zoom);
        let k = (max.x / w).min(max.y / h).min(1.0);
        let size = v2(w * k, h * k);
        self.begin();
        let mut style = self.style;
        style.opacity = 1.0;
        let id = self.add(Shape::Image, vec![at - size * 0.5, at + size * 0.5], style);
        self.get_mut(id).unwrap().file = Some(file);
        self.selected = vec![id];
        self.tool = Tool::Select;
        self.commit();
        cx.notify();
    }

    /// Starts loading any images referenced but not yet decoded.
    pub fn load_images(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        for id in ids {
            if self.images.contains_key(&id) {
                continue;
            }
            self.images.insert(id.clone(), ImgState::Loading);
            let known = self.files.get(&id).cloned();
            cx.spawn(async move |this, cx| {
                let url = match known {
                    Some(u) => Some(u),
                    None => storage::load_file(&id).await,
                };
                let dec = match &url {
                    Some(u) => web::decode_url(u).await,
                    None => None,
                };
                let _ = this.update(cx, |this, cx| {
                    match (dec.as_ref().and_then(render_image), url) {
                        (Some(img), Some(url)) => {
                            this.images.insert(id.clone(), ImgState::Ready(img));
                            this.files.insert(id, url);
                        }
                        _ => {
                            this.images.insert(id, ImgState::Missing);
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// Images pasted from the clipboard.
    fn paste_images(&mut self, item: &ClipboardItem, cx: &mut Context<Self>) -> bool {
        let mut any = false;
        let at = self.cursor;
        for (i, e) in item.entries().iter().enumerate() {
            if let ClipboardEntry::Image(img) = e {
                any = true;
                let task = web::decode_bytes(&img.bytes);
                let at = at + v2(24.0 * i as f32, 24.0 * i as f32);
                cx.spawn(async move |this, cx| {
                    let d = task.await;
                    let _ = this.update(cx, |this, cx| match d {
                        Some(d) => this.add_image(d, Some(at), cx),
                        None => this.show_toast("Couldn't read the pasted image", cx),
                    });
                })
                .detach();
            }
        }
        any
    }

    // ---- version history ------------------------------------------------------------

    fn version_tick(&mut self, cx: &mut Context<Self>) {
        if !self.loaded || self.preview.is_some() || self.edited.is_empty() {
            return;
        }
        let now = web::now_ms();
        let due: Vec<usize> = (0..self.boards.len())
            .filter(|i| {
                let uid = &self.boards[*i].uid;
                self.edited.contains(uid) && now - self.last_version.get(uid).copied().unwrap_or(0.0) >= VERSION_EVERY_MS
            })
            .collect();
        for i in due {
            self.record_version(i, None, cx);
        }
    }

    pub fn record_version(&mut self, idx: usize, name: Option<String>, cx: &mut Context<Self>) {
        if self.preview.is_some() && idx == self.active {
            return;
        }
        let now = web::now_ms();
        let d = &self.boards[idx];
        let v = Version { at: now, name, elements: d.elements.clone(), layers: d.layers.clone(), paper: d.paper };
        let uid = d.uid.clone();
        self.edited.remove(&uid);
        self.last_version.insert(uid.clone(), now);
        cx.spawn(async move |this, cx| {
            let mut h = storage::load_history(&uid).await;
            h.push(v);
            storage::thin_history(&mut h, now);
            storage::save_history(&uid, &h).await;
            let _ = this.update(cx, |this, cx| {
                if this.history_uid == uid {
                    this.history = h;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn open_history(&mut self, cx: &mut Context<Self>) {
        self.side = Some(Side::History);
        let uid = self.doc().uid.clone();
        if self.history_uid == uid && !self.history.is_empty() {
            return;
        }
        self.history_uid = uid.clone();
        self.history.clear();
        self.history_loading = true;
        cx.spawn(async move |this, cx| {
            let h = storage::load_history(&uid).await;
            let _ = this.update(cx, |this, cx| {
                if this.history_uid == uid {
                    this.history = h;
                    this.history_loading = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn preview_version(&mut self, index: usize) {
        let Some(v) = self.history.get(index).cloned() else { return };
        self.finish_editing();
        self.selected.clear();
        self.drag = Drag::None;
        let stash = match self.preview.take() {
            Some(p) => p.stash,
            None => {
                let d = self.doc_mut();
                (std::mem::take(&mut d.elements), std::mem::take(&mut d.layers), d.paper)
            }
        };
        let d = self.doc_mut();
        d.elements = v.elements;
        d.layers = v.layers;
        d.paper = v.paper;
        if d.layer(d.active_layer).is_none() {
            d.active_layer = d.layers[0].id;
        }
        self.preview = Some(Preview { index, stash });
    }

    pub fn end_preview(&mut self) {
        if let Some(p) = self.preview.take() {
            let d = self.doc_mut();
            (d.elements, d.layers, d.paper) = p.stash;
            if d.layer(d.active_layer).is_none() {
                d.active_layer = d.layers[0].id;
            }
        }
    }

    pub fn restore_preview(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.preview.take() else { return };
        let at = self.history.get(p.index).map(|v| v.at).unwrap_or(0.0);
        // Keep the current state as a version too, so restoring is never destructive.
        let now = web::now_ms();
        let uid = self.doc().uid.clone();
        let before = Version {
            at: now,
            name: Some("Before restore".into()),
            elements: p.stash.0.clone(),
            layers: p.stash.1.clone(),
            paper: p.stash.2,
        };
        cx.spawn(async move |this, cx| {
            let mut h = storage::load_history(&uid).await;
            h.push(before);
            storage::thin_history(&mut h, now);
            storage::save_history(&uid, &h).await;
            let _ = this.update(cx, |this, cx| {
                if this.history_uid == uid {
                    this.history = h;
                    cx.notify();
                }
            });
        })
        .detach();
        self.push_undo(Snapshot { elements: p.stash.0, layers: p.stash.1 });
        self.update_bindings();
        self.show_toast(format!("Restored the version from {}", web::format_time(at)), cx);
    }

    // ---- presentation -------------------------------------------------------------

    pub fn start_presenting(&mut self, cx: &mut Context<Self>) {
        self.end_preview();
        let frames = self.doc().frames();
        if frames.is_empty() {
            self.show_toast("Add frames first (Frame tool, S) — each frame is a slide", cx);
            return;
        }
        self.finish_editing();
        self.menu = None;
        // Start from the selected frame, if any.
        let start = self.selected.iter().find_map(|id| frames.iter().position(|f| f == id)).unwrap_or(0);
        self.selected.clear();
        self.drag = Drag::None;
        self.present = Some(Present { frames, index: start, saved: self.view(), fitted_for: self.viewport });
        self.go_to_slide(start as isize, false, cx);
    }

    pub fn stop_presenting(&mut self) {
        if let Some(p) = self.present.take() {
            self.anim_seq += 1;
            let d = self.doc_mut();
            d.pan = p.saved.pan;
            d.zoom = p.saved.zoom;
        }
    }

    fn slide_view(&self, id: u64) -> Option<View> {
        let r = self.get(id)?.bounds();
        let s = r.size();
        let zoom = (self.viewport.x / s.x.max(1.0)).min(self.viewport.y / s.y.max(1.0)) * 0.96;
        Some(View { zoom, pan: self.viewport * (0.5 / zoom) - r.center() })
    }

    pub fn go_to_slide(&mut self, i: isize, animate: bool, cx: &mut Context<Self>) {
        let Some(p) = &mut self.present else { return };
        let i = i.clamp(0, p.frames.len() as isize - 1) as usize;
        p.index = i;
        p.fitted_for = self.viewport;
        let id = p.frames[i];
        let Some(target) = self.slide_view(id) else { return };
        if !animate {
            self.anim_seq += 1;
            let d = self.doc_mut();
            d.pan = target.pan;
            d.zoom = target.zoom;
            cx.notify();
            return;
        }
        self.anim_seq += 1;
        let seq = self.anim_seq;
        let from = self.view();
        let vp = self.viewport;
        cx.spawn(async move |this, cx| {
            let steps = 14;
            let (c0, c1) = (from.to_world(vp * 0.5), target.to_world(vp * 0.5));
            let (z0, z1) = (from.zoom.ln(), target.zoom.ln());
            for k in 1..=steps {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                let t = k as f32 / steps as f32;
                let e = if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 };
                let zoom = (z0 + (z1 - z0) * e).exp();
                let c = c0.lerp(c1, e);
                let ok = this.update(cx, |this, cx| {
                    if this.anim_seq != seq || this.present.is_none() {
                        return false;
                    }
                    let d = this.doc_mut();
                    d.zoom = zoom;
                    d.pan = vp * (0.5 / zoom) - c;
                    cx.notify();
                    true
                });
                if !matches!(ok, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Keeps the current slide fitted when the window is resized.
    pub fn refit_slide(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = &self.present {
            if (p.fitted_for - self.viewport).len() > 0.5 {
                let i = p.index as isize;
                self.go_to_slide(i, false, cx);
            }
        }
    }

    // ---- templates & library --------------------------------------------------------

    pub fn new_board_from(&mut self, t: &Template) {
        self.leave_board();
        let mut doc = (t.build)();
        let base = if t.name == "Blank" { format!("Board {}", self.boards.len() + 1) } else { t.name.to_string() };
        let mut name = base.clone();
        let mut n = 2;
        while self.boards.iter().any(|b| b.name == name) {
            name = format!("{base} {n}");
            n += 1;
        }
        doc.name = name;
        self.last_version.insert(doc.uid.clone(), web::now_ms());
        self.boards.push(doc);
        self.active = self.boards.len() - 1;
        self.menu = None;
        self.fit_to_content();
        self.save();
    }

    /// Zooms and pans so the whole board is visible (never zooming in past 100%).
    pub fn fit_to_content(&mut self) {
        let Some(b) = self
            .doc()
            .elements
            .iter()
            .map(|e| if e.shape == Shape::Frame { e.bounds().union(&e.frame_label_rect()) } else { e.bounds() })
            .reduce(|a, c| a.union(&c))
        else {
            return;
        };
        // Leave room for the toolbars and panels.
        let avail = self.viewport - v2(500., 220.);
        let s = b.size();
        let zoom = (avail.x.max(200.) / s.x.max(1.)).min(avail.y.max(200.) / s.y.max(1.)).min(1.0);
        let center = b.center() + v2(-30. / zoom, 10. / zoom);
        self.set_view(View { zoom, pan: self.viewport * (0.5 / zoom) - center });
    }

    pub fn add_to_library(&mut self, cx: &mut Context<Self>) {
        let mut els: Vec<Element> = self.selected_elements();
        if els.is_empty() {
            return;
        }
        let b = els.iter().map(|e| e.bounds()).reduce(|a, c| a.union(&c)).unwrap();
        for e in &mut els {
            e.translate(v2(0., 0.) - b.min);
        }
        let name = els
            .iter()
            .find(|e| matches!(e.shape, Shape::Text | Shape::Frame) && !e.text.is_blank())
            .map(|e| e.text.to_string().lines().next().unwrap_or("").chars().take(18).collect::<String>())
            .unwrap_or_else(|| format!("Item {}", self.library.len() + 1));
        self.library.push(LibItem { name: name.clone(), elements: els });
        self.side = Some(Side::Library);
        self.save_library(cx);
        self.show_toast(format!("Added “{name}” to the library"), cx);
    }

    pub fn remove_from_library(&mut self, i: usize, cx: &mut Context<Self>) {
        if i < self.library.len() {
            self.library.remove(i);
            self.save_library(cx);
        }
    }

    fn save_library(&mut self, cx: &mut Context<Self>) {
        let items = self.library.clone();
        cx.spawn(async move |this, cx| {
            if !storage::save_library(&items).await {
                let _ = this.update(cx, |this, cx| this.show_toast("Couldn't save the library", cx));
            }
        })
        .detach();
    }

    /// Inserts library elements at the centre of the view, selected.
    pub fn insert_elements(&mut self, els: Vec<Element>) {
        if els.is_empty() || self.preview.is_some() {
            return;
        }
        self.finish_editing();
        let b = els.iter().map(|e| e.bounds()).reduce(|a, c| a.union(&c)).unwrap();
        let center = self.view().to_world(self.viewport * 0.5);
        let ungrouped = els.len() > 1 && els.iter().all(|e| e.group.is_none());
        self.duplicate(els, center - b.center());
        if ungrouped {
            // Multi-part library items stay together.
            let d = self.doc_mut();
            let gid = d.next_id;
            d.next_id += 1;
            let sel = self.selected.clone();
            for e in self.doc_mut().elements.iter_mut().filter(|e| sel.contains(&e.id)) {
                e.group = Some(gid);
            }
        }
        self.tool = Tool::Select;
    }

    // ---- groups, alignment, snapping ---------------------------------------------------

    /// Adds every member of any selected element's group to the selection.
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

    /// Selected elements bundled into units that move as one (groups stay together).
    fn units(&self) -> Vec<(Vec<u64>, Rect)> {
        let mut units: Vec<(Option<u64>, Vec<u64>, Rect)> = Vec::new();
        for e in self.doc().elements.iter().filter(|e| self.selected.contains(&e.id)) {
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

    fn move_units(&mut self, moves: Vec<(Vec<u64>, V2)>) {
        self.begin();
        for (ids, d) in moves {
            for e in self.doc_mut().elements.iter_mut().filter(|e| ids.contains(&e.id)) {
                e.translate(d);
            }
        }
        self.commit();
    }

    /// 0 left, 1 centre, 2 right, 3 top, 4 middle, 5 bottom.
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

    /// Edges and centres of other visible elements near the view, for snapping.
    fn snap_targets(&self, exclude: &HashSet<u64>) -> (Vec<(f32, Rect)>, Vec<(f32, Rect)>) {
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

    /// How far to shift `r` so one of its edges/centre lines up with a target; also
    /// returns guide lines to draw. Falls back to the grid on grid paper.
    fn snap_rect(&self, r: Rect, xs: &[(f32, Rect)], ys: &[(f32, Rect)], point: bool) -> (V2, Vec<(V2, V2)>) {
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

    /// Snaps a single point (shape corners, line ends) to nearby edges.
    fn snap_point(&mut self, p: V2, exclude: u64, alt: bool) -> V2 {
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

    pub fn doc(&self) -> &Doc {
        &self.boards[self.active]
    }

    pub fn doc_mut(&mut self) -> &mut Doc {
        &mut self.boards[self.active]
    }

    pub fn view(&self) -> View {
        View { pan: self.doc().pan, zoom: self.doc().zoom }
    }

    fn set_view(&mut self, v: View) {
        let d = self.doc_mut();
        d.pan = v.pan;
        d.zoom = v.zoom;
        self.dirty = true;
    }

    /// Marks the boards for the autosave loop.
    pub fn save(&mut self) {
        self.dirty = true;
    }

    pub fn show_toast(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.toast_seq += 1;
        let seq = self.toast_seq;
        self.toast = Some(msg.into());
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(3500)).await;
            let _ = this.update(cx, |this, cx| {
                if this.toast_seq == seq {
                    this.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    // ---- files -------------------------------------------------------------------------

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

    /// Opens a board file (or backup) as new tab(s); never overwrites existing boards.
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
                            // Never overwrite a stored image; if the id is taken by different
                            // data, the stored image wins and is shown instead.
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

    /// Exports the selection (or the whole board) as SVG or PNG.
    pub fn export_image(&mut self, png: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_editing();
        let only = (!self.selected.is_empty()).then(|| self.selected.clone());
        let mut metrics = crate::ui::WindowMeasure(window);
        let Some(ex) = crate::svg::export(self.doc(), only.as_deref(), &self.math, &self.files, &mut metrics) else {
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

    fn next_seed(&mut self) -> u32 {
        self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        self.seed
    }

    pub fn add(&mut self, shape: Shape, points: Vec<V2>, style: Style) -> u64 {
        let seed = self.next_seed();
        let d = self.doc_mut();
        let id = d.next_id;
        d.next_id += 1;
        let layer = d.active_layer;
        d.elements.push(Element::new(id, shape, points, style, seed, layer));
        id
    }

    pub fn get(&self, id: u64) -> Option<&Element> {
        self.doc().elements.iter().find(|e| e.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Element> {
        self.doc_mut().elements.iter_mut().find(|e| e.id == id)
    }

    // ---- history ---------------------------------------------------------------

    fn snapshot(&self) -> Snapshot {
        Snapshot { elements: self.doc().elements.clone(), layers: self.doc().layers.clone() }
    }

    fn begin(&mut self) {
        self.pending = Some(self.snapshot());
    }

    fn push_undo(&mut self, snap: Snapshot) {
        let d = self.doc_mut();
        d.undo.push(snap);
        if d.undo.len() > 200 {
            d.undo.remove(0);
        }
        d.redo.clear();
        let uid = d.uid.clone();
        self.edited.insert(uid);
        self.dirty = true;
    }

    fn commit(&mut self) {
        if let Some(snap) = self.pending.take() {
            self.push_undo(snap);
        }
        self.update_bindings();
    }

    fn restore(&mut self, s: Snapshot) -> Snapshot {
        let cur = self.snapshot();
        let d = self.doc_mut();
        d.elements = s.elements;
        d.layers = s.layers;
        if d.layer(d.active_layer).is_none() {
            d.active_layer = d.layers.last().map_or(1, |l| l.id);
        }
        let ids: Vec<u64> = self.doc().elements.iter().map(|e| e.id).collect();
        self.selected.retain(|id| ids.contains(id));
        self.dirty = true;
        cur
    }

    pub fn undo(&mut self) {
        self.finish_editing();
        if let Some(prev) = self.doc_mut().undo.pop() {
            let cur = self.restore(prev);
            self.doc_mut().redo.push(cur);
        }
    }

    pub fn redo(&mut self) {
        self.finish_editing();
        if let Some(next) = self.doc_mut().redo.pop() {
            let cur = self.restore(next);
            self.doc_mut().undo.push(cur);
        }
    }

    // ---- commands --------------------------------------------------------------

    pub fn set_tool(&mut self, tool: Tool) {
        self.finish_editing();
        if tool == Tool::Image {
            // Opens the system picker; chosen images arrive through the inbox.
            web::pick_image_files();
            self.tool = Tool::Select;
            return;
        }
        self.tool = tool;
        if tool != Tool::Select {
            self.selected.clear();
        }
        if tool == Tool::Highlighter {
            self.style.stroke = 0xffd43b;
        } else if self.style.stroke == 0xffd43b {
            self.style.stroke = 0x1e1e1e;
        }
    }

    pub fn displayed_style(&self) -> Style {
        match self.selected.as_slice() {
            [id] => self.get(*id).map(|e| e.style).unwrap_or(self.style),
            _ => self.style,
        }
    }

    pub fn apply_style(&mut self, f: impl Fn(&mut Style)) {
        f(&mut self.style);
        let sel = self.selected.clone();
        if !sel.is_empty() {
            self.begin();
            for el in self.doc_mut().elements.iter_mut().filter(|e| sel.contains(&e.id)) {
                f(&mut el.style);
            }
            self.commit();
        }
    }

    /// Applies inline formatting: to the text selection while editing, to the
    /// next typed characters when nothing is selected, or to whole selected texts.
    pub fn apply_mark(&mut self, f: impl Fn(&mut Mark)) {
        if let Some(ed) = &self.editing {
            let sel = ed.sel();
            if sel.is_empty() {
                let caret = ed.caret;
                let mut m = self.edit_text().map(|t| t.mark_at(caret)).unwrap_or_default();
                if let Some(t) = self.editing.as_ref().unwrap().typing {
                    m = t;
                }
                f(&mut m);
                self.editing.as_mut().unwrap().typing = Some(m);
            } else if let Some(t) = self.edit_text_mut() {
                t.apply(sel, f);
                self.dirty = true;
            }
            return;
        }
        let sel = self.selected.clone();
        if sel.is_empty() {
            return;
        }
        self.begin();
        for el in self.doc_mut().elements.iter_mut().filter(|e| sel.contains(&e.id)) {
            let n = el.text.len();
            el.text.apply(0..n, &f);
            if let Some(t) = &mut el.table {
                for cell in t.cells.iter_mut().flatten() {
                    let n = cell.len();
                    cell.apply(0..n, &f);
                }
            }
        }
        self.commit();
    }

    /// Current mark at the caret (for showing toggle state).
    pub fn current_mark(&self) -> Option<Mark> {
        let ed = self.editing.as_ref()?;
        if let Some(t) = ed.typing {
            return Some(t);
        }
        let t = self.edit_text()?;
        let sel = ed.sel();
        Some(if sel.is_empty() { t.mark_at(ed.caret) } else { t.marks[sel.start] })
    }

    pub fn delete_selected(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        self.begin();
        let sel = std::mem::take(&mut self.selected);
        self.doc_mut().elements.retain(|e| !sel.contains(&e.id));
        self.commit();
    }

    pub fn duplicate(&mut self, source: Vec<Element>, offset: V2) {
        if source.is_empty() {
            return;
        }
        self.begin();
        self.selected.clear();
        let mut map = HashMap::new();
        let mut groups: HashMap<u64, u64> = HashMap::new();
        for el in &source {
            let id = self.add(el.shape, el.points.clone(), el.style);
            map.insert(el.id, id);
            let group = el.group.map(|g| {
                *groups.entry(g).or_insert_with(|| {
                    let d = &mut self.boards[self.active];
                    d.next_id += 1;
                    d.next_id - 1
                })
            });
            let new = self.get_mut(id).unwrap();
            new.text = el.text.clone();
            new.table = el.table.clone();
            new.file = el.file.clone();
            new.pressures = el.pressures.clone();
            new.group = group;
            new.translate(offset);
            self.selected.push(id);
        }
        // Keep arrow bindings inside the duplicated set.
        for el in &source {
            let id = map[&el.id];
            let sb = el.start_bind.and_then(|b| map.get(&b).copied());
            let eb = el.end_bind.and_then(|b| map.get(&b).copied());
            let new = self.get_mut(id).unwrap();
            new.start_bind = sb;
            new.end_bind = eb;
        }
        self.commit();
    }

    pub fn selected_elements(&self) -> Vec<Element> {
        self.doc().elements.iter().filter(|e| self.selected.contains(&e.id)).cloned().collect()
    }

    pub fn reorder(&mut self, to_front: bool) {
        if self.selected.is_empty() {
            return;
        }
        self.begin();
        let sel = self.selected.clone();
        let (s, rest): (Vec<Element>, Vec<Element>) =
            self.doc_mut().elements.drain(..).partition(|e| sel.contains(&e.id));
        self.doc_mut().elements = if to_front { [rest, s].concat() } else { [s, rest].concat() };
        self.commit();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if self.doc().elements.is_empty() || self.preview.is_some() {
            return;
        }
        self.record_version(self.active, Some("Before clear".into()), cx);
        self.begin();
        self.doc_mut().elements.clear();
        self.selected.clear();
        self.commit();
    }

    pub fn zoom_at(&mut self, screen: V2, factor: f32) {
        let mut v = self.view();
        let world = v.to_world(screen);
        v.zoom = (v.zoom * factor).clamp(0.05, 30.0);
        v.pan = screen * (1.0 / v.zoom) - world;
        self.set_view(v);
    }

    pub fn zoom_center(&mut self, factor: f32) {
        self.zoom_at(self.viewport * 0.5, factor);
    }

    pub fn reset_zoom(&mut self) {
        let mut v = self.view();
        let center = v.to_world(self.viewport * 0.5);
        v.zoom = 1.0;
        v.pan = self.viewport * 0.5 - center;
        self.set_view(v);
    }

    pub fn set_paper(&mut self, p: Paper) {
        self.doc_mut().paper = p;
        self.dirty = true;
    }

    // ---- tables --------------------------------------------------------------------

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
        let fs = self.get(id).unwrap().style.font_size;
        let snap = self.snapshot();
        let el = self.get_mut(id).unwrap();
        let t = el.table.as_mut().unwrap();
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
        self.push_undo(snap);
        if let Some(ed) = &mut self.editing {
            if let Target::Cell(_, r, c) = &mut ed.target {
                *r = (*r).min(rows - 1);
                *c = (*c).min(cols - 1);
                ed.caret = 0;
                ed.anchor = 0;
            }
        }
        self.update_bindings();
    }

    // ---- layers ----------------------------------------------------------------------

    pub fn add_layer(&mut self) {
        self.begin();
        let d = self.doc_mut();
        let id = d.layers.iter().map(|l| l.id).max().unwrap_or(0) + 1;
        let at = d.layer_index(d.active_layer) + 1;
        d.layers.insert(at, Layer { id, name: format!("Layer {id}"), visible: true, locked: false });
        d.active_layer = id;
        self.commit();
    }

    pub fn layer_toggle(&mut self, id: u32, lock: bool) {
        self.begin();
        if let Some(l) = self.doc_mut().layers.iter_mut().find(|l| l.id == id) {
            if lock { l.locked = !l.locked } else { l.visible = !l.visible }
        }
        let doc = self.doc();
        let keep: Vec<u64> = self
            .selected
            .iter()
            .copied()
            .filter(|s| doc.elements.iter().any(|e| e.id == *s && doc.is_editable(e)))
            .collect();
        self.selected = keep;
        self.commit();
    }

    pub fn delete_layer(&mut self) {
        if self.doc().layers.len() < 2 {
            return;
        }
        self.begin();
        let d = self.doc_mut();
        let id = d.active_layer;
        d.layers.retain(|l| l.id != id);
        d.elements.retain(|e| e.layer != id);
        d.active_layer = d.layers.last().unwrap().id;
        self.selected.clear();
        self.commit();
    }

    pub fn move_layer(&mut self, up: bool) {
        self.begin();
        let d = self.doc_mut();
        let i = d.layer_index(d.active_layer);
        let j = if up { i + 1 } else { i.wrapping_sub(1) };
        if j < d.layers.len() {
            d.layers.swap(i, j);
        }
        self.commit();
    }

    pub fn selection_to_active_layer(&mut self) {
        self.begin();
        let sel = self.selected.clone();
        let d = self.doc_mut();
        let layer = d.active_layer;
        for el in d.elements.iter_mut().filter(|e| sel.contains(&e.id)) {
            el.layer = layer;
        }
        self.commit();
    }

    pub fn set_active_layer(&mut self, id: u32) {
        self.doc_mut().active_layer = id;
        self.dirty = true;
    }

    // ---- boards ------------------------------------------------------------------------

    pub fn leave_board(&mut self) {
        self.end_preview();
        self.stop_presenting();
        self.menu = None;
        self.history.clear();
        self.history_uid.clear();
        self.finish_editing();
        self.selected.clear();
        self.drag = Drag::None;
        self.cache.clear();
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
        if self.boards.len() < 2 {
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
        cx.spawn(async move |_, _| storage::delete_history(&uid).await).detach();
    }

    pub fn perf_board(&mut self) {
        self.leave_board();
        let doc = crate::demo::perf_board(2000);
        self.boards.push(doc);
        self.active = self.boards.len() - 1;
        self.save();
    }

    // ---- arrows ------------------------------------------------------------------------

    /// Re-attaches bound arrow endpoints to the outlines of their shapes.
    pub fn update_bindings(&mut self) {
        let d = self.doc_mut();
        if !d.elements.iter().any(|e| e.start_bind.is_some() || e.end_bind.is_some()) {
            return;
        }
        let index: HashMap<u64, usize> = d.elements.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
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

    fn bind_target(&self, w: V2, exclude: u64) -> Option<u64> {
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

    // ---- hit testing -------------------------------------------------------------------

    fn hit_test(&self, p: V2) -> Option<u64> {
        let tol = 6.0 / self.view().zoom;
        let doc = self.doc();
        // Frame titles sit outside the frame and win over anything drawn across them.
        if let Some(f) = doc
            .elements
            .iter()
            .find(|e| e.shape == Shape::Frame && doc.is_editable(e) && e.frame_label_rect().contains(p))
        {
            return Some(f.id);
        }
        doc.paint_order()
            .into_iter()
            .rev()
            .map(|i| &doc.elements[i])
            .find(|e| doc.is_editable(e) && e.hit(p, tol))
            .map(|e| e.id)
    }

    pub fn selection_pad(&self) -> f32 {
        6.0 / self.view().zoom
    }

    fn handle_at(&self, p: V2) -> Option<(u64, usize)> {
        let [id] = self.selected.as_slice() else { return None };
        let el = self.get(*id)?;
        let b = el.bounds().inflate(self.selection_pad());
        let r = 8.0 / self.view().zoom;
        b.corners().iter().position(|c| (*c - p).len() <= r).map(|i| (*id, i))
    }

    // ---- text editing --------------------------------------------------------------------

    pub fn edit_text(&self) -> Option<&RichText> {
        let ed = self.editing.as_ref()?;
        match ed.target {
            Target::Text(id) => self.get(id).map(|e| &e.text),
            Target::Cell(id, r, c) => self.get(id)?.table.as_ref()?.cells.get(r)?.get(c),
            Target::BoardName(_) | Target::LayerName(_) => Some(&ed.buffer),
        }
    }

    fn edit_text_mut(&mut self) -> Option<&mut RichText> {
        let target = self.editing.as_ref()?.target;
        match target {
            Target::Text(id) => self.get_mut(id).map(|e| &mut e.text),
            Target::Cell(id, r, c) => self.get_mut(id)?.table.as_mut()?.cells.get_mut(r)?.get_mut(c),
            Target::BoardName(_) | Target::LayerName(_) => Some(&mut self.editing.as_mut()?.buffer),
        }
    }

    pub fn start_editing(&mut self, target: Target, is_new: bool) {
        self.finish_editing();
        let snapshot = match target {
            Target::Text(_) | Target::Cell(..) => Some(self.snapshot()),
            _ => None,
        };
        let buffer = match target {
            Target::BoardName(i) => RichText::from(self.boards[i].name.as_str()),
            Target::LayerName(id) => RichText::from(self.doc().layer(id).map_or("", |l| l.name.as_str())),
            _ => RichText::default(),
        };
        if let Target::Text(id) | Target::Cell(id, ..) = target {
            self.selected = vec![id];
        }
        self.editing = Some(Editing { target, caret: 0, anchor: 0, is_new, typing: None, buffer, snapshot });
        let n = self.edit_text().map_or(0, |t| t.len());
        let ed = self.editing.as_mut().unwrap();
        ed.caret = n;
        ed.anchor = if matches!(target, Target::BoardName(_) | Target::LayerName(_)) { 0 } else { n };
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
                    self.push_undo(ed.snapshot.unwrap());
                    self.dirty = true;
                    return;
                }
                if blank {
                    self.doc_mut().elements.retain(|e| e.id != id);
                    self.selected.retain(|s| *s != id);
                    if !ed.is_new {
                        self.push_undo(ed.snapshot.unwrap());
                    }
                    return;
                }
                // Markdown-style tables typed as text become real tables.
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
                self.push_undo(ed.snapshot.unwrap());
            }
            Target::Cell(..) => self.push_undo(ed.snapshot.unwrap()),
            Target::BoardName(i) => {
                if !ed.buffer.is_blank() {
                    self.boards[i].name = ed.buffer.to_string().trim().to_string();
                }
            }
            Target::LayerName(id) => {
                if !ed.buffer.is_blank() {
                    let name = ed.buffer.to_string().trim().to_string();
                    if let Some(l) = self.doc_mut().layers.iter_mut().find(|l| l.id == id) {
                        l.name = name;
                    }
                }
            }
        }
        self.dirty = true;
        self.update_bindings();
    }

    fn insert_text(&mut self, s: &str) {
        let Some(ed) = &self.editing else { return };
        let (sel, caret, typing) = (ed.sel(), ed.caret, ed.typing);
        let Some(t) = self.edit_text_mut() else { return };
        let mark = typing.unwrap_or_else(|| t.mark_at(if sel.is_empty() { caret } else { sel.start }));
        t.delete(sel.clone());
        let c = t.insert(sel.start, s, mark);
        let ed = self.editing.as_mut().unwrap();
        ed.caret = c;
        ed.anchor = c;
        self.dirty = true;
    }

    fn delete_back(&mut self, word: bool) {
        let Some(ed) = &self.editing else { return };
        let (mut sel, caret) = (ed.sel(), ed.caret);
        let Some(t) = self.edit_text_mut() else { return };
        if sel.is_empty() {
            if caret == 0 {
                return;
            }
            let start = if word { t.word_at(caret - 1).start.min(caret - 1) } else { caret - 1 };
            sel = start..caret;
        }
        t.delete(sel.clone());
        let ed = self.editing.as_mut().unwrap();
        ed.caret = sel.start;
        ed.anchor = sel.start;
        ed.typing = None;
    }

    fn delete_forward(&mut self) {
        let Some(ed) = &self.editing else { return };
        let (mut sel, caret) = (ed.sel(), ed.caret);
        let Some(t) = self.edit_text_mut() else { return };
        if sel.is_empty() {
            if caret >= t.len() {
                return;
            }
            sel = caret..caret + 1;
        }
        t.delete(sel.clone());
        let ed = self.editing.as_mut().unwrap();
        ed.caret = sel.start;
        ed.anchor = sel.start;
    }

    fn move_caret(&mut self, key: &str, extend: bool, word: bool) {
        let Some(t) = self.edit_text() else { return };
        let t = t.clone();
        let ed = self.editing.as_mut().unwrap();
        let sel = ed.sel();
        let (line, col) = t.line_col(ed.caret);
        let mut c = ed.caret;
        match key {
            "left" if !extend && !sel.is_empty() => c = sel.start,
            "right" if !extend && !sel.is_empty() => c = sel.end,
            "left" if word => c = t.word_at(c.saturating_sub(1)).start.min(c.saturating_sub(1)),
            "right" if word => c = t.word_at(c + 1).end.max((c + 1).min(t.len())),
            "left" => c = c.saturating_sub(1),
            "right" => c = (c + 1).min(t.len()),
            "up" => c = if line == 0 { 0 } else { t.index_at(line - 1, col) },
            "down" => c = if line + 1 >= t.lines().len() { t.len() } else { t.index_at(line + 1, col) },
            "home" => c = t.index_at(line, 0),
            "end" => c = t.index_at(line, usize::MAX),
            _ => {}
        }
        ed.caret = c;
        if !extend {
            ed.anchor = c;
        }
        ed.typing = None;
    }

    fn move_cell(&mut self, dr: isize, dc: isize, grow: bool) {
        let Some(Editing { target: Target::Cell(id, r, c), .. }) = self.editing else { return };
        let fs = self.get(id).unwrap().style.font_size;
        let snap = self.editing.as_mut().unwrap().snapshot.take();
        self.editing = None;
        let t = self.get_mut(id).unwrap().table.as_mut().unwrap();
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
        let idx = idx.clamp(0, rows * cols - 1);
        let (nr, nc) = ((idx / cols) as usize, (idx % cols) as usize);
        self.start_editing(Target::Cell(id, nr, nc), false);
        let ed = self.editing.as_mut().unwrap();
        ed.snapshot = snap;
        ed.anchor = 0;
    }

    /// Where the edited text's first line starts, its font and size (world units).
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

    fn caret_at_point(&self, w: V2, window: &Window) -> Option<usize> {
        let target = self.editing.as_ref()?.target;
        let (origin, family, fs) = self.text_frame(target)?;
        let t = self.edit_text()?;
        let lines = t.lines();
        let li = (((w.y - origin.y) / (fs * TEXT_LINE_HEIGHT)).floor().max(0.0) as usize).min(lines.len() - 1);
        let line = &lines[li];
        let s: String = t.slice(line.clone());
        let run = TextRun {
            len: s.len(),
            font: font(family),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shaped = window.text_system().shape_line(SharedString::from(s.clone()), px(fs), &[run], None);
        let byte = shaped.closest_index_for_x(px(w.x - origin.x));
        Some(line.start + s[..byte.min(s.len())].chars().count())
    }

    /// Whether `w` lies inside the text currently being edited.
    fn inside_edit(&self, w: V2) -> bool {
        match self.editing.as_ref().map(|e| e.target) {
            Some(Target::Text(id)) => self.get(id).is_some_and(|e| {
                if e.shape == Shape::Frame {
                    return e.frame_label_rect().inflate(4.0).contains(w);
                }
                e.bounds().inflate(4.0).contains(w) || (e.shape == Shape::Math && e.math_editor_rect().contains(w))
            }),
            Some(Target::Cell(id, r, c)) => self.get(id).is_some_and(|e| {
                let t = e.table.as_ref().unwrap();
                let o = e.points[0] + t.cell_origin(r, c);
                Rect { min: o, max: o + v2(t.cols[c], t.rows[r]) }.contains(w)
            }),
            _ => false,
        }
    }

    fn start_text(&mut self, at: V2, code: bool) {
        self.start_block(at, if code { Shape::Code } else { Shape::Text });
    }

    fn start_block(&mut self, at: V2, shape: Shape) {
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
        // The new element is not part of the pre-edit snapshot, so undo removes it.
        self.start_editing(Target::Text(id), true);
        if let Some(ed) = &mut self.editing {
            ed.snapshot.as_mut().unwrap().elements.retain(|e| e.id != id);
        }
        self.tool = Tool::Select;
    }

    fn create_table(&mut self, at: V2, table: Table) -> u64 {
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

    /// Handles text pasted while not editing: our own elements, tables, or plain text.
    fn paste_text(&mut self, text: &str) {
        let at = self.view().to_world(self.cursor);
        if text == CLIP_MARKER {
            let offset = self.clipboard.first().map_or(v2(24., 24.), |e| at - e.bounds().min);
            self.duplicate(self.clipboard.clone(), offset);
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

    // ---- pointer -------------------------------------------------------------------

    pub fn on_mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.confirm_close = None;
        self.menu = None;
        let s = pv(ev.position);
        let w = self.view().to_world(s);
        self.cursor = s;

        if let Some(p) = &self.present {
            if ev.button == MouseButton::Left {
                let back = s.x < self.viewport.x * 0.25;
                let i = p.index as isize + if back { -1 } else { 1 };
                self.go_to_slide(i, true, cx);
            }
            return;
        }
        if self.preview.is_some() {
            // Read-only while previewing a version: only panning.
            self.drag = Drag::Panning { last: s };
            cx.notify();
            return;
        }

        if ev.button == MouseButton::Left && self.inside_edit(w) {
            if let Some(c) = self.caret_at_point(w, window) {
                let t = self.edit_text().cloned().unwrap_or_default();
                let ed = self.editing.as_mut().unwrap();
                match ev.click_count {
                    2 => {
                        let r = t.word_at(c);
                        (ed.anchor, ed.caret) = (r.start, r.end);
                    }
                    n if n >= 3 => {
                        let (l, _) = t.line_col(c);
                        let r = &t.lines()[l];
                        (ed.anchor, ed.caret) = (r.start, r.end);
                    }
                    _ => {
                        ed.caret = c;
                        if !ev.modifiers.shift {
                            ed.anchor = c;
                        }
                        self.drag = Drag::TextSelect;
                    }
                }
                ed.typing = None;
                cx.notify();
                return;
            }
        }
        let was_editing = self.editing.is_some();
        self.finish_editing();

        if ev.button == MouseButton::Middle || self.space_down || self.tool == Tool::Hand {
            self.drag = Drag::Panning { last: s };
            cx.notify();
            return;
        }
        if ev.button != MouseButton::Left {
            return;
        }

        match self.tool {
            Tool::Hand => {}
            Tool::Select => self.select_down(ev, w, was_editing, window),
            Tool::Eraser => {
                self.begin();
                self.erasing.clear();
                let changed = self.erase_at(w);
                self.drag = Drag::Erasing { changed };
            }
            Tool::Text => self.start_text(w, false),
            Tool::Code => self.start_text(w, true),
            Tool::Math => self.start_block(w, Shape::Math),
            Tool::Table => {
                let fs = self.style.font_size.min(18.0);
                let id = self.create_table(w, Table::new(3, 3, fs));
                self.tool = Tool::Select;
                self.start_editing(Target::Cell(id, 0, 0), false);
            }
            tool => {
                let shape = tool.shape().unwrap();
                self.begin();
                let pts = if shape == Shape::Pencil { vec![w] } else { vec![w, w] };
                let mut style = self.style;
                if tool == Tool::Highlighter {
                    style.width = 14.0;
                    style.opacity = 0.45;
                    style.roughness = 0.0;
                } else {
                    style.opacity = 1.0;
                }
                let snapped = if shape == Shape::Pencil { w } else { self.snap_point(w, 0, ev.modifiers.alt) };
                let pts = pts.into_iter().map(|_| snapped).collect();
                if shape == Shape::Frame {
                    style.fill = None;
                }
                let id = self.add(shape, pts, style);
                if shape.is_linear() {
                    let b = self.bind_target(w, id);
                    self.get_mut(id).unwrap().start_bind = b;
                }
                if shape == Shape::Frame {
                    let n = self.doc().elements.iter().filter(|e| e.shape == Shape::Frame).count();
                    self.get_mut(id).unwrap().text = RichText::from(format!("Frame {n}").as_str());
                }
                if tool == Tool::Pencil {
                    if let Some(p) = web::pen_pressure() {
                        self.get_mut(id).unwrap().pressures = vec![p];
                    }
                }
                self.selected = vec![id];
                self.drag = Drag::Creating { id };
            }
        }
        cx.notify();
    }

    fn select_down(&mut self, ev: &MouseDownEvent, w: V2, was_editing: bool, window: &mut Window) {
        if let Some((id, corner)) = self.handle_at(w) {
            let original = self.get(id).unwrap().clone();
            if original.shape.is_linear() {
                let el = self.get_mut(id).unwrap();
                el.start_bind = None;
                el.end_bind = None;
            }
            self.begin();
            self.drag = Drag::Resizing { id, corner, original };
            return;
        }
        if let Some(id) = self.hit_test(w) {
            let el = self.get(id).unwrap();
            let shape = el.shape;
            if ev.click_count >= 2 {
                match shape {
                    Shape::Text | Shape::Code | Shape::Math => {
                        self.start_editing(Target::Text(id), false);
                        if let Some(c) = self.caret_at_point(w, window) {
                            let ed = self.editing.as_mut().unwrap();
                            (ed.caret, ed.anchor) = (c, c);
                        }
                        return;
                    }
                    Shape::Table => {
                        let local = w - el.points[0];
                        if let Some((r, c)) = el.table.as_ref().unwrap().cell_at(local) {
                            self.start_editing(Target::Cell(id, r, c), false);
                            if let Some(ci) = self.caret_at_point(w, window) {
                                let ed = self.editing.as_mut().unwrap();
                                (ed.caret, ed.anchor) = (ci, ci);
                            }
                        }
                        return;
                    }
                    Shape::Frame => {
                        self.start_editing(Target::Text(id), false);
                        return;
                    }
                    s if s.is_box() => {
                        self.start_text(el.bounds().center() - v2(el.style.font_size, 0.), false);
                        return;
                    }
                    _ => {}
                }
            }
            let group = el.group;
            let members: Vec<u64> = match group {
                Some(g) => self.doc().elements.iter().filter(|e| e.group == Some(g)).map(|e| e.id).collect(),
                None => vec![id],
            };
            if ev.modifiers.shift {
                if self.selected.contains(&id) {
                    self.selected.retain(|s| !members.contains(s));
                } else {
                    for m in members {
                        if !self.selected.contains(&m) {
                            self.selected.push(m);
                        }
                    }
                }
            } else if !self.selected.contains(&id) {
                self.selected = members;
                self.expand_groups();
            }
            if self.selected.contains(&id) {
                let sel = self.selected.clone();
                // Arrows dragged away from their shapes detach.
                for el in self.doc_mut().elements.iter_mut().filter(|e| sel.contains(&e.id)) {
                    if el.start_bind.is_some_and(|b| !sel.contains(&b)) {
                        el.start_bind = None;
                    }
                    if el.end_bind.is_some_and(|b| !sel.contains(&b)) {
                        el.end_bind = None;
                    }
                }
                // Labels sitting inside a moved shape travel with it.
                let doc = self.doc();
                let boxes: Vec<Rect> = doc
                    .elements
                    .iter()
                    .filter(|e| sel.contains(&e.id) && e.shape.is_box())
                    .map(|e| e.bounds())
                    .collect();
                // Everything inside a moved frame travels with it.
                let frames: Vec<Rect> = doc
                    .elements
                    .iter()
                    .filter(|e| sel.contains(&e.id) && e.shape == Shape::Frame)
                    .map(|e| e.bounds())
                    .collect();
                let mut moving = sel.clone();
                for e in &doc.elements {
                    if moving.contains(&e.id) || !doc.is_editable(e) {
                        continue;
                    }
                    let b = e.bounds();
                    let in_box = e.shape == Shape::Text && boxes.iter().any(|r| r.contains_rect(&b));
                    let in_frame = frames.iter().any(|r| r.contains_rect(&b));
                    if in_box || in_frame {
                        moving.push(e.id);
                    }
                }
                let originals: Vec<(u64, Vec<V2>)> = self
                    .doc()
                    .elements
                    .iter()
                    .filter(|e| moving.contains(&e.id))
                    .map(|e| (e.id, e.points.clone()))
                    .collect();
                let bounds = self
                    .doc()
                    .elements
                    .iter()
                    .filter(|e| sel.contains(&e.id))
                    .map(|e| e.bounds())
                    .reduce(|a, b| a.union(&b))
                    .unwrap_or(Rect { min: w, max: w });
                self.begin();
                self.drag = Drag::Moving { start: w, originals, bounds };
            }
        } else if ev.click_count >= 2 && !was_editing {
            self.start_text(w, false);
        } else {
            if !ev.modifiers.shift {
                self.selected.clear();
            }
            self.drag = Drag::Marquee { start: w, current: w };
        }
    }

    /// Returns true if anything was modified immediately (partial erase).
    fn erase_at(&mut self, w: V2) -> bool {
        let tol = 9.0 / self.view().zoom;
        let partial = self.eraser_partial;
        let mut changed = false;
        let mut new_strokes: Vec<Element> = Vec::new();
        let mut remove: Vec<u64> = Vec::new();
        let doc = self.doc();
        let hits: Vec<u64> = doc
            .elements
            .iter()
            .filter(|e| doc.is_editable(e) && e.hit(w, tol))
            .map(|e| e.id)
            .collect();
        for id in hits {
            let el = self.get(id).unwrap().clone();
            if partial && el.shape == Shape::Pencil {
                // Resample so sparse strokes can be cut precisely, then cut where the eraser touches.
                let step = tol * 0.5;
                let has_p = !el.pressures.is_empty();
                let pr = |i: usize| el.pressures.get(i).copied().unwrap_or(0.5);
                let mut dense = vec![(el.points[0], pr(0))];
                for (k, w2) in el.points.windows(2).enumerate() {
                    let n = ((w2[1] - w2[0]).len() / step).ceil().max(1.0) as usize;
                    for i in 1..=n {
                        let t = i as f32 / n as f32;
                        dense.push((w2[0].lerp(w2[1], t), pr(k) + (pr(k + 1) - pr(k)) * t));
                    }
                }
                let mut runs: Vec<Vec<(V2, f32)>> = vec![Vec::new()];
                for p in &dense {
                    if (p.0 - w).len() <= tol {
                        if !runs.last().unwrap().is_empty() {
                            runs.push(Vec::new());
                        }
                    } else {
                        runs.last_mut().unwrap().push(*p);
                    }
                }
                runs.retain(|r| r.len() >= 2);
                remove.push(id);
                for r in runs {
                    let mut e = el.clone();
                    e.points = r.iter().map(|p| p.0).collect();
                    e.pressures = if has_p { r.iter().map(|p| p.1).collect() } else { Vec::new() };
                    new_strokes.push(e);
                }
                changed = true;
            } else if !self.erasing.contains(&id) {
                self.erasing.push(id);
            }
        }
        if changed {
            self.doc_mut().elements.retain(|e| !remove.contains(&e.id));
            for mut e in new_strokes {
                let d = self.doc_mut();
                e.id = d.next_id;
                d.next_id += 1;
                d.elements.push(e);
            }
        }
        changed
    }

    pub fn on_mouse_move(&mut self, ev: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let s = pv(ev.position);
        self.cursor = s;
        let w = self.view().to_world(s);
        let zoom = self.view().zoom;
        let shift = ev.modifiers.shift;
        let alt = ev.modifiers.alt;
        match &mut self.drag {
            Drag::None => return,
            Drag::TextSelect => {
                if let Some(c) = self.caret_at_point(w, window) {
                    self.editing.as_mut().unwrap().caret = c;
                }
            }
            Drag::Creating { id } => {
                let id = *id;
                let Some(shape) = self.get(id).map(|e| e.shape) else { return };
                let target = if shape.is_linear() {
                    self.bind_target(w, id).filter(|t| Some(*t) != self.get(id).unwrap().start_bind)
                } else {
                    None
                };
                self.bind_hover = target;
                let p0 = self.get(id).unwrap().points[0];
                match shape {
                    Shape::Pencil => {
                        let pressure = web::pen_pressure();
                        let el = self.get_mut(id).unwrap();
                        if (*el.points.last().unwrap() - w).len() > 1.0 / zoom {
                            el.points.push(w);
                            if !el.pressures.is_empty() {
                                let last = *el.pressures.last().unwrap();
                                el.pressures.push(pressure.unwrap_or(last));
                            }
                        }
                    }
                    Shape::Line | Shape::Arrow => {
                        let mut p = w;
                        if shift {
                            let d = w - p0;
                            let step = std::f32::consts::PI / 12.0;
                            let a = (d.y.atan2(d.x) / step).round() * step;
                            p = p0 + v2(a.cos(), a.sin()) * d.len();
                        } else if target.is_none() {
                            p = self.snap_point(p, id, alt);
                        }
                        self.get_mut(id).unwrap().points[1] = p;
                    }
                    _ => {
                        let mut p = w;
                        if shift {
                            let d = w - p0;
                            let m = d.x.abs().max(d.y.abs());
                            p = p0 + v2(m.copysign(d.x), m.copysign(d.y));
                        } else {
                            p = self.snap_point(p, id, alt);
                        }
                        self.get_mut(id).unwrap().points[1] = p;
                    }
                }
                let el = self.get_mut(id).unwrap();
                el.end_bind = target;
                if el.start_bind.is_some() || target.is_some() {
                    self.update_bindings();
                }
            }
            Drag::Moving { start, originals, bounds } => {
                let mut d = w - *start;
                let bounds = *bounds;
                let originals = originals.clone();
                if self.snap && !alt {
                    let ex: HashSet<u64> = originals.iter().map(|o| o.0).collect();
                    let (xs, ys) = self.snap_targets(&ex);
                    let r = Rect { min: bounds.min + d, max: bounds.max + d };
                    let (adj, guides) = self.snap_rect(r, &xs, &ys, false);
                    d = d + adj;
                    self.guides = guides;
                } else {
                    self.guides.clear();
                }
                for (id, pts) in originals {
                    if let Some(el) = self.get_mut(id) {
                        el.points = pts.iter().map(|p| *p + d).collect();
                    }
                }
                self.update_bindings();
            }
            Drag::Resizing { id, corner, original } => {
                let (id, c, original) = (*id, *corner, original.clone());
                let from = original.bounds();
                let opp = from.corners()[(c + 2) % 4];
                let left = c == 0 || c == 3;
                let top = c == 0 || c == 1;
                let mut w = w;
                if !original.shape.is_block() || original.shape == Shape::Image {
                    w = self.snap_point(w, id, alt);
                }
                if original.shape == Shape::Image && !shift {
                    // Images keep their proportions unless Shift is held.
                    let ratio = from.size().x / from.size().y.max(1e-3);
                    let d = w - opp;
                    let sx = d.x.abs().max(d.y.abs() * ratio);
                    w = opp + v2(sx.copysign(if left { -1.0 } else { 1.0 }), (sx / ratio).copysign(if top { -1.0 } else { 1.0 }));
                }
                let Some(el) = self.get_mut(id) else { return };
                match el.shape {
                    Shape::Text | Shape::Code | Shape::Math => {
                        let scale = ((w.y - opp.y).abs() / from.size().y.max(1.0)).max(0.2);
                        el.style.font_size = (original.style.font_size * scale).max(4.0);
                        el.measured = V2::default();
                        el.measured_key = 0;
                        let sz = from.size() * scale;
                        el.points[0] =
                            v2(if left { opp.x - sz.x } else { opp.x }, if top { opp.y - sz.y } else { opp.y });
                    }
                    Shape::Table => {
                        let ot = original.table.as_ref().unwrap();
                        let sx = ((w.x - opp.x).abs() / from.size().x.max(1.0)).max(0.2);
                        let sy = ((w.y - opp.y).abs() / from.size().y.max(1.0)).max(0.2);
                        let t = el.table.as_mut().unwrap();
                        t.cols = ot.cols.iter().map(|c| c * sx).collect();
                        t.rows = ot.rows.iter().map(|r| r * sy).collect();
                        let sz = t.size();
                        el.points[0] =
                            v2(if left { opp.x - sz.x } else { opp.x }, if top { opp.y - sz.y } else { opp.y });
                    }
                    _ => {
                        let a = v2(if left { w.x } else { opp.x }, if top { w.y } else { opp.y });
                        let b = v2(if left { opp.x } else { w.x }, if top { opp.y } else { w.y });
                        el.remap(&original.points, from, a, b);
                    }
                }
                self.update_bindings();
            }
            Drag::Marquee { start, current } => {
                *current = w;
                let r = Rect::from_points(*start, w);
                let doc = self.doc();
                self.selected = doc
                    .elements
                    .iter()
                    .filter(|e| doc.is_editable(e) && r.contains_rect(&e.bounds()))
                    .map(|e| e.id)
                    .collect();
                self.expand_groups();
            }
            Drag::Panning { last } => {
                let d = (s - *last) * (1.0 / zoom);
                *last = s;
                let mut v = self.view();
                v.pan = v.pan + d;
                self.set_view(v);
            }
            Drag::Erasing { changed } => {
                let was = *changed;
                let now = self.erase_at(w);
                self.drag = Drag::Erasing { changed: was || now };
            }
        }
        cx.notify();
    }

    pub fn on_mouse_up(&mut self, cx: &mut Context<Self>) {
        self.bind_hover = None;
        self.guides.clear();
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::None => return,
            Drag::TextSelect | Drag::Marquee { .. } => {}
            Drag::Panning { .. } => self.dirty = true,
            Drag::Creating { id } => {
                let zoom = self.view().zoom;
                let tiny = self.get(id).is_some_and(|e| {
                    let sz = e.bounds().size() * zoom;
                    e.shape != Shape::Pencil && sz.x < 3.0 && sz.y < 3.0
                });
                if tiny {
                    self.doc_mut().elements.retain(|e| e.id != id);
                    self.selected.clear();
                    self.pending = None;
                } else {
                    self.commit();
                }
                if matches!(self.tool, Tool::Pencil | Tool::Highlighter) {
                    self.selected.clear();
                } else {
                    self.tool = Tool::Select;
                }
            }
            Drag::Moving { originals, .. } => {
                let originals = originals.clone();
                let changed = originals
                    .iter()
                    .any(|(id, pts)| self.get(*id).is_some_and(|e| e.points != *pts));
                if changed { self.commit() } else { self.pending = None }
            }
            Drag::Resizing { .. } => self.commit(),
            Drag::Erasing { changed } => {
                let erasing = std::mem::take(&mut self.erasing);
                self.doc_mut().elements.retain(|e| !erasing.contains(&e.id));
                self.selected.retain(|id| !erasing.contains(id));
                if changed || !erasing.is_empty() { self.commit() } else { self.pending = None }
            }
        }
        cx.notify();
    }

    pub fn on_scroll(&mut self, ev: &ScrollEvent, cx: &mut Context<Self>) {
        let d = pv(ev.delta.pixel_delta(px(20.)));
        if ev.modifiers.control || ev.modifiers.platform {
            self.zoom_at(pv(ev.position), (d.y * 0.01).exp());
        } else {
            let mut v = self.view();
            v.pan = v.pan + d * (1.0 / v.zoom);
            self.set_view(v);
        }
        cx.notify();
    }

    // ---- keyboard --------------------------------------------------------------------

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
            let is_name = matches!(target, Target::BoardName(_) | Target::LayerName(_));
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
                "z" if cmd => {
                    self.finish_editing();
                    self.undo();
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
                        Some(Shape::Text | Shape::Code | Shape::Math) => self.start_editing(Target::Text(id), false),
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

// ---- platform text input (typing, IME, paste) ---------------------------------------------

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
        None
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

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
        if let Some(r) = range {
            let t = self.edit_text().unwrap();
            let (a, b) = (t.utf16_to_char(r.start), t.utf16_to_char(r.end));
            let ed = self.editing.as_mut().unwrap();
            (ed.anchor, ed.caret) = (a, b);
        }
        self.insert_text(text);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace_text_in_range(range, new_text, window, cx);
    }

    fn paste(&mut self, item: ClipboardItem, _window: &mut Window, cx: &mut Context<Self>) {
        if self.preview.is_some() || self.present.is_some() {
            return;
        }
        if self.editing.is_none() && self.paste_images(&item, cx) {
            return;
        }
        let Some(text) = item.text() else { return };
        if self.editing.is_some() {
            let is_name = matches!(self.editing.as_ref().unwrap().target, Target::BoardName(_) | Target::LayerName(_));
            self.insert_text(if is_name { text.lines().next().unwrap_or("") } else { &text });
        } else {
            self.paste_text(&text);
        }
        cx.notify();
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
