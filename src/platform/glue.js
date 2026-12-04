const DB = 'ex-concept', STORE = 'kv';
let dbp = null;
function openDb(version) {
  return new Promise((res, rej) => {
    const r = version ? indexedDB.open(DB, version) : indexedDB.open(DB);
    r.onupgradeneeded = () => {
      if (!r.result.objectStoreNames.contains(STORE)) r.result.createObjectStore(STORE);
    };
    let blocked = false;
    r.onblocked = () => {
      blocked = true;
      reportBlocked();
      rej(new Error('The board database is blocked by another Sketcha tab'));
    };
    r.onsuccess = () => { if (blocked) r.result.close(); else res(r.result); };
    r.onerror = () => rej(r.error);
  });
}
let blockedReported = false;
function reportBlocked() {
  if (blockedReported) return;
  blockedReported = true;
  INBOX.push({ t: 'err', m: 'Storage is blocked by another Sketcha tab — close it and reload, changes are not saved' });
}
function db() {
  if (!dbp) {
    const p = (async () => {
      let d = await openDb();
      if (!d.objectStoreNames.contains(STORE)) {
        const v = d.version + 1;
        d.close();
        d = await openDb(v);
      }
      const forget = () => { if (dbp === p) dbp = null; };
      d.onversionchange = () => { d.close(); forget(); };
      d.onclose = forget;
      return d;
    })().catch((e) => { if (dbp === p) dbp = null; throw e; });
    dbp = p;
  }
  return dbp;
}
async function withStore(mode, op) {
  for (let attempt = 0; ; attempt++) {
    const p = db();
    const d = await p;
    try {
      return await new Promise((res, rej) => {
        const t = d.transaction(STORE, mode);
        const r = op(t.objectStore(STORE));
        t.oncomplete = () => res(r.result);
        t.onerror = () => rej(t.error);
        t.onabort = () => rej(t.error);
      });
    } catch (e) {
      if (attempt > 0 || !e || e.name !== 'InvalidStateError') throw e;
      if (dbp === p) dbp = null;
      d.close();
    }
  }
}
export async function idb_del(key) {
  await withStore('readwrite', (s) => s.delete(key));
  return true;
}
export async function idb_keys(prefix) {
  const keys = await withStore('readonly', (s) => s.getAllKeys());
  return JSON.stringify(keys.filter((k) => typeof k === 'string' && k.startsWith(prefix)));
}
export async function idb_get(key) {
  return (await withStore('readonly', (s) => s.get(key))) ?? null;
}
export async function idb_set(key, value) {
  await withStore('readwrite', (s) => s.put(value, key));
  return true;
}
export function ls_get(key) { try { return localStorage.getItem(key); } catch (e) { return null; } }
export function ls_remove(key) { try { localStorage.removeItem(key); } catch (e) {} }
export async function request_persist() {
  try {
    if (!navigator.storage || !navigator.storage.persist) return true;
    if (await navigator.storage.persisted()) return true;
    return await navigator.storage.persist();
  } catch (e) {
    return true;
  }
}
function save_blob(name, blob) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url; a.download = name; a.style.display = 'none';
  document.body.appendChild(a); a.click(); a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 10000);
}
export function download_bytes(name, mime, data) { save_blob(name, new Blob([data], { type: mime })); }
const LINKED_FILE_PREFIX = 'ex-concept/linked-file/';
const BOARD_FILE_TYPES = [{ description: 'Sketcha board', accept: { 'application/json': ['.json'] } }];
let pickedHandle = null;
export function can_save_in_place() {
  return typeof window.showSaveFilePicker === 'function' && typeof window.showOpenFilePicker === 'function';
}
async function linkedHandle(board) {
  try { return (await withStore('readonly', (s) => s.get(LINKED_FILE_PREFIX + board))) ?? null; } catch (e) { return null; }
}
async function linkHandle(board, handle) {
  try { await withStore('readwrite', (s) => s.put(handle, LINKED_FILE_PREFIX + board)); } catch (e) {}
}
export function unlink_file(board) {
  withStore('readwrite', (s) => s.delete(LINKED_FILE_PREFIX + board)).catch(() => {});
}
export function link_picked_file(board) {
  const handle = pickedHandle;
  pickedHandle = null;
  if (handle && board) linkHandle(board, handle);
}
async function mayWrite(handle) {
  const mode = { mode: 'readwrite' };
  if ((await handle.queryPermission(mode)) === 'granted') return true;
  return (await handle.requestPermission(mode)) === 'granted';
}
async function writeTo(handle, data) {
  const out = await handle.createWritable();
  try { await out.write(data); } catch (e) { await out.abort().catch(() => {}); throw e; }
  await out.close();
}
async function chooseSaveLocation(board, suggestedName) {
  try {
    const handle = await window.showSaveFilePicker({ suggestedName, types: BOARD_FILE_TYPES });
    await linkHandle(board, handle);
    return handle;
  } catch (e) {
    if (e && e.name === 'AbortError') return null;
    throw e;
  }
}
export async function save_board_in_place(board, suggestedName, data, chooseLocation) {
  const linked = chooseLocation ? null : await linkedHandle(board);
  if (linked) {
    try {
      if (await mayWrite(linked)) {
        await writeTo(linked, data);
        return linked.name;
      }
    } catch (e) {
      if (e && e.name !== 'NotFoundError' && e.name !== 'NotAllowedError') throw e;
    }
  }
  const handle = await chooseSaveLocation(board, suggestedName);
  if (!handle) return null;
  await writeTo(handle, data);
  return handle.name;
}
async function pickWithFilePicker() {
  let handle;
  try {
    [handle] = await window.showOpenFilePicker({ types: BOARD_FILE_TYPES });
  } catch (e) {
    return null;
  }
  const f = await handle.getFile();
  if (f.size > MAX_BOARD_FILE) { INBOX.push({ t: 'err', m: `${f.name} is too large to open` }); return null; }
  const text = await f.text();
  pickedHandle = handle;
  return text;
}
export function pick_text_file(accept) {
  pickedHandle = null;
  if (can_save_in_place()) return pickWithFilePicker().catch(() => null);
  return new Promise((res) => {
    const input = document.createElement('input');
    input.type = 'file'; input.accept = accept; input.style.display = 'none';
    document.body.appendChild(input);
    const done = (v) => { input.remove(); res(v); };
    input.addEventListener('change', async () => {
      const f = input.files && input.files[0];
      if (f && f.size > MAX_BOARD_FILE) { INBOX.push({ t: 'err', m: `${f.name} is too large to open` }); done(null); return; }
      try { done(f ? await f.text() : null); } catch (e) { done(null); }
    });
    input.addEventListener('cancel', () => done(null));
    input.click();
  });
}
const MAX_DIM = 2048;
const MAX_BOARD_FILE = 256 * 1024 * 1024;
const MAX_IMAGE_FILE = 64 * 1024 * 1024;
const IMGS = new Map();
const BOARDS = new Map();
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
async function bitmapOf(blob) {
  try {
    return await createImageBitmap(blob);
  } catch (e) {
    const url = URL.createObjectURL(blob);
    try {
      const img = new Image();
      img.src = url;
      await img.decode();
      return await createImageBitmap(img);
    } finally {
      URL.revokeObjectURL(url);
    }
  }
}
async function decodeBlob(blob, keepUrl) {
  if (!keepUrl && blob.size > MAX_IMAGE_FILE) throw new Error('image too large');
  const bmp = await bitmapOf(blob);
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
export async function decode_image(src) {
  if (typeof src === 'string') {
    const blob = await (await fetch(src)).blob();
    return await decodeBlob(blob, src);
  }
  return await decodeBlob(new Blob([src]), null);
}
function queueFiles(files, x, y) {
  for (const f of files) {
    if (/\.json$/i.test(f.name) || f.type === 'application/json') {
      if (f.size > MAX_BOARD_FILE) { INBOX.push({ t: 'err', m: `${f.name} is too large to open` }); continue; }
      f.text().then((s) => {
        const k = imgKey++;
        BOARDS.set(k, s);
        INBOX.push({ t: 'board', k });
      }, () => INBOX.push({ t: 'err', m: `Couldn't read ${f.name}` }));
      continue;
    }
    if (!f.type.startsWith('image/')) { INBOX.push({ t: 'err', m: `${f.name} is not an image` }); continue; }
    if (f.size > MAX_IMAGE_FILE) { INBOX.push({ t: 'err', m: `${f.name} is too large to add` }); continue; }
    decodeBlob(f, null).then((d) => {
      const k = imgKey++;
      IMGS.set(k, d);
      INBOX.push({ t: 'img', k, x, y });
      x += 24; y += 24;
    }).catch(() => INBOX.push({ t: 'err', m: `Couldn't read ${f.name}` }));
  }
}
export function take_image(k) { const d = IMGS.get(k); IMGS.delete(k); return d ?? null; }
export function take_board(k) { const s = BOARDS.get(k); BOARDS.delete(k); return s ?? null; }
export function pick_images() {
  const input = document.createElement('input');
  input.type = 'file'; input.accept = 'image/*'; input.multiple = true; input.style.display = 'none';
  document.body.appendChild(input);
  input.addEventListener('change', () => { queueFiles(input.files || [], NaN, NaN); input.remove(); });
  input.addEventListener('cancel', () => input.remove());
  input.click();
}
const SHARED_LINK_KINDS = [['#template=', 'tpl'], ['#board=', 'shared-board']];
function takeSharedLink() {
  const h = location.hash;
  const kind = SHARED_LINK_KINDS.find(([prefix]) => h.startsWith(prefix));
  if (!kind) return;
  let payload = h.slice(kind[0].length);
  try { payload = decodeURIComponent(payload); } catch (e) {}
  INBOX.push({ t: kind[1], s: payload });
  try { history.replaceState(null, '', location.href.split('#')[0]); } catch (e) {}
}
export function page_url() { return location.href.split('#')[0]; }
export async function copy_text(text) {
  try { await navigator.clipboard.writeText(text); return true; } catch (e) {}
  try { window.prompt('Copy this link:', text); } catch (e) {}
  return false;
}
export function inbox_take() {
  if (!INBOX.length) return null;
  return JSON.stringify(INBOX.splice(0));
}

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
  takeSharedLink();
  window.addEventListener('hashchange', takeSharedLink);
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
    if (pen.isPen && e.type !== 'pointerup' && e.type !== 'pointercancel') { pen.pressure = e.pressure || 0.5; pen.at = performance.now(); }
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
const MAX_CANVAS_SIDE = 16384, MAX_CANVAS_AREA = 16777216;
export function svg_to_png(svg, w, h, scale) {
  return new Promise((res, rej) => {
    const url = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }));
    const img = new Image();
    img.onload = () => {
      setTimeout(() => {
        try {
          const s = Math.min(scale, MAX_CANVAS_SIDE / w, MAX_CANVAS_SIDE / h, Math.sqrt(MAX_CANVAS_AREA / (w * h)));
          const c = document.createElement('canvas');
          c.width = Math.max(1, Math.floor(w * s)); c.height = Math.max(1, Math.floor(h * s));
          const g = c.getContext('2d');
          g.scale(s, s);
          g.drawImage(img, 0, 0, w, h);
          c.toBlob((b) => b ? b.arrayBuffer().then((a) => res(new Uint8Array(a)), rej) : rej('encode failed'), 'image/png');
        } catch (e) { rej(e); } finally { URL.revokeObjectURL(url); }
      }, 60);
    };
    img.onerror = () => { URL.revokeObjectURL(url); rej('render failed'); };
    img.src = url;
  });
}

export function user_agent() { try { return navigator.userAgent; } catch (e) { return ''; } }

export function show_crash(details, reportUrl) {
  if (document.getElementById('crash')) return;
  const dark = prefers_dark();
  const box = document.createElement('div');
  box.id = 'crash';
  box.setAttribute('role', 'alertdialog');
  box.setAttribute('aria-labelledby', 'crash-title');
  Object.assign(box.style, {
    position: 'fixed', inset: '0', zIndex: '2147483647', display: 'flex', alignItems: 'center', justifyContent: 'center',
    padding: '16px', background: dark ? 'rgba(18,18,20,.92)' : 'rgba(255,255,255,.92)',
    font: '15px/1.45 system-ui, -apple-system, sans-serif', color: dark ? '#ececf1' : '#1e1e24',
  });
  const card = document.createElement('div');
  Object.assign(card.style, {
    maxWidth: '460px', width: '100%', padding: '24px', borderRadius: '14px', boxSizing: 'border-box',
    background: dark ? '#232329' : '#fff', boxShadow: '0 12px 40px rgba(0,0,0,.25)',
  });
  const title = document.createElement('h2');
  title.id = 'crash-title';
  title.textContent = 'Sketcha hit a bug and stopped';
  Object.assign(title.style, { margin: '0 0 8px', fontSize: '18px' });
  const text = document.createElement('p');
  text.textContent = 'Your boards are safe: they were saved automatically a moment before this happened. Reload to keep working. Reporting the bug helps fix it; nothing is sent unless you submit the report.';
  text.style.margin = '0 0 16px';
  const pre = document.createElement('pre');
  pre.textContent = details;
  Object.assign(pre.style, {
    maxHeight: '120px', overflow: 'auto', margin: '0 0 16px', padding: '8px', borderRadius: '8px', fontSize: '12px',
    whiteSpace: 'pre-wrap', wordBreak: 'break-word', background: dark ? '#18181c' : '#f3f3f6',
  });
  const row = document.createElement('div');
  Object.assign(row.style, { display: 'flex', gap: '8px', justifyContent: 'flex-end', flexWrap: 'wrap' });
  const button = (label, primary, onClick) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.textContent = label;
    Object.assign(b.style, {
      font: 'inherit', padding: '8px 14px', borderRadius: '8px', cursor: 'pointer', border: '1px solid transparent',
      background: primary ? '#6965db' : 'transparent', color: primary ? '#fff' : 'inherit',
      borderColor: primary ? '#6965db' : (dark ? '#44444c' : '#d0d0d8'),
    });
    b.addEventListener('click', onClick);
    return b;
  };
  row.append(
    button('Report the bug', false, () => window.open(reportUrl, '_blank', 'noopener')),
    button('Reload', true, () => location.reload()),
  );
  card.append(title, text, pre, row);
  box.append(card);
  document.body.append(box);
  box.querySelector('button:last-child').focus();
}
