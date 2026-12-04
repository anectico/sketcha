use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Mark {
    pub color: Option<u32>,
    pub highlight: Option<u32>,
    pub bold: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "RichTextRepr", into = "RichTextRepr")]
pub struct RichText {
    pub chars: Vec<char>,
    pub marks: Vec<Mark>,
}

#[derive(Serialize, Deserialize)]
struct RichTextRepr {
    text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    runs: Vec<(usize, Mark)>,
}

impl From<RichTextRepr> for RichText {
    fn from(r: RichTextRepr) -> Self {
        let chars: Vec<char> = r.text.chars().collect();
        let mut marks = Vec::with_capacity(chars.len());
        for (len, m) in r.runs {
            let len = len.min(chars.len() - marks.len());
            marks.extend(std::iter::repeat_n(m, len));
        }
        marks.resize(chars.len(), Mark::default());
        RichText { chars, marks }
    }
}

impl From<RichText> for RichTextRepr {
    fn from(t: RichText) -> Self {
        let runs = if t.marks.iter().all(|m| *m == Mark::default()) {
            Vec::new()
        } else {
            t.runs().into_iter().map(|(r, m)| (r.len(), m)).collect()
        };
        RichTextRepr { text: t.chars.iter().collect(), runs }
    }
}

impl From<&str> for RichText {
    fn from(s: &str) -> Self {
        let chars: Vec<char> = s.chars().collect();
        let marks = vec![Mark::default(); chars.len()];
        RichText { chars, marks }
    }
}

impl std::fmt::Display for RichText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for c in &self.chars {
            write!(f, "{c}")?;
        }
        Ok(())
    }
}

impl RichText {
    pub fn len(&self) -> usize {
        self.chars.len()
    }

    pub fn is_blank(&self) -> bool {
        self.chars.iter().all(|c| c.is_whitespace())
    }

    fn clamp(&self, r: Range<usize>) -> Range<usize> {
        let end = r.end.min(self.len());
        r.start.min(end)..end
    }

    pub fn slice(&self, r: Range<usize>) -> String {
        self.chars[self.clamp(r)].iter().collect()
    }

    pub fn runs(&self) -> Vec<(Range<usize>, Mark)> {
        let mut out: Vec<(Range<usize>, Mark)> = Vec::new();
        for (i, m) in self.marks.iter().enumerate() {
            match out.last_mut() {
                Some((r, last)) if last == m => r.end = i + 1,
                _ => out.push((i..i + 1, *m)),
            }
        }
        out
    }

    pub fn lines(&self) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        let mut start = 0;
        for (i, c) in self.chars.iter().enumerate() {
            if *c == '\n' {
                out.push(start..i);
                start = i + 1;
            }
        }
        out.push(start..self.chars.len());
        out
    }

    pub fn line_col(&self, idx: usize) -> (usize, usize) {
        let lines = self.lines();
        let idx = idx.min(self.len());
        lines
            .iter()
            .enumerate()
            .find(|(_, l)| idx <= l.end)
            .map_or((lines.len() - 1, lines[lines.len() - 1].len()), |(i, l)| (i, idx - l.start))
    }

    pub fn index_at(&self, line: usize, col: usize) -> usize {
        let lines = self.lines();
        let l = &lines[line.min(lines.len() - 1)];
        l.start + col.min(l.len())
    }

    pub fn insert(&mut self, at: usize, s: &str, mark: Mark) -> usize {
        let at = at.min(self.chars.len());
        let new: Vec<char> = s.chars().collect();
        let n = new.len();
        self.chars.splice(at..at, new);
        self.marks.splice(at..at, std::iter::repeat_n(mark, n));
        at + n
    }

    pub fn delete(&mut self, r: Range<usize>) {
        let r = self.clamp(r);
        self.chars.drain(r.clone());
        self.marks.drain(r);
    }

    pub fn mark_at(&self, idx: usize) -> Mark {
        if idx == 0 { self.marks.first().copied() } else { self.marks.get(idx - 1).copied() }
            .unwrap_or_default()
    }

    pub fn apply(&mut self, r: Range<usize>, f: impl Fn(&mut Mark)) {
        let r = self.clamp(r);
        for m in &mut self.marks[r] {
            f(m);
        }
    }

    pub fn utf16_to_char(&self, u: usize) -> usize {
        let mut acc = 0;
        for (i, c) in self.chars.iter().enumerate() {
            if acc >= u {
                return i;
            }
            acc += c.len_utf16();
        }
        self.chars.len()
    }

    pub fn char_to_utf16(&self, ci: usize) -> usize {
        self.chars[..ci.min(self.len())].iter().map(|c| c.len_utf16()).sum()
    }

    fn regional_run_before(&self, idx: usize) -> usize {
        self.chars[..idx].iter().rev().take_while(|c| is_regional_indicator(**c)).count()
    }

    fn joins_previous(&self, idx: usize) -> bool {
        idx > 0 && (extends_cluster(self.chars[idx]) || self.chars[idx - 1] == ZERO_WIDTH_JOINER)
    }

    pub fn prev_cluster(&self, idx: usize) -> usize {
        let mut i = idx.min(self.len());
        if i == 0 {
            return 0;
        }
        i -= 1;
        while self.joins_previous(i) {
            i -= 1;
        }
        if is_regional_indicator(self.chars[i]) && self.regional_run_before(i) % 2 == 1 {
            i -= 1;
        }
        i
    }

    pub fn next_cluster(&self, idx: usize) -> usize {
        let mut i = idx.min(self.len());
        if i == self.len() {
            return i;
        }
        let flag_pair = is_regional_indicator(self.chars[i])
            && self.chars.get(i + 1).is_some_and(|c| is_regional_indicator(*c))
            && self.regional_run_before(i) % 2 == 0;
        i += if flag_pair { 2 } else { 1 };
        while i < self.len() && self.joins_previous(i) {
            i += 1;
        }
        i
    }

    pub fn word_at(&self, idx: usize) -> Range<usize> {
        let is_word = |c: &char| c.is_alphanumeric() || *c == '_';
        let mut s = idx.min(self.len());
        while s > 0 && is_word(&self.chars[s - 1]) {
            s -= 1;
        }
        let mut e = idx.min(self.len());
        while e < self.len() && is_word(&self.chars[e]) {
            e += 1;
        }
        s..e
    }
}

const ZERO_WIDTH_JOINER: char = '\u{200d}';

fn is_regional_indicator(c: char) -> bool {
    matches!(c, '\u{1f1e6}'..='\u{1f1ff}')
}

fn extends_cluster(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036f}'
            | '\u{1ab0}'..='\u{1aff}'
            | '\u{1dc0}'..='\u{1dff}'
            | '\u{20d0}'..='\u{20ff}'
            | ZERO_WIDTH_JOINER
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{fe20}'..='\u{fe2f}'
            | '\u{1f3fb}'..='\u{1f3ff}'
            | '\u{e0020}'..='\u{e007f}'
    )
}

pub const CODE_BG: u32 = 0x1e1e2e;
pub const CODE_FG: u32 = 0xcdd6f4;
const C_KEYWORD: u32 = 0xcba6f7;
const C_STRING: u32 = 0xa6e3a1;
const C_NUMBER: u32 = 0xfab387;
const C_COMMENT: u32 = 0x7f849c;
const C_TYPE: u32 = 0xf9e2af;
const C_FUNC: u32 = 0x89b4fa;

const KEYWORDS: &[&str] = &[
    "fn", "let", "const", "mut", "pub", "use", "mod", "struct", "enum", "impl", "trait", "if",
    "else", "for", "while", "loop", "match", "return", "break", "continue", "in", "as", "where",
    "def", "class", "import", "from", "function", "var", "async", "await", "true", "false", "null",
    "None", "True", "False", "self", "Self", "this", "new", "type", "interface", "export",
    "default", "package", "func", "go", "select", "case", "switch", "try", "catch", "finally",
    "throw", "lambda", "yield", "with", "pass", "elif", "not", "and", "or", "is", "static", "void",
    "int", "string", "bool", "SELECT", "FROM", "WHERE", "JOIN", "INSERT", "UPDATE", "CREATE",
];

pub fn highlight_code_line(line: &str) -> Vec<(Range<usize>, u32)> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if let Some(end) = (c == b'#').then(|| attribute_open_end(b, i)).flatten() {
            out.push((i..end, C_KEYWORD));
            i = end;
            continue;
        } else if let Some(end) = (c == b'#').then(|| hex_colour_end(b, i)).flatten() {
            out.push((i..end, C_NUMBER));
            i = end;
            continue;
        } else if let Some(end) = (c == b'\'').then(|| lifetime_end(b, i)).flatten() {
            out.push((i..end, C_TYPE));
            i = end;
            continue;
        } else if (c == b'/' && b.get(i + 1) == Some(&b'/'))
            || c == b'#'
            || (c == b'-' && b.get(i + 1) == Some(&b'-') && !(i > 0 && is_ident_byte(b[i - 1])))
        {
            out.push((i..b.len(), C_COMMENT));
            break;
        } else if c == b'"' || c == b'\'' || c == b'`' {
            let start = i;
            i += 1;
            while i < b.len() && b[i] != c {
                if b[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(b.len());
            out.push((start..i, C_STRING));
            continue;
        } else if c.is_ascii_digit() {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'.' || b[i] == b'_') {
                i += 1;
            }
            out.push((start..i, C_NUMBER));
            continue;
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let word = &line[start..i];
            let next = line[i..].trim_start().chars().next();
            let color = if KEYWORDS.contains(&word) {
                Some(C_KEYWORD)
            } else if next == Some('(') || next == Some('!') {
                Some(C_FUNC)
            } else if word.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                Some(C_TYPE)
            } else {
                None
            };
            if let Some(color) = color {
                out.push((start..i, color));
            }
            continue;
        }
        i += line[i..].chars().next().map_or(1, |c| c.len_utf8());
    }
    out
}

fn is_ident_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

fn attribute_open_end(b: &[u8], hash: usize) -> Option<usize> {
    let rest = &b[hash..];
    if rest.starts_with(b"#[") {
        Some(hash + 2)
    } else if rest.starts_with(b"#![") {
        Some(hash + 3)
    } else {
        None
    }
}

fn hex_colour_end(b: &[u8], hash: usize) -> Option<usize> {
    let digits = b[hash + 1..].iter().take_while(|c| c.is_ascii_hexdigit()).count();
    let end = hash + 1 + digits;
    let terminated = b.get(end).is_none_or(|c| !is_ident_byte(*c));
    let before = b[..hash].iter().rev().find(|c| !c.is_ascii_whitespace());
    let in_value = matches!(before, Some(b':' | b'(' | b',' | b'=' | b'['));
    (matches!(digits, 3 | 4 | 6 | 8) && terminated && in_value).then_some(end)
}

fn lifetime_end(b: &[u8], quote: usize) -> Option<usize> {
    let start = quote + 1;
    if !b.get(start).is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_') {
        return None;
    }
    let end = start + b[start..].iter().take_while(|c| is_ident_byte(**c)).count();
    if b.get(end) == Some(&b'\'') {
        return None;
    }
    let before = b[..quote].iter().rev().find(|c| !c.is_ascii_whitespace()).copied();
    let unterminated = !b[end..].contains(&b'\'');
    let in_type = matches!(before, Some(b'&' | b'<')) || b.get(end) == Some(&b'>');
    (unterminated || in_type || &b[start..end] == b"static").then_some(end)
}

pub fn parse_table(s: &str) -> Option<(Vec<Vec<String>>, bool)> {
    let lines: Vec<&str> = s.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return None;
    }
    if lines.iter().any(|l| l.trim_start().contains('\t')) {
        let rows: Vec<Vec<String>> =
            lines.iter().map(|l| l.split('\t').map(|c| c.trim().to_string()).collect()).collect();
        if rows.iter().any(|r| r.len() >= 2) {
            return Some((rows, true));
        }
        return None;
    }
    if lines.len() < 2 || !lines.iter().all(|l| l.trim().contains('|')) {
        return None;
    }
    let is_sep = |l: &str| {
        let t = l.trim().trim_matches('|');
        !t.is_empty() && t.split('|').all(|c| {
            let c = c.trim();
            !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':') && c.contains('-')
        })
    };
    let mut header = false;
    let mut rows = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        if is_sep(l) {
            header |= i == 1;
            continue;
        }
        let t = l.trim();
        let t = t.strip_prefix('|').unwrap_or(t);
        let t = t.strip_suffix('|').unwrap_or(t);
        rows.push(t.split('|').map(|c| c.trim().to_string()).collect::<Vec<_>>());
    }
    let piped = lines.iter().all(|l| l.trim_start().starts_with('|'));
    let tabular = (piped && rows.iter().any(|r| r.len() >= 2)) || header;
    (tabular && !rows.is_empty()).then_some((rows, header))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AWKWARD: &[&str] = &[
        "", " ", "\n", "|", "||", "| a | b |\n|---|---|\n| 1 |", "\t", "a\tb\n\tc", "é|😀", "'", "\"", "//", "/*", "r#\"",
        "'a", "&'static str", "fn main() { let s = \"unterminated", "0x", "1e", "\\", "<'a>",
    ];

    #[test]
    fn parse_table_handles_awkward_text() {
        for a in AWKWARD {
            for b in AWKWARD {
                let _ = parse_table(&format!("{a}{b}\n{b}{a}"));
            }
        }
    }

    #[test]
    fn markdown_and_spreadsheet_tables_are_recognised() {
        let (rows, header) = parse_table("| Name | Age |\n|---|---|\n| Ann | 31 |").unwrap_or_default();
        assert!(header);
        assert_eq!(rows, vec![vec!["Name", "Age"], vec!["Ann", "31"]]);
        let (rows, _) = parse_table("a\tb\n1\t2").unwrap_or_default();
        assert_eq!(rows, vec![vec!["a", "b"], vec!["1", "2"]]);
        assert!(parse_table("just a sentence").is_none());
    }

    #[test]
    fn code_highlighting_stays_inside_the_line() {
        for a in AWKWARD {
            for b in AWKWARD {
                let line = format!("{a} {b}{a}");
                for (range, _) in highlight_code_line(&line) {
                    assert!(range.start <= range.end && range.end <= line.len(), "{line:?}: {range:?}");
                    assert!(line.is_char_boundary(range.start) && line.is_char_boundary(range.end), "{line:?}: {range:?}");
                }
            }
        }
    }

    #[test]
    fn rich_text_survives_a_serde_round_trip() {
        let t = RichText::from("Hello\nwörld 😀");
        let back: RichText = serde_json::from_str(&serde_json::to_string(&t).unwrap_or_default()).unwrap_or_default();
        assert_eq!(back, t);
        assert_eq!(back.to_string(), "Hello\nwörld 😀");
    }
}
