mod arrange;
mod arrows;
mod boards;
mod commands;
mod editing;
mod files;
mod hit;
mod images;
mod keyboard;
mod layers;
mod library;
#[cfg(not(target_family = "wasm"))]
pub mod menu;
#[cfg(not(target_family = "wasm"))]
pub mod updater;
mod pointer;
mod present;
mod tables;
mod templates;
mod touch;
mod undo;
mod versions;

use crate::math::MathLayout;
use crate::render::rough::Drawable;
use crate::model::scene::Element;
use crate::model::scene::*;
use crate::storage::{self, Files, LibItem, UserTemplate, Version};
use crate::content::templates::Template;
use crate::model::text::{Mark, RichText, parse_table};
use crate::render::theme;
use crate::platform::{self as web, Decoded, Inbox};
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
pub const RELEASES_URL: &str = "https://github.com/anectico/sketcha/releases/latest";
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
    TemplateName(usize),
}

impl Target {
    pub fn is_name(self) -> bool {
        matches!(self, Target::BoardName(_) | Target::LayerName(_) | Target::TemplateName(_))
    }
}

pub struct Editing {
    pub target: Target,
    pub caret: usize,
    pub anchor: usize,
    pub is_new: bool,
    pub typing: Option<Mark>,
    pub buffer: RichText,
    pub snapshot: Option<Snapshot>,
    pub composition: Option<(usize, usize)>,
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

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum PanelMode {
    #[default]
    Docked,
    IconDocked,
    IconFloating,
}

impl PanelMode {
    pub const ALL: [PanelMode; 3] = [PanelMode::Docked, PanelMode::IconDocked, PanelMode::IconFloating];

    pub fn label(self) -> &'static str {
        match self {
            PanelMode::Docked => "Always on the left",
            PanelMode::IconDocked => "Icon, opens on the left",
            PanelMode::IconFloating => "Icon, opens next to it",
        }
    }

    pub fn code(self) -> u8 {
        match self {
            PanelMode::Docked => 0,
            PanelMode::IconDocked => 1,
            PanelMode::IconFloating => 2,
        }
    }

    pub fn from_code(code: Option<u8>) -> Self {
        match code {
            Some(1) => PanelMode::IconDocked,
            Some(2) => PanelMode::IconFloating,
            _ => PanelMode::Docked,
        }
    }
}

pub struct PanelOpen {
    pub for_ids: Vec<u64>,
    pub at: V2,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Menu {
    File,
    Paper,
    Templates,
    Tools,
}

pub struct Present {
    pub frames: Vec<u64>,
    pub index: usize,
    saved: View,
    pub fitted_for: V2,
}

pub enum Incoming {
    Template(UserTemplate),
    Board(Doc),
}

pub struct Preview {
    pub index: usize,
    stash: (Vec<Element>, Vec<Layer>, Paper),
    active_layer: u32,
}

const VERSION_EVERY_MS: f64 = 120_000.0;
const SAVE_AT_LEAST_EVERY_MS: f64 = 5_000.0;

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
    marquee_base: Vec<u64>,
    pub eraser_partial: bool,
    pub space_down: bool,
    cursor: V2,
    pub bind_hover: Option<u64>,
    pub cache: crate::model::hash::FastMap<u64, (u64, Rc<Drawable>)>,
    pub bitmaps: Rc<std::cell::RefCell<crate::render::raster::BitmapCache>>,
    pub math: HashMap<u64, (u64, Rc<MathLayout>)>,
    pub confirm_close: Option<usize>,
    pub dirty: bool,
    dirty_since: Option<f64>,
    last_view_key: Option<(u32, u32, u32, usize)>,
    pub saved_ok: bool,
    pub viewport: V2,
    pub side: Option<Side>,
    pub toolbar_open: bool,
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
    pub panel_mode: PanelMode,
    pub panel_open: Option<PanelOpen>,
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
    pub templates: Vec<UserTemplate>,
    templates_changed: bool,
    templates_saving: bool,
    templates_save_failed: bool,
    last_backup: Option<f64>,
    waiting_imports: Vec<String>,
    storage_protected: bool,
    pub confirm_template_delete: Option<usize>,
    pub incoming: Option<Incoming>,
    pinching: bool,
    pinch_last: (f32, V2),
    touch_blocked: bool,
    touch_created: Option<Tool>,
    last_tap: (f64, V2, usize),
}

impl Whiteboard {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        web::install_input();
        cx.on_app_quit(|this, _| {
            this.finish_editing();
            let json = this.loaded.then(|| storage::serialize(&this.boards, this.active, this.dark, this.panel_mode.code())).flatten();
            async move {
                if let Some(json) = json {
                    storage::save(json).await;
                }
            }
        })
        .detach();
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
        cx.spawn(async move |this, cx| {
            let saved = storage::load().await;
            let library = storage::load_library().await;
            let templates = storage::load_templates().await;
            let loaded = this.update(cx, |this, cx| {
                let mut dark = None;
                let mut panel = None;
                this.cancel_drag();
                this.end_preview();
                this.stop_presenting();
                this.editing = None;
                this.selected.clear();
                match saved {
                    Some(s) => {
                        this.active = s.active.min(s.boards.len() - 1);
                        this.boards = s.boards;
                        dark = s.dark;
                        panel = s.panel;
                    }
                    None => {
                        this.boards = vec![crate::content::demo::welcome_board()];
                        this.active = 0;
                        this.dirty = true;
                    }
                }
                this.set_dark(dark.unwrap_or_else(|| web::system_dark(cx)));
                this.panel_mode = PanelMode::from_code(panel);
                this.library = library;
                this.templates = templates;
                let now = web::now_ms();
                for b in &this.boards {
                    this.last_version.insert(b.uid.clone(), now);
                }
                this.loaded = true;
                this.dirty = true;
                this.cache.clear();
                this.math.clear();
                this.import_waiting_files(cx);
                cx.notify();
            });
            if loaded.is_err() {
                return;
            }
            let protected = web::persist().await;
            let last_backup = match storage::load_last_backup().await {
                Some(at) => at,
                None => {
                    let first_seen = web::now_ms();
                    storage::save_last_backup(first_seen).await;
                    first_seen
                }
            };
            let _ = this.update(cx, |this, cx| {
                this.storage_protected = protected;
                this.last_backup = Some(last_backup);
                cx.notify();
            });
            let history_files = storage::all_history_files().await;
            let used = this.update(cx, |this, _| {
                let mut used = history_files;
                used.extend(this.files.keys().cloned());
                used.extend(storage::files_used(this.boards.iter().flat_map(|b| &b.elements)));
                used.extend(storage::files_used(this.library.iter().flat_map(|l| &l.elements)));
                used.extend(storage::files_used(this.templates.iter().flat_map(|t| &t.board.elements)));
                let stacks = this.boards.iter().flat_map(|b| b.undo.iter().chain(&b.redo));
                used.extend(storage::files_used(stacks.flat_map(|s| &s.elements)));
                used
            });
            if let Ok(used) = used {
                cx.spawn(async move |_| storage::collect_garbage(used).await).detach();
            }
            loop {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                let job = this.update(cx, |this, cx| {
                    this.version_tick(cx);
                    this.flush_templates(cx);
                    if this.loaded && this.dirty && !this.saving && this.preview.is_none() && this.save_due() {
                        this.dirty = false;
                        this.dirty_since = None;
                        cx.notify();
                        this.saving = true;
                        Some(storage::serialize(&this.boards, this.active, this.dark, this.panel_mode.code()))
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
            marquee_base: Vec::new(),
            eraser_partial: true,
            space_down: false,
            cursor: v2(400., 300.),
            bind_hover: None,
            cache: Default::default(),
            bitmaps: Default::default(),
            math: HashMap::new(),
            confirm_close: None,
            dirty: false,
            dirty_since: None,
            last_view_key: None,
            saved_ok: true,
            viewport: v2(1200., 800.),
            side: None,
            toolbar_open: false,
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
            panel_mode: PanelMode::Docked,
            panel_open: None,
            present: None,
            anim_seq: 0,
            history: Vec::new(),
            history_uid: String::new(),
            history_loading: false,
            preview: None,
            edited: HashSet::new(),
            last_version: HashMap::new(),
            library: Vec::new(),
            builtin_library: crate::content::templates::builtin_library(),
            templates: Vec::new(),
            templates_changed: false,
            templates_saving: false,
            templates_save_failed: false,
            last_backup: None,
            waiting_imports: Vec::new(),
            storage_protected: true,
            confirm_template_delete: None,
            incoming: None,
            pinching: false,
            pinch_last: (0.0, v2(0., 0.)),
            touch_blocked: false,
            touch_created: None,
            last_tap: (0.0, v2(0., 0.), 0),
        }
    }

    pub fn set_dark(&mut self, on: bool) {
        self.dark = on;
        theme::set_dark(on);
        web::page_dark(on);
        self.dirty = true;
    }

    pub fn doc(&self) -> &Doc {
        &self.boards[self.active]
    }

    pub fn doc_mut(&mut self) -> &mut Doc {
        &mut self.boards[self.active]
    }

    pub fn set_panel_mode(&mut self, mode: PanelMode) {
        self.panel_mode = mode;
        self.panel_open = None;
        self.dirty = true;
    }

    pub(crate) fn sync_panel_open(&mut self) {
        let matches = self.panel_open.as_ref().is_some_and(|o| {
            o.for_ids.len() == self.selected.len() && o.for_ids.iter().all(|id| self.selected.contains(id))
        });
        if !matches {
            self.panel_open = None;
        }
    }

    pub(crate) fn panel_behind_icon(&self) -> bool {
        self.panel_mode != PanelMode::Docked && !self.selected.is_empty()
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

    pub fn save(&mut self) {
        self.dirty = true;
    }

    fn save_due(&mut self) -> bool {
        let now = web::now_ms();
        let since = *self.dirty_since.get_or_insert(now);
        let view = self.view();
        let view_key = (view.pan.x.to_bits(), view.pan.y.to_bits(), view.zoom.to_bits(), self.active);
        let moving = self.last_view_key.replace(view_key) != Some(view_key);
        let busy = moving || !matches!(self.drag, Drag::None);
        !busy || now - since >= SAVE_AT_LEAST_EVERY_MS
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
}
