use crate::model::scene::*;
use crate::platform as web;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};

const KEY: &str = "ex-concept/boards/v1";
const FILE_TYPE: &str = "ex-concept-board";
pub const FILE_PREFIX: &str = "ex-concept/file/";
const HISTORY_PREFIX: &str = "ex-concept/history/";
const LIBRARY_KEY: &str = "ex-concept/library/v1";
const TEMPLATES_KEY: &str = "ex-concept/templates/v1";
const LAST_BACKUP_KEY: &str = "ex-concept/last-backup";
const TEMPLATE_FILE_TYPE: &str = "sketcha-template";
const UNREADABLE_PREFIX: &str = "ex-concept/unreadable/";

#[derive(Clone, Copy, PartialEq)]
enum SaveGate {
    Open,
    Recheck,
    Closed,
}

thread_local! {
    static SAVE_GATE: Cell<SaveGate> = const { Cell::new(SaveGate::Open) };
    static FILES_WRITTEN: std::cell::RefCell<HashSet<String>> = Default::default();
    static HISTORY_SCANNED: Cell<bool> = const { Cell::new(false) };
    static LIBRARY_GATE: Cell<SaveGate> = const { Cell::new(SaveGate::Open) };
    static TEMPLATES_GATE: Cell<SaveGate> = const { Cell::new(SaveGate::Open) };
    static HISTORY_QUEUE: std::cell::RefCell<HashMap<String, Vec<Version>>> = Default::default();
}

pub type Files = BTreeMap<String, String>;

#[derive(Serialize, Deserialize)]
pub struct Saved {
    pub boards: Vec<Doc>,
    pub active: usize,
    #[serde(default)]
    pub dark: Option<bool>,
    #[serde(default, deserialize_with = "lenient_u8")]
    pub panel: Option<u8>,
}

fn lenient_u8<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u8>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_u64().and_then(|n| u8::try_from(n).ok()))
}

#[derive(Serialize)]
struct SavedRef<'a> {
    boards: &'a [Doc],
    active: usize,
    dark: Option<bool>,
    panel: u8,
}

async fn read_saved() -> Result<Option<String>, ()> {
    match web::kv_read(KEY).await {
        Ok(found) => Ok(found),
        Err(()) => web::kv_read(KEY).await,
    }
}

async fn read_stored_raw() -> Result<Option<String>, ()> {
    match read_saved().await? {
        Some(s) => Ok(Some(s)),
        None => Ok(web::legacy_get(KEY)),
    }
}

fn parse_saved(raw: &str) -> Option<Saved> {
    serde_json::from_str::<Saved>(raw).ok().filter(|s| !s.boards.is_empty())
}

async fn back_up_unreadable(what: &str, raw: &str) -> bool {
    let prefix = format!("{UNREADABLE_PREFIX}{what}/");
    let Some(existing) = web::kv_keys(&prefix).await else { return false };
    for key in existing {
        match web::kv_read(&key).await {
            Ok(Some(kept)) if kept == raw => return true,
            Ok(_) => {}
            Err(()) => return false,
        }
    }
    web::kv_set(&format!("{prefix}{}", web::now_ms() as u64), raw).await
}

async fn gate_after_reread(read: Result<Option<String>, ()>, what: &str, holds_data: fn(&str) -> Option<bool>) -> SaveGate {
    let gate = match read {
        Err(()) => SaveGate::Recheck,
        Ok(None) => SaveGate::Open,
        Ok(Some(raw)) => match holds_data(&raw) {
            Some(true) => SaveGate::Closed,
            Some(false) => SaveGate::Open,
            None if back_up_unreadable(what, &raw).await => SaveGate::Open,
            None => SaveGate::Recheck,
        },
    };
    if gate == SaveGate::Closed {
        let advice = if what == "boards" { "use Backup all, then reload the page" } else { "reload the page" };
        web::notify(&format!("The saved {what} couldn't be read at startup and won't be overwritten — {advice}"));
    }
    gate
}

fn boards_hold_data(raw: &str) -> Option<bool> {
    serde_json::from_str::<Saved>(raw).ok().map(|s| !s.boards.is_empty())
}

fn list_holds_data<T: DeserializeOwned>(raw: &str) -> Option<bool> {
    serde_json::from_str::<Vec<T>>(raw).ok().map(|items| !items.is_empty())
}

pub async fn load() -> Option<Saved> {
    let raw = match read_stored_raw().await {
        Ok(Some(s)) => s,
        Ok(None) => return None,
        Err(()) => {
            SAVE_GATE.set(SaveGate::Recheck);
            return None;
        }
    };
    let parsed = parse_saved(&raw);
    if parsed.is_none() && boards_hold_data(&raw) != Some(false) && !back_up_unreadable("boards", &raw).await {
        SAVE_GATE.set(SaveGate::Recheck);
    }
    parsed.map(|mut s| {
        s.boards.iter_mut().for_each(fix_ids);
        let mut uids = HashSet::new();
        for b in &mut s.boards {
            while !uids.insert(b.uid.clone()) {
                b.uid = new_uid();
            }
        }
        s.active = s.active.min(s.boards.len() - 1);
        s
    })
}

pub fn serialize(boards: &[Doc], active: usize, dark: bool, panel: u8) -> Option<String> {
    if SAVE_GATE.get() == SaveGate::Closed {
        return None;
    }
    serde_json::to_string(&SavedRef { boards, active, dark: Some(dark), panel }).ok()
}

pub fn file_id(url: &str) -> String {
    use sha2::{Digest, Sha256};
    let d = Sha256::digest(url.as_bytes());
    d[..16].iter().map(|b| format!("{b:02x}")).collect()
}

fn legacy_file_id(url: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in url.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    format!("{h:016x}")
}

fn id_matches(id: &str, url: &str) -> bool {
    match id.len() {
        32 => file_id(url) == id,
        16 => legacy_file_id(url) == id,
        _ => false,
    }
}

pub async fn load_file(id: &str) -> Option<String> {
    read_file(id).await.ok().flatten()
}

pub async fn read_file(id: &str) -> Result<Option<String>, ()> {
    web::kv_read(&format!("{FILE_PREFIX}{id}")).await
}

pub async fn save_file(id: &str, url: &str) -> bool {
    FILES_WRITTEN.with_borrow_mut(|w| w.insert(id.to_string()));
    web::kv_set(&format!("{FILE_PREFIX}{id}"), url).await
}

pub enum Stored {
    Saved,
    Conflict,
    Failed,
}

pub async fn save_file_if_new(id: &str, url: &str) -> Stored {
    FILES_WRITTEN.with_borrow_mut(|w| w.insert(id.to_string()));
    match read_file(id).await {
        Ok(Some(existing)) if existing == url => Stored::Saved,
        Ok(Some(_)) => Stored::Conflict,
        Ok(None) if save_file(id, url).await => Stored::Saved,
        Ok(None) | Err(()) => Stored::Failed,
    }
}

fn referenced_file_ids(raw: &str) -> impl Iterator<Item = String> + '_ {
    raw.split('"')
        .filter(|s| matches!(s.len(), 16 | 32) && s.chars().all(|c| c.is_ascii_hexdigit()))
        .map(str::to_string)
}

async fn files_in_stored_data() -> Option<HashSet<String>> {
    let mut keys = vec![KEY.to_string(), LIBRARY_KEY.to_string(), TEMPLATES_KEY.to_string()];
    keys.extend(web::kv_keys(UNREADABLE_PREFIX).await?);
    let mut used: HashSet<String> = web::legacy_get(KEY).iter().flat_map(|raw| referenced_file_ids(raw)).collect();
    for key in keys {
        if let Some(raw) = web::kv_read(&key).await.ok()? {
            used.extend(referenced_file_ids(&raw));
        }
    }
    Some(used)
}

pub async fn collect_garbage(mut used: HashSet<String>) {
    if !HISTORY_SCANNED.get() {
        return;
    }
    let Some(stored) = web::kv_keys(FILE_PREFIX).await else { return };
    let Some(in_stored_data) = files_in_stored_data().await else { return };
    used.extend(in_stored_data);
    for key in stored {
        let unused = |id: &str| !used.contains(id) && !FILES_WRITTEN.with_borrow(|w| w.contains(id));
        if key.strip_prefix(FILE_PREFIX).is_some_and(unused) {
            web::kv_del(&key).await;
        }
    }
}

pub fn files_used<'a>(els: impl IntoIterator<Item = &'a Element>) -> HashSet<String> {
    els.into_iter().filter_map(|e| e.file.clone()).collect()
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Version {
    pub at: f64,
    #[serde(default)]
    pub name: Option<String>,
    pub elements: Vec<Element>,
    pub layers: Vec<Layer>,
    pub paper: Paper,
}

pub async fn load_history(uid: &str) -> Vec<Version> {
    match web::kv_read(&format!("{HISTORY_PREFIX}{uid}")).await {
        Ok(Some(raw)) => parse_history(&raw).unwrap_or_default(),
        _ => Vec::new(),
    }
}

async fn read_history_for_update(uid: &str) -> Result<Vec<Version>, ()> {
    let Some(raw) = web::kv_read(&format!("{HISTORY_PREFIX}{uid}")).await? else { return Ok(Vec::new()) };
    match parse_history(&raw) {
        Some(v) => Ok(v),
        None if back_up_unreadable(&format!("history/{uid}"), &raw).await => Ok(Vec::new()),
        None => Err(()),
    }
}

fn parse_history(raw: &str) -> Option<Vec<Version>> {
    let mut v: Vec<Version> = serde_json::from_str(raw).ok()?;
    v.retain_mut(|ver| {
        let mut d = Doc::new("");
        d.elements = std::mem::take(&mut ver.elements);
        d.layers = std::mem::take(&mut ver.layers);
        fix_ids(&mut d);
        ver.elements = d.elements;
        ver.layers = d.layers;
        if let Some(name) = &mut ver.name {
            clip_name(name);
        }
        ver.at.is_finite()
    });
    Some(v)
}

pub async fn save_history(uid: &str, versions: &[Version]) -> bool {
    match serde_json::to_string(versions) {
        Ok(s) => web::kv_set(&format!("{HISTORY_PREFIX}{uid}"), &s).await,
        Err(_) => false,
    }
}

pub async fn delete_history(uid: &str) {
    web::kv_del(&format!("{HISTORY_PREFIX}{uid}")).await;
}

pub async fn all_history_files() -> HashSet<String> {
    HISTORY_SCANNED.set(false);
    let mut used = HashSet::new();
    let Some(keys) = web::kv_keys(HISTORY_PREFIX).await else { return used };
    for key in keys {
        match web::kv_read(&key).await {
            Ok(raw) => used.extend(raw.iter().flat_map(|raw| referenced_file_ids(raw))),
            Err(()) => return used,
        }
    }
    HISTORY_SCANNED.set(true);
    used
}

pub async fn append_history(uid: &str, v: Version) -> Option<Vec<Version>> {
    let busy = HISTORY_QUEUE.with_borrow_mut(|q| match q.get_mut(uid) {
        Some(waiting) => {
            waiting.push(v);
            true
        }
        None => {
            q.insert(uid.to_string(), vec![v]);
            false
        }
    });
    if busy {
        return None;
    }
    let Ok(mut h) = read_history_for_update(uid).await else {
        HISTORY_QUEUE.with_borrow_mut(|q| q.remove(uid));
        return None;
    };
    loop {
        let batch = HISTORY_QUEUE.with_borrow_mut(|q| {
            let batch = q.get_mut(uid).map(std::mem::take).unwrap_or_default();
            if batch.is_empty() {
                q.remove(uid);
            }
            batch
        });
        let Some(now) = batch.iter().map(|v| v.at).reduce(f64::max) else { break };
        h.extend(batch);
        thin_history(&mut h, now);
        save_history(uid, &h).await;
    }
    Some(h)
}

pub fn thin_history(v: &mut Vec<Version>, now: f64) {
    v.sort_by(|a, b| a.at.total_cmp(&b.at));
    let mut keep = vec![false; v.len()];
    let mut last_bucket: Option<(u8, i64)> = None;
    for i in (0..v.len()).rev() {
        let age = now - v[i].at;
        let bucket = if age < 3_600_000.0 {
            None
        } else if age < 86_400_000.0 {
            Some((1u8, (v[i].at / 3_600_000.0) as i64))
        } else {
            Some((2u8, (v[i].at / 86_400_000.0) as i64))
        };
        keep[i] = v[i].name.is_some()
            || match bucket {
                None => true,
                Some(b) => last_bucket != Some(b),
            };
        if keep[i] && bucket.is_some() {
            last_bucket = bucket;
        }
    }
    let mut i = 0;
    v.retain(|_| {
        i += 1;
        keep[i - 1]
    });
    while v.len() > 80 {
        match v.iter().position(|x| x.name.is_none()) {
            Some(p) => v.remove(p),
            None => v.remove(0),
        };
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct LibItem {
    pub name: String,
    pub elements: Vec<Element>,
}

type Gate = std::thread::LocalKey<Cell<SaveGate>>;

async fn load_list<T: DeserializeOwned>(key: &str, gate: &'static Gate, what: &str, clean: fn(Vec<T>) -> Vec<T>) -> Vec<T> {
    let raw = match web::kv_read(key).await {
        Ok(Some(raw)) => raw,
        Ok(None) => return Vec::new(),
        Err(()) => {
            gate.set(SaveGate::Recheck);
            return Vec::new();
        }
    };
    let parsed = serde_json::from_str::<Vec<T>>(&raw).ok().map(clean);
    if parsed.is_none() && !back_up_unreadable(what, &raw).await {
        gate.set(SaveGate::Recheck);
    }
    parsed.unwrap_or_default()
}

async fn save_list<T: Serialize + DeserializeOwned>(key: &str, gate: &'static Gate, what: &str, items: &[T]) -> bool {
    if gate.get() == SaveGate::Recheck {
        gate.set(gate_after_reread(web::kv_read(key).await, what, list_holds_data::<T>).await);
    }
    if gate.get() != SaveGate::Open {
        return false;
    }
    match serde_json::to_string(items) {
        Ok(s) => web::kv_set(key, &s).await,
        Err(_) => false,
    }
}

pub async fn load_library() -> Vec<LibItem> {
    load_list(LIBRARY_KEY, &LIBRARY_GATE, "library", clean_library).await
}

fn clean_library(mut items: Vec<LibItem>) -> Vec<LibItem> {
    items.retain_mut(|it| {
        let mut d = Doc::new("");
        d.elements = std::mem::take(&mut it.elements);
        fix_ids(&mut d);
        it.elements = d.elements;
        clip_name(&mut it.name);
        !it.elements.is_empty()
    });
    items
}

pub async fn save_library(items: &[LibItem]) -> bool {
    save_list(LIBRARY_KEY, &LIBRARY_GATE, "library", items).await
}

#[derive(Clone, Serialize, Deserialize)]
pub struct UserTemplate {
    pub name: String,
    pub board: Doc,
}

impl UserTemplate {
    pub fn from_board(doc: &Doc, name: String) -> UserTemplate {
        let mut board = doc.clone();
        board.undo.clear();
        board.redo.clear();
        board.uid = new_uid();
        board.pan = v2(0., 0.);
        board.zoom = 1.0;
        UserTemplate { name, board }
    }

    pub fn same_content(&self, other: &UserTemplate) -> bool {
        let content = |t: &UserTemplate| serde_json::to_string(&(&t.board.elements, &t.board.layers, &t.board.paper)).ok();
        content(self).is_some_and(|c| Some(c) == content(other))
    }

    fn clean(&mut self) {
        clip_name(&mut self.name);
        fix_ids(&mut self.board);
        self.board.uid = new_uid();
    }
}

pub async fn load_templates() -> Vec<UserTemplate> {
    load_list(TEMPLATES_KEY, &TEMPLATES_GATE, "templates", clean_templates).await
}

fn clean_templates(mut items: Vec<UserTemplate>) -> Vec<UserTemplate> {
    items.iter_mut().for_each(UserTemplate::clean);
    items
}

pub async fn save_templates(items: &[UserTemplate]) -> bool {
    save_list(TEMPLATES_KEY, &TEMPLATES_GATE, "templates", items).await
}

pub async fn load_last_backup() -> Option<f64> {
    let raw = web::kv_read(LAST_BACKUP_KEY).await.ok()??;
    raw.parse::<f64>().ok().filter(|t| t.is_finite() && *t > 0.0)
}

pub async fn save_last_backup(at: f64) -> bool {
    web::kv_set(LAST_BACKUP_KEY, &at.to_string()).await
}

const MAX_LINK_PAYLOAD: usize = 60_000;
const MAX_LINK_JSON: usize = 8 << 20;
const MAX_LINK_ELEMENTS: usize = 20_000;
const MAX_LINK_LAYERS: usize = 200;

pub struct SharedLink {
    pub payload: String,
    pub dropped_images: usize,
}

fn drop_images(board: &mut Doc) -> usize {
    let before = board.elements.len();
    board.elements.retain(|e| e.shape != Shape::Image);
    before - board.elements.len()
}

fn pack_link<T: Serialize>(value: &T, dropped_images: usize, too_large: &str) -> Result<SharedLink, String> {
    let json = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    let payload = URL_SAFE_NO_PAD.encode(miniz_oxide::deflate::compress_to_vec(&json, 9));
    if payload.len() > MAX_LINK_PAYLOAD {
        return Err(too_large.into());
    }
    Ok(SharedLink { payload, dropped_images })
}

fn unpack_link<T: DeserializeOwned>(payload: &str) -> Option<T> {
    if payload.len() > MAX_LINK_PAYLOAD * 2 {
        return None;
    }
    let packed = URL_SAFE_NO_PAD.decode(payload.trim().trim_end_matches('=')).ok()?;
    let json = miniz_oxide::inflate::decompress_to_vec_with_limit(&packed, MAX_LINK_JSON).ok()?;
    serde_json::from_slice(&json).ok()
}

fn within_link_limits(board: &Doc) -> bool {
    board.elements.len() <= MAX_LINK_ELEMENTS && board.layers.len() <= MAX_LINK_LAYERS
}

pub fn template_link(t: &UserTemplate) -> Result<SharedLink, String> {
    let mut t = t.clone();
    let dropped = drop_images(&mut t.board);
    pack_link(&t, dropped, "This template is too large for a link — use Export template file instead")
}

pub fn template_from_link(payload: &str) -> Option<UserTemplate> {
    let mut t: UserTemplate = unpack_link(payload)?;
    drop_images(&mut t.board);
    if !within_link_limits(&t.board) {
        return None;
    }
    t.clean();
    Some(t)
}

pub fn board_link(doc: &Doc) -> Result<SharedLink, String> {
    let mut board = doc.clone();
    let dropped = drop_images(&mut board);
    pack_link(&board, dropped, "This board is too large for a link — use Save board to file and send the file instead")
}

pub fn board_from_link(payload: &str) -> Option<Doc> {
    let mut board: Doc = unpack_link(payload)?;
    drop_images(&mut board);
    if !within_link_limits(&board) {
        return None;
    }
    clip_name(&mut board.name);
    fix_ids(&mut board);
    board.uid = new_uid();
    Some(board)
}

pub async fn save(json: String) -> bool {
    if SAVE_GATE.get() == SaveGate::Recheck {
        SAVE_GATE.set(gate_after_reread(read_stored_raw().await, "boards", boards_hold_data).await);
    }
    if SAVE_GATE.get() != SaveGate::Open {
        return false;
    }
    let ok = web::kv_set(KEY, &json).await;
    if ok {
        web::legacy_remove(KEY);
    }
    ok
}

#[derive(Serialize)]
struct BoardFileRef<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    version: u32,
    board: &'a Doc,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    files: Files,
}

#[derive(Serialize)]
struct TemplateFileRef<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    version: u32,
    template: &'a UserTemplate,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    files: Files,
}

#[derive(Serialize)]
struct BackupRef<'a> {
    boards: &'a [Doc],
    active: usize,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    files: Files,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum AnyFile {
    Template {
        template: UserTemplate,
        #[serde(default)]
        files: Files,
    },
    Board {
        board: Doc,
        #[serde(default)]
        files: Files,
    },
    Backup {
        boards: Vec<Doc>,
        #[serde(default)]
        files: Files,
    },
    Bare(Doc),
}

fn pick_files(all: &Files, used: HashSet<String>) -> Files {
    used.into_iter().filter_map(|id| all.get(&id).map(|u| (id, u.clone()))).collect()
}

pub fn board_to_file(doc: &Doc, files: &Files) -> String {
    let files = pick_files(files, files_used(&doc.elements));
    serde_json::to_string_pretty(&BoardFileRef { kind: FILE_TYPE, version: 1, board: doc, files }).unwrap_or_default()
}

pub fn boards_to_file(boards: &[Doc], files: &Files) -> String {
    let files = pick_files(files, files_used(boards.iter().flat_map(|b| &b.elements)));
    serde_json::to_string_pretty(&BackupRef { boards, active: 0, files }).unwrap_or_default()
}

pub fn template_to_file(t: &UserTemplate, files: &Files) -> String {
    let files = pick_files(files, files_used(&t.board.elements));
    serde_json::to_string_pretty(&TemplateFileRef { kind: TEMPLATE_FILE_TYPE, version: 1, template: t, files }).unwrap_or_default()
}

pub enum Imported {
    Boards(Vec<Doc>),
    Template(UserTemplate),
}

pub fn read_import(text: &str) -> Result<(Imported, Files), String> {
    let file: AnyFile = serde_json::from_str(text).map_err(|e| {
        let msg = e.to_string();
        if msg.contains("did not match any variant") { "not a Sketcha board or template file".to_string() } else { msg }
    })?;
    match file {
        AnyFile::Template { mut template, files } => {
            template.clean();
            let files = valid_files(files, files_used(&template.board.elements));
            Ok((Imported::Template(template), files))
        }
        AnyFile::Board { board, files } => boards_with_files(vec![board], files),
        AnyFile::Bare(board) => boards_with_files(vec![board], Files::new()),
        AnyFile::Backup { boards, files } => boards_with_files(boards, files),
    }
}

fn boards_with_files(mut docs: Vec<Doc>, files: Files) -> Result<(Imported, Files), String> {
    if docs.is_empty() {
        return Err("the file has no boards".into());
    }
    for d in &mut docs {
        fix_ids(d);
        d.uid = new_uid();
    }
    let files = valid_files(files, files_used(docs.iter().flat_map(|d| &d.elements)));
    Ok((Imported::Boards(docs), files))
}

fn valid_files(files: Files, used: HashSet<String>) -> Files {
    files
        .into_iter()
        .filter(|(id, url)| used.contains(id) && is_raster_data_url(url) && url.len() < 40_000_000 && id_matches(id, url))
        .collect()
}

fn is_raster_data_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("data:image/") else { return false };
    let payload = ["png", "jpeg", "webp", "gif"]
        .iter()
        .find_map(|kind| rest.strip_prefix(kind).and_then(|r| r.strip_prefix(";base64,")));
    payload.is_some_and(|b| !b.is_empty() && b.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'=')))
}

const MAX_NAME_CHARS: usize = 200;

fn clip_name(name: &mut String) {
    if let Some((cut, _)) = name.char_indices().nth(MAX_NAME_CHARS) {
        name.truncate(cut);
    }
}

const MAX_ID: u64 = 1 << 48;
const MAX_LAYER_ID: u32 = 1 << 20;
const MAX_COORD: f32 = 1e8;

pub fn fix_ids(d: &mut Doc) {
    let mut seen_layers = HashSet::new();
    d.layers.retain(|l| l.id <= MAX_LAYER_ID && seen_layers.insert(l.id));
    clip_name(&mut d.name);
    d.layers.iter_mut().for_each(|l| clip_name(&mut l.name));
    d.elements.retain_mut(|e| {
        let in_range = e.points.iter().all(|p| p.x.abs() <= MAX_COORD && p.y.abs() <= MAX_COORD);
        if !e.is_finite() || !in_range {
            return false;
        }
        let s = &mut e.style;
        s.width = if s.width.is_finite() { s.width.clamp(0.1, 100.0) } else { 2.0 };
        s.font_size = if s.font_size.is_finite() { s.font_size.clamp(2.0, 1000.0) } else { 24.0 };
        s.opacity = if s.opacity.is_finite() { s.opacity.clamp(0.0, 1.0) } else { 1.0 };
        s.roughness = if s.roughness.is_finite() { s.roughness.clamp(0.0, 5.0) } else { 1.0 };
        s.arrowhead = if s.arrowhead.is_finite() { s.arrowhead.clamp(0.1, 4.0) } else { 0.8 };
        e.pressures.retain(|p| p.is_finite());
        if !e.pressures.is_empty() && e.pressures.len() != e.points.len() {
            e.pressures.clear();
        }
        let min_points = match e.shape {
            Shape::Text | Shape::Code | Shape::Math | Shape::Table | Shape::Pencil => 1,
            _ => 2,
        };
        if e.points.is_empty() {
            return false;
        }
        while e.points.len() < min_points {
            let p = e.points[0];
            e.points.push(p);
        }
        if e.shape != Shape::Table {
            e.table = None;
        }
        if e.shape != Shape::Image {
            e.file = None;
        }
        if !e.shape.is_linear() {
            e.start_bind = None;
            e.end_bind = None;
        }
        match e.shape {
            Shape::Table => {
                let Some(t) = &mut e.table else { return false };
                if t.rows.is_empty() || t.cols.is_empty() || t.rows.len() > MAX_TABLE_ROWS || t.cols.len() > MAX_TABLE_COLS {
                    return false;
                }
                for v in t.rows.iter_mut().chain(t.cols.iter_mut()) {
                    *v = if v.is_finite() { v.clamp(4.0, 5000.0) } else { 40.0 };
                }
                let (rows, cols) = (t.rows.len(), t.cols.len());
                t.cells.resize(rows, Vec::new());
                for row in &mut t.cells {
                    row.resize(cols, Default::default());
                }
                true
            }
            Shape::Image => e.file.as_ref().is_some_and(|f| matches!(f.len(), 16 | 32) && f.chars().all(|c| c.is_ascii_hexdigit())),
            _ => true,
        }
    });
    let mut bindable = HashMap::new();
    for e in &d.elements {
        bindable.entry(e.id).or_insert(e.shape.bindable());
    }
    for e in &mut d.elements {
        let own = e.id;
        let valid = |b: &u64| *b != own && bindable.get(b) == Some(&true);
        e.start_bind = e.start_bind.filter(valid);
        e.end_bind = e.end_bind.filter(valid);
    }
    let mut seen = HashSet::new();
    let unique = d.elements.iter().all(|e| seen.insert(e.id));
    let max = d.elements.iter().flat_map(|e| std::iter::once(e.id).chain(e.group)).max().unwrap_or(0);
    if !unique || max >= MAX_ID || d.next_id >= MAX_ID {
        renumber(d);
    } else {
        d.next_id = d.next_id.max(max + 1);
    }
    if d.layers.is_empty() {
        d.layers = Doc::new("").layers;
    }
    if d.layer(d.active_layer).is_none() {
        d.active_layer = d.layers[0].id;
    }
    let first = d.layers[0].id;
    let ids: Vec<u32> = d.layers.iter().map(|l| l.id).collect();
    for e in &mut d.elements {
        if !ids.contains(&e.layer) {
            e.layer = first;
        }
    }
    if !(d.zoom.is_finite() && d.zoom > 0.0) {
        d.zoom = 1.0;
    }
    d.zoom = d.zoom.clamp(0.05, 30.0);
    if !(d.pan.x.abs() <= MAX_COORD && d.pan.y.abs() <= MAX_COORD) {
        d.pan = v2(0., 0.);
    }
    if d.uid.is_empty() || d.uid.len() > 64 || !d.uid.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        d.uid = new_uid();
    }
}

fn renumber(d: &mut Doc) {
    let mut ids: HashMap<u64, u64> = HashMap::new();
    for (e, new) in d.elements.iter().zip(1..) {
        ids.entry(e.id).or_insert(new);
    }
    let mut next = d.elements.len() as u64 + 1;
    let mut groups = HashMap::new();
    for (e, new) in d.elements.iter_mut().zip(1..) {
        e.id = new;
        e.start_bind = e.start_bind.and_then(|b| ids.get(&b).copied());
        e.end_bind = e.end_bind.and_then(|b| ids.get(&b).copied());
        e.group = e.group.map(|g| {
            *groups.entry(g).or_insert_with(|| {
                next += 1;
                next - 1
            })
        });
    }
    d.next_id = next;
}
