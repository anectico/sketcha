//! Browser integration (IndexedDB, downloads, file picker, SVG→PNG) with native fallbacks.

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

    pub fn legacy_get(key: &str) -> Option<String> {
        ls_get(key)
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

    fn data_path(key: &str) -> PathBuf {
        std::env::temp_dir().join(key.replace('/', "-") + ".json")
    }

    fn downloads() -> PathBuf {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Downloads")).unwrap_or_else(std::env::temp_dir)
    }

    pub async fn kv_get(key: &str) -> Option<String> {
        std::fs::read_to_string(data_path(key)).ok()
    }

    pub async fn kv_set(key: &str, value: &str) -> bool {
        std::fs::write(data_path(key), value).is_ok()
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
