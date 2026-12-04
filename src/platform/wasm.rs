use std::future::Future;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen(module = "/src/platform/glue.js")]
extern "C" {
    fn idb_get(key: &str) -> js_sys::Promise;
    fn idb_del(key: &str) -> js_sys::Promise;
    fn idb_keys(prefix: &str) -> js_sys::Promise;
    fn decode_image(src: &JsValue) -> js_sys::Promise;
    fn take_image(k: u32) -> JsValue;
    fn take_board(k: u32) -> Option<String>;
    fn pick_images();
    fn inbox_take() -> Option<String>;
    fn install();
    fn pen_info() -> f64;
    fn pen_recent() -> bool;
    #[wasm_bindgen(js_name = now_ms)]
    fn js_now_ms() -> f64;
    fn prefers_dark() -> bool;
    fn set_page_dark(on: bool);
    #[wasm_bindgen(js_name = format_time)]
    fn js_format_time(ms: f64) -> String;
    fn idb_set(key: &str, value: &str) -> js_sys::Promise;
    fn ls_get(key: &str) -> Option<String>;
    fn ls_remove(key: &str);
    fn request_persist() -> js_sys::Promise;
    fn download_bytes(name: &str, mime: &str, data: &[u8]);
    fn pick_text_file(accept: &str) -> js_sys::Promise;
    fn svg_to_png(svg: &str, w: f64, h: f64, scale: f64) -> js_sys::Promise;
    fn page_url() -> String;
    fn copy_text(text: &str) -> js_sys::Promise;
    #[wasm_bindgen(js_name = can_save_in_place)]
    fn js_can_save_in_place() -> bool;
    fn save_board_in_place(board: &str, suggested_name: &str, data: &str, choose_location: bool) -> js_sys::Promise;
    fn link_picked_file(board: &str);
    #[wasm_bindgen(js_name = unlink_file)]
    fn js_unlink_file(board: &str);
    fn user_agent() -> String;
    fn show_crash(details: &str, report_url: &str);
}

pub fn can_save_in_place() -> bool {
    js_can_save_in_place()
}

pub fn save_in_place(_cx: &mut gpui::App, board: &str, file_name: &str, data: &str, choose_location: bool) -> impl Future<Output = super::FileSave> + use<> {
    let p = JsFuture::from(save_board_in_place(board, file_name, data, choose_location));
    async move {
        match p.await {
            Ok(v) => v.as_string().map_or(super::FileSave::Cancelled, super::FileSave::Saved),
            Err(_) => super::FileSave::Failed,
        }
    }
}

pub fn link_opened_file(board: Option<&str>) {
    link_picked_file(board.unwrap_or(""))
}

pub fn unlink_file(board: &str) {
    js_unlink_file(board)
}

pub async fn kv_read(key: &str) -> Result<Option<String>, ()> {
    JsFuture::from(idb_get(key)).await.map(|v| v.as_string()).map_err(|_| ())
}

pub async fn kv_set(key: &str, value: &str) -> bool {
    JsFuture::from(idb_set(key, value)).await.is_ok()
}

pub async fn kv_del(key: &str) -> bool {
    JsFuture::from(idb_del(key)).await.is_ok()
}

pub async fn kv_keys(prefix: &str) -> Option<Vec<String>> {
    let v = JsFuture::from(idb_keys(prefix)).await.ok()?;
    serde_json::from_str(&v.as_string()?).ok()
}

pub fn legacy_get(key: &str) -> Option<String> {
    ls_get(key)
}

fn decoded(v: JsValue) -> Option<super::Decoded> {
    if v.is_null() || v.is_undefined() {
        return None;
    }
    let get = |k: &str| js_sys::Reflect::get(&v, &JsValue::from_str(k)).ok();
    let w = get("w")?.as_f64()? as u32;
    let h = get("h")?.as_f64()? as u32;
    let rgba = js_sys::Uint8Array::new(&get("rgba")?).to_vec();
    let url = get("url")?.as_string()?;
    let expected = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    (w > 0 && h > 0 && rgba.len() == expected).then_some(super::Decoded { w, h, rgba, url })
}

pub fn decode_bytes(bytes: &[u8]) -> impl Future<Output = Option<super::Decoded>> + use<> {
    let arr = js_sys::Uint8Array::from(bytes);
    let p = JsFuture::from(decode_image(&arr.into()));
    async move { decoded(p.await.ok()?) }
}

pub fn decode_url(url: &str) -> impl Future<Output = Option<super::Decoded>> + use<> {
    let p = JsFuture::from(decode_image(&JsValue::from_str(url)));
    async move { decoded(p.await.ok()?) }
}

pub fn take_decoded(key: u32) -> Option<super::Decoded> {
    decoded(take_image(key))
}

pub fn pick_image_files(_cx: &mut gpui::App) {
    pick_images()
}

pub fn install_input() {
    install()
}

pub fn inbox() -> Vec<super::Inbox> {
    let mut msgs: Vec<super::Inbox> = super::take_notices().collect();
    let Some(s) = inbox_take() else { return msgs };
    let Ok(v) = serde_json::from_str::<Vec<serde_json::Value>>(&s) else { return msgs };
    let f = |m: &serde_json::Value, k: &str| m.get(k).and_then(|x| x.as_f64()).map_or(f32::NAN, |x| x as f32);
    msgs.extend(v.iter().filter_map(|m| match m.get("t")?.as_str()? {
        "pinch" => Some(super::Inbox::Pinch {
            phase: m.get("p")?.as_u64()? as u8,
            dist: f(m, "dist"),
            x: f(m, "x"),
            y: f(m, "y"),
        }),
        "img" => Some(super::Inbox::Image { key: m.get("k")?.as_u64()? as u32, x: f(m, "x"), y: f(m, "y") }),
        "board" => Some(super::Inbox::Board(take_board(m.get("k")?.as_u64()? as u32)?)),
        "err" => Some(super::Inbox::Error(m.get("m")?.as_str()?.to_string())),
        "tpl" => Some(super::Inbox::TemplateLink(m.get("s")?.as_str()?.to_string())),
        "shared-board" => Some(super::Inbox::BoardLink(m.get("s")?.as_str()?.to_string())),
        _ => None,
    }));
    msgs
}

pub fn pen_pressure() -> Option<f32> {
    let p = pen_info();
    (p >= 0.0).then_some(p as f32)
}

pub fn pen_active() -> bool {
    pen_recent()
}

pub fn now_ms() -> f64 {
    js_now_ms()
}

pub fn system_dark(_cx: &gpui::App) -> bool {
    prefers_dark()
}

pub fn page_dark(on: bool) {
    set_page_dark(on)
}

pub fn format_time(ms: f64) -> String {
    js_format_time(ms)
}

pub fn legacy_remove(key: &str) {
    ls_remove(key)
}

pub fn persist() -> impl Future<Output = bool> + use<> {
    let p = JsFuture::from(request_persist());
    async move { p.await.ok().and_then(|v| v.as_bool()).unwrap_or(true) }
}

pub fn save_file(_cx: &mut gpui::App, name: &str, mime: &str, data: Vec<u8>) -> impl Future<Output = Option<String>> + use<> {
    download_bytes(name, mime, &data);
    let saved = name.to_string();
    async move { Some(saved) }
}

pub fn pick_file(_cx: &mut gpui::App, accept: &str) -> impl Future<Output = Option<String>> + use<> {
    let p = JsFuture::from(pick_text_file(accept));
    async move { p.await.ok()?.as_string() }
}

pub fn png_from_svg(svg: &str, w: f32, h: f32, scale: f32) -> impl Future<Output = Option<Vec<u8>>> + use<> {
    let p = JsFuture::from(svg_to_png(svg, w as f64, h as f64, scale as f64));
    async move { Some(js_sys::Uint8Array::new(&p.await.ok()?).to_vec()) }
}

pub fn link_base() -> String {
    page_url()
}

pub fn copy_to_clipboard(_cx: &mut gpui::App, text: &str) -> impl Future<Output = bool> + use<> {
    let p = JsFuture::from(copy_text(text));
    async move { p.await.ok().and_then(|v| v.as_bool()).unwrap_or(false) }
}

pub const STORAGE_PLACE: &str = "in this browser";
pub fn app_label() -> String {
    "Sketcha web app".to_string()
}

pub fn record_crash(details: &str) {
    let details = format!("{details}\n{}", user_agent());
    show_crash(&details, &crate::crash::issue_url(&details));
}

pub fn take_last_crash() -> Option<String> {
    None
}
