use std::future::Future;
use std::path::PathBuf;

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

pub async fn kv_read(key: &str) -> Result<Option<String>, ()> {
    match std::fs::read_to_string(data_path(key)) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

pub async fn kv_set(key: &str, value: &str) -> bool {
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
    let saved = ok.is_ok() && std::fs::rename(&tmp, &path).is_ok();
    if !saved {
        let _ = std::fs::remove_file(&tmp);
    }
    saved
}

pub async fn kv_del(key: &str) -> bool {
    match std::fs::remove_file(data_path(key)) {
        Ok(()) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

pub async fn kv_keys(prefix: &str) -> Option<Vec<String>> {
    let safe: String = prefix.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' { c } else { '_' }).collect();
    std::fs::read_dir(data_dir())
        .map(|rd| {
            rd.filter_map(|e| e.ok()?.file_name().into_string().ok())
                .filter(|n| n.starts_with(&safe) && n.ends_with(".json"))
                .map(|n| prefix.to_string() + &n[safe.len()..n.len() - 5])
                .collect()
        })
        .ok()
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
    super::take_notices().collect()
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

pub fn persist() -> impl Future<Output = bool> + use<> {
    async { true }
}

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

pub fn link_base() -> String {
    String::new()
}

pub fn copy_to_clipboard(_text: &str) -> impl Future<Output = bool> + use<> {
    async { false }
}

pub const CAN_OPEN: bool = false;

pub fn can_save_in_place() -> bool {
    false
}

pub fn save_in_place(_board: &str, _file_name: &str, _data: &str, _choose_location: bool) -> impl Future<Output = super::FileSave> + use<> {
    async { super::FileSave::Failed }
}

pub fn link_opened_file(_board: &str) {}

pub fn unlink_file(_board: &str) {}
