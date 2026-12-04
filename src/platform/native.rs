use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gpui::{App, ClipboardItem, PathPromptOptions, WindowAppearance};
use image::{DynamicImage, ImageFormat, RgbaImage};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context as TaskContext, Poll, Waker};

pub const STORAGE_PLACE: &str = "on this Mac";
pub const SHARE_LINK_BASE: &str = "https://sketcha.cc/";
pub fn app_label() -> String {
    format!("Sketcha for Mac {}", crate::crash::VERSION)
}

const APP_DATA_DIR: &str = "Sketcha";
const LAST_CRASH_FILE: &str = "last-crash.txt";
const LINKED_FILE_PREFIX: &str = "ex-concept/linked-file/";
const MAX_IMAGE_SIDE: u32 = 2048;
const MAX_IMAGE_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_BOARD_FILE_BYTES: u64 = 256 * 1024 * 1024;
const REUSE_ORIGINAL_BELOW_BYTES: usize = 1_500_000;
const JPEG_QUALITY: u8 = 90;

thread_local! {
    static PENDING: RefCell<Vec<super::Inbox>> = const { RefCell::new(Vec::new()) };
    static DECODED: RefCell<HashMap<u32, super::Decoded>> = RefCell::new(HashMap::new());
    static NEXT_KEY: Cell<u32> = const { Cell::new(1) };
    static OPENED_FILES: RefCell<VecDeque<PathBuf>> = const { RefCell::new(VecDeque::new()) };
}

static DECODED_FROM_FILES: Mutex<Vec<Result<super::Decoded, String>>> = Mutex::new(Vec::new());

fn data_dir() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let dir = if cfg!(target_os = "macos") {
        home.join("Library/Application Support").join(APP_DATA_DIR)
    } else {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share")).join("sketcha")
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

fn safe_key(key: &str) -> String {
    key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' { c } else { '_' }).collect()
}

fn data_path(key: &str) -> PathBuf {
    data_dir().join(safe_key(key) + ".json")
}

fn home_folder(name: &str) -> PathBuf {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(name)).unwrap_or_else(std::env::temp_dir)
}

fn write_atomically(path: &Path, bytes: &[u8], private: bool) -> bool {
    let tmp = path.with_file_name(format!(
        ".{}.tmp{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("sketcha"),
        std::process::id()
    ));
    let _ = std::fs::remove_file(&tmp);
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    let written = opts.open(&tmp).and_then(|mut f| {
        use std::io::Write;
        f.write_all(bytes)?;
        f.sync_all()
    });
    let saved = written.is_ok() && std::fs::rename(&tmp, path).is_ok();
    if !saved {
        let _ = std::fs::remove_file(&tmp);
    }
    saved
}

pub async fn kv_read(key: &str) -> Result<Option<String>, ()> {
    match std::fs::read_to_string(data_path(key)) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

pub async fn kv_set(key: &str, value: &str) -> bool {
    write_atomically(&data_path(key), value.as_bytes(), true)
}

pub async fn kv_del(key: &str) -> bool {
    match std::fs::remove_file(data_path(key)) {
        Ok(()) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

pub async fn kv_keys(prefix: &str) -> Option<Vec<String>> {
    let safe = safe_key(prefix);
    std::fs::read_dir(data_dir())
        .map(|rd| {
            rd.filter_map(|e| e.ok()?.file_name().into_string().ok())
                .filter(|n| n.starts_with(&safe) && n.ends_with(".json"))
                .map(|n| prefix.to_string() + &n[safe.len()..n.len() - 5])
                .collect()
        })
        .ok()
}

struct OffMainThread<T> {
    slot: Arc<Mutex<(Option<T>, Option<Waker>)>>,
}

impl<T> Future for OffMainThread<T> {
    type Output = T;

    fn poll(self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<T> {
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        match slot.0.take() {
            Some(done) => Poll::Ready(done),
            None => {
                slot.1 = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

fn off_main_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> OffMainThread<T> {
    let slot: Arc<Mutex<(Option<T>, Option<Waker>)>> = Arc::new(Mutex::new((None, None)));
    let shared = slot.clone();
    std::thread::spawn(move || {
        let done = work();
        let mut slot = shared.lock().unwrap_or_else(|e| e.into_inner());
        slot.0 = Some(done);
        if let Some(waker) = slot.1.take() {
            waker.wake();
        }
    });
    OffMainThread { slot }
}

fn decode_image(bytes: &[u8], known_url: Option<String>) -> Option<super::Decoded> {
    if known_url.is_none() && bytes.len() as u64 > MAX_IMAGE_FILE_BYTES {
        return None;
    }
    let format = image::guess_format(bytes).ok()?;
    let full = image::load_from_memory_with_format(bytes, format).ok()?;
    if full.width() == 0 || full.height() == 0 {
        return None;
    }
    let longest = full.width().max(full.height());
    let resized = longest > MAX_IMAGE_SIDE;
    let fitted = if resized {
        let k = MAX_IMAGE_SIDE as f64 / longest as f64;
        let w = ((full.width() as f64 * k).round() as u32).max(1);
        let h = ((full.height() as f64 * k).round() as u32).max(1);
        full.resize_exact(w, h, image::imageops::FilterType::Triangle)
    } else {
        full
    };
    let rgba = fitted.to_rgba8();
    let url = match known_url {
        Some(url) => url,
        None => storable_data_url(bytes, format, resized, &rgba)?,
    };
    let (w, h) = rgba.dimensions();
    Some(super::Decoded { w, h, rgba: rgba.into_raw(), url })
}

fn storable_data_url(original: &[u8], format: ImageFormat, resized: bool, rgba: &RgbaImage) -> Option<String> {
    let browser_safe = matches!(format, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif);
    if !resized && browser_safe && original.len() < REUSE_ORIGINAL_BELOW_BYTES {
        return Some(format!("data:{};base64,{}", format.to_mime_type(), STANDARD.encode(original)));
    }
    let mut out = Vec::new();
    let opaque = rgba.pixels().all(|p| p[3] == 255);
    let mime = if opaque {
        let rgb = DynamicImage::ImageRgba8(rgba.clone()).to_rgb8();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY).encode_image(&rgb).ok()?;
        "image/jpeg"
    } else {
        rgba.write_to(&mut std::io::Cursor::new(&mut out), ImageFormat::Png).ok()?;
        "image/png"
    };
    Some(format!("data:{mime};base64,{}", STANDARD.encode(&out)))
}

fn bytes_of_data_url(url: &str) -> Option<Vec<u8>> {
    let (meta, payload) = url.strip_prefix("data:")?.split_once(',')?;
    if !meta.ends_with(";base64") {
        return None;
    }
    STANDARD.decode(payload).ok()
}

pub fn decode_bytes(bytes: &[u8]) -> impl Future<Output = Option<super::Decoded>> + use<> {
    let bytes = bytes.to_vec();
    off_main_thread(move || decode_image(&bytes, None))
}

pub fn decode_url(url: &str) -> impl Future<Output = Option<super::Decoded>> + use<> {
    let url = url.to_string();
    off_main_thread(move || {
        let bytes = bytes_of_data_url(&url)?;
        decode_image(&bytes, Some(url))
    })
}

pub fn take_decoded(key: u32) -> Option<super::Decoded> {
    DECODED.with_borrow_mut(|d| d.remove(&key))
}

fn queue_image(decoded: super::Decoded) {
    let key = NEXT_KEY.get();
    NEXT_KEY.set(key.wrapping_add(1).max(1));
    DECODED.with_borrow_mut(|d| d.insert(key, decoded));
    PENDING.with_borrow_mut(|p| p.push(super::Inbox::Image { key, x: f32::NAN, y: f32::NAN }));
}

fn file_label(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

fn is_board_file(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))
}

fn read_board_file(path: &Path) -> Result<String, String> {
    let label = file_label(path);
    let size = std::fs::metadata(path).map_err(|_| format!("Couldn't read {label}"))?.len();
    if size > MAX_BOARD_FILE_BYTES {
        return Err(format!("{label} is too large to open"));
    }
    std::fs::read_to_string(path).map_err(|_| format!("Couldn't read {label}"))
}

pub fn open_paths(paths: Vec<PathBuf>) {
    for path in paths {
        if is_board_file(&path) {
            match read_board_file(&path) {
                Ok(text) => {
                    OPENED_FILES.with_borrow_mut(|q| q.push_back(path));
                    PENDING.with_borrow_mut(|p| p.push(super::Inbox::Board(text)));
                }
                Err(e) => super::notify(&e),
            }
            continue;
        }
        let label = file_label(&path);
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_IMAGE_FILE_BYTES) {
            super::notify(&format!("{label} is too large to add"));
            continue;
        }
        std::thread::spawn(move || {
            let decoded = std::fs::read(&path).ok().and_then(|b| decode_image(&b, None));
            let outcome = decoded.ok_or_else(|| format!("{label} is not an image Sketcha can read"));
            DECODED_FROM_FILES.lock().unwrap_or_else(|e| e.into_inner()).push(outcome);
        });
    }
}

pub fn open_urls(urls: Vec<String>) {
    let paths = urls
        .iter()
        .filter_map(|u| u.strip_prefix("file://"))
        .map(|p| PathBuf::from(percent_decode(p)))
        .collect();
    open_paths(paths);
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (bytes[i], bytes.get(i + 1).copied().and_then(hex), bytes.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(hi), Some(lo)) => {
                out.push((hi * 16 + lo) as u8);
                i += 3;
            }
            (b, _, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn pick_image_files(cx: &mut App) {
    let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some("Insert".into()) });
    cx.spawn(async move |_| {
        if let Ok(Ok(Some(paths))) = picked.await {
            open_paths(paths.into_iter().filter(|p| !is_board_file(p)).collect());
        }
    })
    .detach();
}

pub fn install_input() {}

pub fn inbox() -> Vec<super::Inbox> {
    let finished = std::mem::take(&mut *DECODED_FROM_FILES.lock().unwrap_or_else(|e| e.into_inner()));
    for outcome in finished {
        match outcome {
            Ok(decoded) => queue_image(decoded),
            Err(e) => super::notify(&e),
        }
    }
    let mut msgs: Vec<super::Inbox> = super::take_notices().collect();
    msgs.extend(PENDING.with_borrow_mut(std::mem::take));
    msgs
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

pub fn system_dark(cx: &App) -> bool {
    matches!(cx.window_appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark)
}

pub fn page_dark(_on: bool) {}

pub fn format_time(ms: f64) -> String {
    use chrono::{Local, TimeZone};
    let Some(at) = Local.timestamp_millis_opt(ms as i64).single() else { return String::new() };
    if at.date_naive() == Local::now().date_naive() {
        at.format("%H:%M").to_string()
    } else {
        at.format("%b %-d, %H:%M").to_string()
    }
}

pub fn legacy_get(_key: &str) -> Option<String> {
    None
}

pub fn legacy_remove(_key: &str) {}

pub fn persist() -> impl Future<Output = bool> + use<> {
    async { true }
}

pub fn save_file(cx: &mut App, name: &str, _mime: &str, data: Vec<u8>) -> impl Future<Output = Option<String>> + use<> {
    let chosen = cx.prompt_for_new_path(&home_folder("Documents"), Some(name));
    async move {
        let path = chosen.await.ok()?.ok()??;
        let label = file_label(&path);
        off_main_thread(move || write_atomically(&path, &data, false)).await.then_some(label)
    }
}

pub fn pick_file(cx: &mut App, _accept: &str) -> impl Future<Output = Option<String>> + use<> {
    let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Open".into()) });
    async move {
        let path = picked.await.ok()?.ok()??.into_iter().next()?;
        match read_board_file(&path) {
            Ok(text) => {
                OPENED_FILES.with_borrow_mut(|q| q.push_back(path));
                Some(text)
            }
            Err(e) => {
                super::notify(&e);
                None
            }
        }
    }
}

pub fn png_from_svg(svg: &str, _w: f32, _h: f32, scale: f32) -> impl Future<Output = Option<Vec<u8>>> + use<> {
    let svg = svg.to_string();
    off_main_thread(move || rasterize_svg(&svg, scale))
}

fn rasterize_svg(svg: &str, scale: f32) -> Option<Vec<u8>> {
    const MAX_SIDE: f32 = 16384.0;
    const MAX_AREA: f32 = 16_777_216.0;
    let mut options = resvg::usvg::Options::default();
    let fonts = options.fontdb_mut();
    for font in crate::render::fonts::FONTS {
        fonts.load_font_data(font.data.to_vec());
    }
    let tree = resvg::usvg::Tree::from_str(svg, &options).ok()?;
    let size = tree.size();
    let (w, h) = (size.width(), size.height());
    let k = scale.min(MAX_SIDE / w).min(MAX_SIDE / h).min((MAX_AREA / (w * h)).sqrt());
    let mut pixmap = resvg::tiny_skia::Pixmap::new(((w * k).floor() as u32).max(1), ((h * k).floor() as u32).max(1))?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(k, k), &mut pixmap.as_mut());
    pixmap.encode_png().ok()
}

pub fn link_base() -> String {
    SHARE_LINK_BASE.to_string()
}

pub fn copy_to_clipboard(cx: &mut App, text: &str) -> impl Future<Output = bool> + use<> {
    cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
    async { true }
}

pub fn can_save_in_place() -> bool {
    true
}

fn linked_path(board: &str) -> Option<PathBuf> {
    let raw = std::fs::read_to_string(data_path(&(LINKED_FILE_PREFIX.to_string() + board))).ok()?;
    let path = PathBuf::from(raw.trim());
    path.is_absolute().then_some(path)
}

fn link_path(board: &str, path: &Path) {
    let key = LINKED_FILE_PREFIX.to_string() + board;
    write_atomically(&data_path(&key), path.to_string_lossy().as_bytes(), true);
}

pub fn save_in_place(cx: &mut App, board: &str, file_name: &str, data: &str, choose_location: bool) -> impl Future<Output = super::FileSave> + use<> {
    let board = board.to_string();
    let data = data.as_bytes().to_vec();
    let linked = if choose_location { None } else { linked_path(&board) };
    let start_in = linked.as_ref().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| home_folder("Documents"));
    let chosen = linked.is_none().then(|| cx.prompt_for_new_path(&start_in, Some(file_name)));
    async move {
        let path = match (linked, chosen) {
            (Some(path), _) => path,
            (None, Some(chosen)) => match chosen.await {
                Ok(Ok(Some(path))) => path,
                Ok(Ok(None)) | Err(_) => return super::FileSave::Cancelled,
                Ok(Err(_)) => return super::FileSave::Failed,
            },
            (None, None) => return super::FileSave::Failed,
        };
        let target = path.clone();
        if !off_main_thread(move || write_atomically(&target, &data, false)).await {
            return super::FileSave::Failed;
        }
        link_path(&board, &path);
        super::FileSave::Saved(file_label(&path))
    }
}

pub fn link_opened_file(board: Option<&str>) {
    let opened = OPENED_FILES.with_borrow_mut(VecDeque::pop_front);
    if let (Some(board), Some(path)) = (board, opened) {
        link_path(board, &path);
    }
}

pub fn unlink_file(board: &str) {
    let _ = std::fs::remove_file(data_path(&(LINKED_FILE_PREFIX.to_string() + board)));
}

pub fn record_crash(details: &str) {
    let details = format!("{details}\n{}", os_version());
    write_atomically(&data_dir().join(LAST_CRASH_FILE), details.as_bytes(), true);
}

pub fn take_last_crash() -> Option<String> {
    let path = data_dir().join(LAST_CRASH_FILE);
    let details = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    Some(details)
}

fn os_version() -> String {
    std::process::Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|v| format!("macOS {} on {}", v.trim(), std::env::consts::ARCH))
        .unwrap_or_default()
}
