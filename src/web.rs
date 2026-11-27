//! Browser integration (IndexedDB, downloads, file pickers, image decoding, touch and pen
//! input, SVG→PNG) with native fallbacks.

/// A decoded image: RGBA pixels plus a compact data URL for storage/export.
pub struct Decoded {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    pub url: String,
}

/// Input gathered by the page outside GPUI (touch pinch, dropped or picked images).
pub enum Inbox {
    /// Two-finger gesture: phase 0 start, 1 move, 2 end; distance and centre in px.
    Pinch { phase: u8, dist: f32, x: f32, y: f32 },
    /// A decoded image to place at (x, y) screen px, or the viewport centre if NaN.
    Image { key: u32, x: f32, y: f32 },
    /// Images that failed to load.
    Error(String),
}

#[cfg(target_family = "wasm")]
mod imp {
    use std::future::Future;
    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::JsFuture;

    #[wasm_bindgen(inline_js = r#"
const DB = 'ex-concept', STORE = 'kv';
let dbp = null;
function openDb(version) {
  return new Promise((res, rej) => {
    const r = version ? indexedDB.open(DB, version) : indexedDB.open(DB);
    r.onupgradeneeded = () => {
      if (!r.result.objectStoreNames.contains(STORE)) r.result.createObjectStore(STORE);
    };
    r.onsuccess = () => res(r.result);
    r.onerror = () => rej(r.error);
  });
}
function db() {
  if (!dbp) {
    dbp = (async () => {
      let d = await openDb();
      if (!d.objectStoreNames.contains(STORE)) {
        // Repair a database that exists without our store.
        const v = d.version + 1;
        d.close();
        d = await openDb(v);
      }
      return d;
    })().catch((e) => { dbp = null; throw e; });
  }
  return dbp;
}
export async function idb_del(key) {
  const d = await db();
  await new Promise((res, rej) => {
    const t = d.transaction(STORE, 'readwrite');
    t.objectStore(STORE).delete(key);
    t.oncomplete = () => res();
    t.onerror = () => rej(t.error);
  });
  return true;
}
export async function idb_keys(prefix) {
  const d = await db();
  const keys = await new Promise((res, rej) => {
    const r = d.transaction(STORE).objectStore(STORE).getAllKeys();
    r.onsuccess = () => res(r.result);
    r.onerror = () => rej(r.error);
  });
  return JSON.stringify(keys.filter((k) => typeof k === 'string' && k.startsWith(prefix)));
}
export async function idb_get(key) {
  const d = await db();
  return await new Promise((res, rej) => {
    const r = d.transaction(STORE).objectStore(STORE).get(key);
    r.onsuccess = () => res(r.result ?? null);
    r.onerror = () => rej(r.error);
  });
}
export async function idb_set(key, value) {
  const d = await db();
  await new Promise((res, rej) => {
    const t = d.transaction(STORE, 'readwrite');
    t.objectStore(STORE).put(value, key);
    t.oncomplete = () => res();
    t.onerror = () => rej(t.error);
    t.onabort = () => rej(t.error);
  });
  return true;
}
export function ls_get(key) { try { return localStorage.getItem(key); } catch (e) { return null; } }
export function ls_remove(key) { try { localStorage.removeItem(key); } catch (e) {} }
export function request_persist() {
  try { if (navigator.storage && navigator.storage.persist) navigator.storage.persist(); } catch (e) {}
}
function save_blob(name, blob) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url; a.download = name; a.style.display = 'none';
  document.body.appendChild(a); a.click(); a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 10000);
}
export function download_text(name, mime, data) { save_blob(name, new Blob([data], { type: mime })); }
export function download_bytes(name, mime, data) { save_blob(name, new Blob([data], { type: mime })); }
export function pick_text_file(accept) {
  return new Promise((res) => {
    const input = document.createElement('input');
    input.type = 'file'; input.accept = accept; input.style.display = 'none';
    document.body.appendChild(input);
    const done = (v) => { input.remove(); res(v); };
    input.addEventListener('change', async () => {
      const f = input.files && input.files[0];
      done(f ? await f.text() : null);
    });
    input.addEventListener('cancel', () => done(null));
    input.click();
  });
}
// ---- images ------------------------------------------------------------------------
const MAX_DIM = 2048;
const IMGS = new Map();
let imgKey = 1;
const INBOX = [];
function blobToDataUrl(blob) {
  return new Promise((res, rej) => {
    const r = new FileReader();
    r.onload = () => res(r.result);
    r.onerror = () => rej(r.error);
    r.readAsDataURL(blob);
  });
}
async function decodeBlob(blob, keepUrl) {
  const bmp = await createImageBitmap(blob);
  const s = Math.min(1, MAX_DIM / Math.max(bmp.width, bmp.height));
  const w = Math.max(1, Math.round(bmp.width * s)), h = Math.max(1, Math.round(bmp.height * s));
  const c = document.createElement('canvas');
  c.width = w; c.height = h;
  const g = c.getContext('2d');
  g.drawImage(bmp, 0, 0, w, h);
  if (bmp.close) bmp.close();
  const rgba = new Uint8Array(g.getImageData(0, 0, w, h).data.buffer);
  let url = keepUrl;
  if (!url) {
    const small = s === 1 && blob.size < 1500000 && /^image\/(png|jpeg|webp|gif)$/.test(blob.type);
    if (small) url = await blobToDataUrl(blob);
    else {
      url = c.toDataURL('image/webp', 0.9);
      if (!url.startsWith('data:image/webp')) {
        let opaque = true;
        for (let i = 3; i < rgba.length; i += 4) if (rgba[i] < 255) { opaque = false; break; }
        url = opaque ? c.toDataURL('image/jpeg', 0.9) : c.toDataURL('image/png');
      }
    }
  }
  return { w, h, rgba, url };
}
/// src: Uint8Array of file bytes, or a data: URL string.
export async function decode_image(src) {
  if (typeof src === 'string') {
    const blob = await (await fetch(src)).blob();
    return await decodeBlob(blob, src);
  }
  return await decodeBlob(new Blob([src]), null);
}
function queueFiles(files, x, y) {
  for (const f of files) {
    if (!f.type.startsWith('image/')) { INBOX.push({ t: 'err', m: `${f.name} is not an image` }); continue; }
    decodeBlob(f, null).then((d) => {
      const k = imgKey++;
      IMGS.set(k, d);
      INBOX.push({ t: 'img', k, x, y });
      x += 24; y += 24;
    }).catch(() => INBOX.push({ t: 'err', m: `Couldn't read ${f.name}` }));
  }
}
export function take_image(k) { const d = IMGS.get(k); IMGS.delete(k); return d ?? null; }
export function pick_images() {
  const input = document.createElement('input');
  input.type = 'file'; input.accept = 'image/*'; input.multiple = true; input.style.display = 'none';
  document.body.appendChild(input);
  input.addEventListener('change', () => { queueFiles(input.files || [], NaN, NaN); input.remove(); });
  input.addEventListener('cancel', () => input.remove());
  input.click();
}
export function inbox_take() {
  if (!INBOX.length) return null;
  return JSON.stringify(INBOX.splice(0));
}

// ---- touch pinch, pen pressure, drag & drop ------------------------------------------
let pen = { pressure: 0.5, at: -1e9, isPen: false };
const touches = new Map();
let pinching = false;
function pinchState() {
  const [a, b] = [...touches.values()];
  return { dist: Math.hypot(a.x - b.x, a.y - b.y), x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
}
export function install() {
  if (window.__exInstalled) return;
  window.__exInstalled = true;
  const opt = { capture: true, passive: true };
  const onPointer = (e) => {
    if (e.pointerType === 'touch') {
      if (e.type === 'pointerdown' || (e.type === 'pointermove' && touches.has(e.pointerId))) {
        touches.set(e.pointerId, { x: e.clientX, y: e.clientY });
      } else if (e.type === 'pointerup' || e.type === 'pointercancel') {
        touches.delete(e.pointerId);
      }
      if (touches.size >= 2) {
        const s = pinchState();
        INBOX.push({ t: 'pinch', p: pinching ? 1 : 0, ...s });
        pinching = true;
      } else if (pinching) {
        pinching = false;
        INBOX.push({ t: 'pinch', p: 2, dist: 0, x: 0, y: 0 });
      }
      return;
    }
    pen.isPen = e.pointerType === 'pen';
    if (pen.isPen) { pen.pressure = e.pressure || 0.5; pen.at = performance.now(); }
  };
  for (const t of ['pointerdown', 'pointermove', 'pointerup', 'pointercancel']) window.addEventListener(t, onPointer, opt);
  window.addEventListener('dragover', (e) => { e.preventDefault(); }, { capture: true });
  window.addEventListener('drop', (e) => {
    e.preventDefault();
    const files = e.dataTransfer && e.dataTransfer.files;
    if (files && files.length) queueFiles(files, e.clientX, e.clientY);
  }, { capture: true });
}
export function pen_info() { return pen.isPen ? pen.pressure : -1; }
export function pen_recent() { return performance.now() - pen.at < 60000; }
export function now_ms() { return Date.now(); }
export function prefers_dark() { try { return matchMedia('(prefers-color-scheme: dark)').matches; } catch (e) { return false; } }
export function set_page_dark(on) {
  document.documentElement.style.background = on ? '#121214' : '#ffffff';
  document.body.style.background = on ? '#121214' : '#ffffff';
}
export function format_time(ms) {
  const d = new Date(ms), now = new Date();
  const opts = d.toDateString() === now.toDateString()
    ? { hour: '2-digit', minute: '2-digit' }
    : { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' };
  return d.toLocaleString(undefined, opts);
}
export function svg_to_png(svg, w, h, scale) {
  return new Promise((res, rej) => {
    const url = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }));
    const img = new Image();
    img.onload = () => {
      // Give embedded fonts a moment to decode before rasterizing.
      setTimeout(() => {
        const c = document.createElement('canvas');
        c.width = Math.ceil(w * scale); c.height = Math.ceil(h * scale);
        const g = c.getContext('2d');
        g.scale(scale, scale);
        g.drawImage(img, 0, 0, w, h);
        URL.revokeObjectURL(url);
        c.toBlob((b) => b ? b.arrayBuffer().then((a) => res(new Uint8Array(a))) : rej('encode failed'), 'image/png');
      }, 60);
    };
    img.onerror = () => { URL.revokeObjectURL(url); rej('render failed'); };
    img.src = url;
  });
}
"#)]
    extern "C" {
        fn idb_get(key: &str) -> js_sys::Promise;
        fn idb_del(key: &str) -> js_sys::Promise;
        fn idb_keys(prefix: &str) -> js_sys::Promise;
        fn decode_image(src: &JsValue) -> js_sys::Promise;
        fn take_image(k: u32) -> JsValue;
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
        fn request_persist();
        fn download_text(name: &str, mime: &str, data: &str);
        fn download_bytes(name: &str, mime: &str, data: &[u8]);
        fn pick_text_file(accept: &str) -> js_sys::Promise;
        fn svg_to_png(svg: &str, w: f64, h: f64, scale: f64) -> js_sys::Promise;
    }

    pub async fn kv_get(key: &str) -> Option<String> {
        JsFuture::from(idb_get(key)).await.ok()?.as_string()
    }

    pub async fn kv_set(key: &str, value: &str) -> bool {
        JsFuture::from(idb_set(key, value)).await.is_ok()
    }

    pub async fn kv_del(key: &str) -> bool {
        JsFuture::from(idb_del(key)).await.is_ok()
    }

    pub async fn kv_keys(prefix: &str) -> Vec<String> {
        let Ok(v) = JsFuture::from(idb_keys(prefix)).await else { return Vec::new() };
        v.as_string().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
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
        (rgba.len() == (w * h * 4) as usize).then_some(super::Decoded { w, h, rgba, url })
    }

    /// Decodes image file bytes (paste) in the browser.
    pub fn decode_bytes(bytes: &[u8]) -> impl Future<Output = Option<super::Decoded>> + use<> {
        let arr = js_sys::Uint8Array::from(bytes);
        let p = JsFuture::from(decode_image(&arr.into()));
        async move { decoded(p.await.ok()?) }
    }

    /// Decodes a stored data URL.
    pub fn decode_url(url: &str) -> impl Future<Output = Option<super::Decoded>> + use<> {
        let p = JsFuture::from(decode_image(&JsValue::from_str(url)));
        async move { decoded(p.await.ok()?) }
    }

    pub fn take_decoded(key: u32) -> Option<super::Decoded> {
        decoded(take_image(key))
    }

    pub fn pick_image_files() {
        pick_images()
    }

    pub fn install_input() {
        install()
    }

    pub fn inbox() -> Vec<super::Inbox> {
        let Some(s) = inbox_take() else { return Vec::new() };
        let Ok(v) = serde_json::from_str::<Vec<serde_json::Value>>(&s) else { return Vec::new() };
        let f = |m: &serde_json::Value, k: &str| m.get(k).and_then(|x| x.as_f64()).map_or(f32::NAN, |x| x as f32);
        v.iter()
            .filter_map(|m| match m.get("t")?.as_str()? {
                "pinch" => Some(super::Inbox::Pinch {
                    phase: m.get("p")?.as_u64()? as u8,
                    dist: f(m, "dist"),
                    x: f(m, "x"),
                    y: f(m, "y"),
                }),
                "img" => Some(super::Inbox::Image { key: m.get("k")?.as_u64()? as u32, x: f(m, "x"), y: f(m, "y") }),
                "err" => Some(super::Inbox::Error(m.get("m")?.as_str()?.to_string())),
                _ => None,
            })
            .collect()
    }

    /// Pressure of the current pen contact, or None for mouse input.
    pub fn pen_pressure() -> Option<f32> {
        let p = pen_info();
        (p >= 0.0).then_some(p as f32)
    }

    /// Whether a pen was used recently (touches then pan instead of draw).
    pub fn pen_active() -> bool {
        pen_recent()
    }

    pub fn now_ms() -> f64 {
        js_now_ms()
    }

    pub fn system_dark() -> bool {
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

    pub fn persist() {
        request_persist()
    }

    pub fn download(name: &str, mime: &str, data: &str) {
        download_text(name, mime, data)
    }

    pub fn download_bin(name: &str, mime: &str, data: &[u8]) {
        download_bytes(name, mime, data)
    }

    /// Opens the picker immediately (it must run inside the click), resolves later.
    pub fn pick_file(accept: &str) -> impl Future<Output = Option<String>> + use<> {
        let p = JsFuture::from(pick_text_file(accept));
        async move { p.await.ok()?.as_string() }
    }

    pub fn png_from_svg(svg: &str, w: f32, h: f32, scale: f32) -> impl Future<Output = Option<Vec<u8>>> + use<> {
        let p = JsFuture::from(svg_to_png(svg, w as f64, h as f64, scale as f64));
        async move { Some(js_sys::Uint8Array::new(&p.await.ok()?).to_vec()) }
    }

    pub const CAN_OPEN: bool = true;
}

#[cfg(not(target_family = "wasm"))]
mod imp {
    use std::future::Future;
    use std::path::PathBuf;

    /// Per-user data directory (not the shared temp dir), created private.
    fn data_dir() -> PathBuf {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let dir = if cfg!(target_os = "macos") {
            home.join("Library/Application Support/ex-concept")
        } else {
            std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share")).join("ex-concept")
        };
        if !dir.exists() {
            let _ = std::fs::create_dir_all(&dir);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
            }
        }
        dir
    }

    fn data_path(key: &str) -> PathBuf {
        let safe: String = key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' { c } else { '_' }).collect();
        data_dir().join(safe + ".json")
    }

    fn downloads() -> PathBuf {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Downloads")).unwrap_or_else(std::env::temp_dir)
    }

    pub async fn kv_get(key: &str) -> Option<String> {
        std::fs::read_to_string(data_path(key)).ok()
    }

    pub async fn kv_set(key: &str, value: &str) -> bool {
        // Write to a fresh file, then rename over the target (never follows a planted symlink).
        let path = data_path(key);
        let tmp = path.with_extension(format!("tmp{}", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let ok = opts.open(&tmp).and_then(|mut f| {
            use std::io::Write;
            f.write_all(value.as_bytes())
        });
        ok.is_ok() && std::fs::rename(&tmp, &path).is_ok()
    }

    pub async fn kv_del(key: &str) -> bool {
        std::fs::remove_file(data_path(key)).is_ok()
    }

    pub async fn kv_keys(prefix: &str) -> Vec<String> {
        let safe: String = prefix.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' { c } else { '_' }).collect();
        std::fs::read_dir(data_dir())
            .map(|rd| {
                rd.filter_map(|e| e.ok()?.file_name().into_string().ok())
                    .filter(|n| n.starts_with(&safe) && n.ends_with(".json"))
                    .map(|n| prefix.to_string() + &n[safe.len()..n.len() - 5])
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn decode_bytes(_bytes: &[u8]) -> impl Future<Output = Option<super::Decoded>> + use<> {
        async { None }
    }

    pub fn decode_url(_url: &str) -> impl Future<Output = Option<super::Decoded>> + use<> {
        async { None }
    }

    pub fn take_decoded(_key: u32) -> Option<super::Decoded> {
        None
    }

    pub fn pick_image_files() {}

    pub fn install_input() {}

    pub fn inbox() -> Vec<super::Inbox> {
        Vec::new()
    }

    pub fn pen_pressure() -> Option<f32> {
        None
    }

    pub fn pen_active() -> bool {
        false
    }

    pub fn now_ms() -> f64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64)
    }

    pub fn system_dark() -> bool {
        false
    }

    pub fn page_dark(_on: bool) {}

    pub fn format_time(ms: f64) -> String {
        let mins = ((now_ms() - ms) / 60000.0).max(0.0) as u64;
        format!("{mins} min ago")
    }

    pub fn legacy_get(_key: &str) -> Option<String> {
        None
    }

    pub fn legacy_remove(_key: &str) {}

    pub fn persist() {}

    pub fn download(name: &str, _mime: &str, data: &str) {
        let _ = std::fs::write(downloads().join(name), data);
    }

    pub fn download_bin(name: &str, _mime: &str, data: &[u8]) {
        let _ = std::fs::write(downloads().join(name), data);
    }

    pub fn pick_file(_accept: &str) -> impl Future<Output = Option<String>> + use<> {
        async { None }
    }

    pub fn png_from_svg(_svg: &str, _w: f32, _h: f32, _scale: f32) -> impl Future<Output = Option<Vec<u8>>> + use<> {
        async { None }
    }

    pub const CAN_OPEN: bool = false;
}

pub use imp::*;

/// A safe file name from a board name.
pub fn file_stem(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "board".into() } else { s }
}
