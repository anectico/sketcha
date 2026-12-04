use std::panic::PanicHookInfo;

#[cfg_attr(target_family = "wasm", allow(dead_code))]
pub const VERSION: &str = match option_env!("SKETCHA_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

const NEW_ISSUE_URL: &str = "https://github.com/anectico/sketcha/issues/new";

pub fn install() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        crate::platform::record_crash(&describe(info));
    }));
}

fn describe(info: &PanicHookInfo) -> String {
    format!("{info}\n\n{}", crate::platform::app_label())
}

pub fn issue_url(details: &str) -> String {
    let first_line = details.lines().find(|l| !l.trim().is_empty()).unwrap_or("crash");
    let title = format!("Crash: {}", first_line.chars().take(80).collect::<String>());
    let body = format!(
        "**What were you doing when Sketcha stopped?**\n\n\n\n**Details**\n\n```\n{details}\n```\n"
    );
    format!("{NEW_ISSUE_URL}?labels=crash&title={}&body={}", encode(&title), encode(&body))
}

fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_url_is_fully_encoded() {
        let url = issue_url("panicked at src/app/pointer.rs:32:5:\nno board & more?\n\nSketcha 1.0.2 (macOS)");
        let query = url.split_once('?').map(|(_, q)| q).unwrap_or_default();
        assert!(query.starts_with("labels=crash&title=Crash%3A%20panicked%20at%20src%2Fapp%2Fpointer.rs%3A32%3A5%3A&body="));
        assert_eq!(query.matches('&').count(), 2);
        assert!(!query.contains(' ') && !query.contains('\n') && !query.contains('#'));
    }

    #[test]
    fn encode_keeps_unreserved_characters_and_escapes_utf8() {
        assert_eq!(encode("a-Z_0.~"), "a-Z_0.~");
        assert_eq!(encode("é /"), "%C3%A9%20%2F");
    }
}
