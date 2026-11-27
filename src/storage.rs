//! Persistence: all boards autosave to IndexedDB (a temp file natively); single boards
//! can be saved to / opened from `.board.json` files.

use crate::scene::Doc;
use crate::web;
use serde::{Deserialize, Serialize};

const KEY: &str = "ex-concept/boards/v1";
const FILE_TYPE: &str = "ex-concept-board";

#[derive(Serialize, Deserialize)]
pub struct Saved {
    pub boards: Vec<Doc>,
    pub active: usize,
}

#[derive(Serialize)]
struct SavedRef<'a> {
    boards: &'a [Doc],
    active: usize,
}

/// Loads saved boards (migrating from the old localStorage copy if needed).
pub async fn load() -> Option<Saved> {
    let raw = match web::kv_get(KEY).await {
        Some(s) => s,
        None => web::legacy_get(KEY)?,
    };
    serde_json::from_str::<Saved>(&raw).ok().filter(|s| !s.boards.is_empty()).map(|mut s| {
        s.boards.iter_mut().for_each(fix_ids);
        s
    })
}

pub fn serialize(boards: &[Doc], active: usize) -> Option<String> {
    serde_json::to_string(&SavedRef { boards, active }).ok()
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
}

#[derive(Deserialize)]
#[serde(untagged)]
enum AnyFile {
    Board { board: Doc },
    Backup { boards: Vec<Doc> },
    Bare(Doc),
}

pub fn board_to_file(doc: &Doc) -> String {
    serde_json::to_string_pretty(&BoardFileRef { kind: FILE_TYPE, version: 1, board: doc }).unwrap_or_default()
}

pub fn boards_to_file(boards: &[Doc]) -> String {
    serde_json::to_string_pretty(&SavedRef { boards, active: 0 }).unwrap_or_default()
}

/// Accepts a single-board file, a full backup, or a bare board.
pub fn boards_from_file(text: &str) -> Result<Vec<Doc>, String> {
    let file: AnyFile = serde_json::from_str(text).map_err(|e| {
        let msg = e.to_string();
        if msg.contains("did not match any variant") { "not an ex-concept board file".to_string() } else { msg }
    })?;
    let mut docs = match file {
        AnyFile::Board { board } | AnyFile::Bare(board) => vec![board],
        AnyFile::Backup { boards } => boards,
    };
    if docs.is_empty() {
        return Err("the file has no boards".into());
    }
    docs.iter_mut().for_each(fix_ids);
    Ok(docs)
}

/// Makes sure new elements and layers get fresh ids after loading.
fn fix_ids(d: &mut Doc) {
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
}
