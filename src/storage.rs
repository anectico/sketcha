//! Persistence: boards autosave to IndexedDB (an app data folder natively); images,
//! version history and the shape library live under their own keys. Single boards can be
//! saved to / opened from `.board.json` files.

use crate::scene::*;
use crate::web;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

const KEY: &str = "ex-concept/boards/v1";
const FILE_TYPE: &str = "ex-concept-board";
pub const FILE_PREFIX: &str = "ex-concept/file/";
const HISTORY_PREFIX: &str = "ex-concept/history/";
const LIBRARY_KEY: &str = "ex-concept/library/v1";

/// Image files by id (data URLs).
pub type Files = BTreeMap<String, String>;

#[derive(Serialize, Deserialize)]
pub struct Saved {
    pub boards: Vec<Doc>,
    pub active: usize,
    #[serde(default)]
    pub dark: Option<bool>,
}

#[derive(Serialize)]
struct SavedRef<'a> {
    boards: &'a [Doc],
    active: usize,
    dark: Option<bool>,
}

/// Loads saved boards (migrating from the old localStorage copy if needed).
pub async fn load() -> Option<Saved> {
    let raw = match web::kv_get(KEY).await {
        Some(s) => s,
        None => web::legacy_get(KEY)?,
    };
    serde_json::from_str::<Saved>(&raw).ok().filter(|s| !s.boards.is_empty()).map(|mut s| {
        s.boards.iter_mut().for_each(fix_ids);
        s.active = s.active.min(s.boards.len() - 1);
        s
    })
}

pub fn serialize(boards: &[Doc], active: usize, dark: bool) -> Option<String> {
    serde_json::to_string(&SavedRef { boards, active, dark: Some(dark) }).ok()
}

// ---- image files ------------------------------------------------------------------------

/// Content id for an image data URL: SHA-256, truncated to 128 bits (32 hex chars).
pub fn file_id(url: &str) -> String {
    use sha2::{Digest, Sha256};
    let d = Sha256::digest(url.as_bytes());
    d[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// Older 64-bit FNV-1a ids (16 hex chars), still accepted for existing data.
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
    web::kv_get(&format!("{FILE_PREFIX}{id}")).await
}

pub async fn save_file(id: &str, url: &str) -> bool {
    web::kv_set(&format!("{FILE_PREFIX}{id}"), url).await
}

/// Stores an imported image only if nothing is stored under its id yet, so an import can
/// never replace an existing image. Returns false if a different image already uses the id.
pub async fn save_file_if_new(id: &str, url: &str) -> bool {
    match load_file(id).await {
        Some(existing) => existing == url,
        None => save_file(id, url).await,
    }
}

/// Deletes stored images that no board, version or library item uses.
pub async fn collect_garbage(used: HashSet<String>) {
    for key in web::kv_keys(FILE_PREFIX).await {
        if !used.contains(&key[FILE_PREFIX.len()..]) {
            web::kv_del(&key).await;
        }
    }
}

pub fn files_used<'a>(els: impl IntoIterator<Item = &'a Element>) -> HashSet<String> {
    els.into_iter().filter_map(|e| e.file.clone()).collect()
}

// ---- version history ------------------------------------------------------------------

#[derive(Clone, Serialize, Deserialize)]
pub struct Version {
    /// Milliseconds since the epoch.
    pub at: f64,
    #[serde(default)]
    pub name: Option<String>,
    pub elements: Vec<Element>,
    pub layers: Vec<Layer>,
    pub paper: Paper,
}

pub async fn load_history(uid: &str) -> Vec<Version> {
    let Some(raw) = web::kv_get(&format!("{HISTORY_PREFIX}{uid}")).await else { return Vec::new() };
    let mut v: Vec<Version> = serde_json::from_str(&raw).unwrap_or_default();
    v.retain_mut(|ver| {
        let mut d = Doc::new("");
        d.elements = std::mem::take(&mut ver.elements);
        d.layers = std::mem::take(&mut ver.layers);
        fix_ids(&mut d);
        ver.elements = d.elements;
        ver.layers = d.layers;
        ver.at.is_finite()
    });
    v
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
    let mut used = HashSet::new();
    for key in web::kv_keys(HISTORY_PREFIX).await {
        if let Some(raw) = web::kv_get(&key).await {
            if let Ok(v) = serde_json::from_str::<Vec<Version>>(&raw) {
                used.extend(v.iter().flat_map(|ver| files_used(&ver.elements)));
            }
        }
    }
    used
}

/// Keeps recent versions dense and older ones sparse: everything from the last hour,
/// then one per hour for a day, then one per day; named versions are always kept.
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

// ---- shape library -----------------------------------------------------------------------

#[derive(Clone, Serialize, Deserialize)]
pub struct LibItem {
    pub name: String,
    pub elements: Vec<Element>,
}

pub async fn load_library() -> Vec<LibItem> {
    let Some(raw) = web::kv_get(LIBRARY_KEY).await else { return Vec::new() };
    let mut items: Vec<LibItem> = serde_json::from_str(&raw).unwrap_or_default();
    items.retain_mut(|it| {
        let mut d = Doc::new("");
        d.elements = std::mem::take(&mut it.elements);
        fix_ids(&mut d);
        it.elements = d.elements;
        !it.elements.is_empty()
    });
    items
}

pub async fn save_library(items: &[LibItem]) -> bool {
    match serde_json::to_string(items) {
        Ok(s) => web::kv_set(LIBRARY_KEY, &s).await,
        Err(_) => false,
    }
}

pub async fn save(json: String) -> bool {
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
struct BackupRef<'a> {
    boards: &'a [Doc],
    active: usize,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    files: Files,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum AnyFile {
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

/// Accepts a single-board file, a full backup, or a bare board. Imported boards get
/// fresh ids so they never share history with existing ones.
pub fn boards_from_file(text: &str) -> Result<(Vec<Doc>, Files), String> {
    let file: AnyFile = serde_json::from_str(text).map_err(|e| {
        let msg = e.to_string();
        if msg.contains("did not match any variant") { "not an ex-concept board file".to_string() } else { msg }
    })?;
    let (mut docs, files) = match file {
        AnyFile::Board { board, files } => (vec![board], files),
        AnyFile::Bare(board) => (vec![board], Files::new()),
        AnyFile::Backup { boards, files } => (boards, files),
    };
    if docs.is_empty() {
        return Err("the file has no boards".into());
    }
    for d in &mut docs {
        fix_ids(d);
        d.uid = new_uid();
    }
    // Only keep well-formed image data that is actually referenced.
    let used: HashSet<String> = files_used(docs.iter().flat_map(|d| &d.elements));
    let files = files
        .into_iter()
        .filter(|(id, url)| {
            // Ids are content hashes: an entry whose id does not match its data is rejected, so an
            // imported file can never replace a different stored image.
            used.contains(id) && url.starts_with("data:image/") && url.len() < 40_000_000 && id_matches(id, url)
        })
        .collect();
    Ok((docs, files))
}

/// Repairs untrusted or old data so the app can rely on its invariants: drops malformed
/// elements, fixes table shapes, clamps numbers and makes sure new ids are fresh.
pub fn fix_ids(d: &mut Doc) {
    d.elements.retain_mut(|e| {
        if !e.is_finite() {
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
        match e.shape {
            Shape::Table => {
                let Some(t) = &mut e.table else { return false };
                if t.rows.is_empty() || t.cols.is_empty() || t.rows.len() > 500 || t.cols.len() > 100 {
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
            Shape::Image => e.file.as_ref().is_some_and(|f| f.len() <= 64 && f.chars().all(|c| c.is_ascii_hexdigit())),
            _ => true,
        }
    });
    let max = d.elements.iter().map(|e| e.id).max().unwrap_or(0);
    d.next_id = d.next_id.max(max + 1);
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
    if !(d.pan.x.is_finite() && d.pan.y.is_finite()) {
        d.pan = v2(0., 0.);
    }
    if d.uid.is_empty() || d.uid.len() > 64 || !d.uid.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        d.uid = new_uid();
    }
}
