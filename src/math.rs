//! A small TeX-style math typesetter: parses a practical LaTeX subset and lays it
//! out into positioned glyphs, rules and stroked paths (world units, baseline y = 0,
//! y grows downward).

use crate::scene::{V2, v2};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MFont {
    Upright,
    Italic,
    Bold,
    /// Operators and symbols (Noto Sans Math).
    Symbol,
}

#[derive(Clone, Debug)]
pub struct Glyph {
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub size: f32,
    pub font: MFont,
    pub error: bool,
}

#[derive(Clone, Debug, Default)]
pub struct MathLayout {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
    pub glyphs: Vec<Glyph>,
    /// Filled rectangles (min, max).
    pub rules: Vec<(V2, V2)>,
    /// Stroked polylines with their width.
    pub paths: Vec<(Vec<V2>, f32)>,
}

impl MathLayout {
    fn place(&mut self, other: &MathLayout, dx: f32, dy: f32) {
        let d = v2(dx, dy);
        for g in &other.glyphs {
            let mut g = g.clone();
            g.x += dx;
            g.y += dy;
            self.glyphs.push(g);
        }
        for (a, b) in &other.rules {
            self.rules.push((*a + d, *b + d));
        }
        for (p, w) in &other.paths {
            self.paths.push((p.iter().map(|q| *q + d).collect(), *w));
        }
    }
}

pub trait Measure {
    fn width(&mut self, text: &str, font: MFont, size: f32) -> f32;
}

// ---- parsing -------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum Class {
    Ord,
    Op,
    Bin,
    Rel,
    Open,
    Close,
    Punct,
    Inner,
}

#[derive(Clone, Copy, Debug)]
enum Accent {
    Hat,
    Bar,
    Vec,
    Dot,
    Ddot,
    Tilde,
    Overline,
    Underline,
}

#[derive(Clone, Debug)]
enum Node {
    Sym { text: String, font: MFont, class: Class, error: bool },
    Group(Vec<Node>),
    Frac { num: Box<Node>, den: Box<Node>, bar: bool },
    Sqrt { index: Option<Box<Node>>, body: Box<Node> },
    Scripts { base: Box<Node>, sup: Option<Box<Node>>, sub: Option<Box<Node>> },
    BigOp { text: String, integral: bool },
    Func { name: String, limits: bool },
    Delim { left: String, right: String, body: Box<Node> },
    Accent { kind: Accent, body: Box<Node> },
    Space(f32),
    Matrix { rows: Vec<Vec<Node>>, align: Vec<char> },
}

impl Node {
    fn class(&self) -> Option<Class> {
        Some(match self {
            Node::Sym { class, .. } => *class,
            Node::BigOp { .. } | Node::Func { .. } => Class::Op,
            Node::Scripts { base, .. } => base.class().unwrap_or(Class::Ord),
            Node::Frac { .. } | Node::Delim { .. } | Node::Matrix { .. } => Class::Inner,
            Node::Space(_) => return None,
            _ => Class::Ord,
        })
    }
}

fn symbol(name: &str) -> Option<(&'static str, Class, MFont)> {
    use Class::*;
    use MFont::*;
    Some(match name {
        // Greek (lowercase italic, uppercase upright).
        "alpha" => ("α", Ord, Italic),
        "beta" => ("β", Ord, Italic),
        "gamma" => ("γ", Ord, Italic),
        "delta" => ("δ", Ord, Italic),
        "epsilon" => ("ϵ", Ord, Italic),
        "varepsilon" => ("ε", Ord, Italic),
        "zeta" => ("ζ", Ord, Italic),
        "eta" => ("η", Ord, Italic),
        "theta" => ("θ", Ord, Italic),
        "vartheta" => ("ϑ", Ord, Italic),
        "iota" => ("ι", Ord, Italic),
        "kappa" => ("κ", Ord, Italic),
        "lambda" => ("λ", Ord, Italic),
        "mu" => ("μ", Ord, Italic),
        "nu" => ("ν", Ord, Italic),
        "xi" => ("ξ", Ord, Italic),
        "pi" => ("π", Ord, Italic),
        "varpi" => ("ϖ", Ord, Italic),
        "rho" => ("ρ", Ord, Italic),
        "varrho" => ("ϱ", Ord, Italic),
        "sigma" => ("σ", Ord, Italic),
        "varsigma" => ("ς", Ord, Italic),
        "tau" => ("τ", Ord, Italic),
        "upsilon" => ("υ", Ord, Italic),
        "phi" => ("ϕ", Ord, Italic),
        "varphi" => ("φ", Ord, Italic),
        "chi" => ("χ", Ord, Italic),
        "psi" => ("ψ", Ord, Italic),
        "omega" => ("ω", Ord, Italic),
        "Gamma" => ("Γ", Ord, Upright),
        "Delta" => ("Δ", Ord, Upright),
        "Theta" => ("Θ", Ord, Upright),
        "Lambda" => ("Λ", Ord, Upright),
        "Xi" => ("Ξ", Ord, Upright),
        "Pi" => ("Π", Ord, Upright),
        "Sigma" => ("Σ", Ord, Upright),
        "Upsilon" => ("Υ", Ord, Upright),
        "Phi" => ("Φ", Ord, Upright),
        "Psi" => ("Ψ", Ord, Upright),
        "Omega" => ("Ω", Ord, Upright),
        // Binary operators.
        "pm" => ("±", Bin, Upright),
        "mp" => ("∓", Bin, Symbol),
        "times" => ("×", Bin, Upright),
        "div" => ("÷", Bin, Upright),
        "cdot" => ("·", Bin, Upright),
        "ast" => ("∗", Bin, Symbol),
        "star" => ("⋆", Bin, Symbol),
        "circ" => ("∘", Bin, Symbol),
        "bullet" => ("•", Bin, Upright),
        "cup" => ("∪", Bin, Symbol),
        "cap" => ("∩", Bin, Symbol),
        "setminus" => ("∖", Bin, Symbol),
        "oplus" => ("⊕", Bin, Symbol),
        "otimes" => ("⊗", Bin, Symbol),
        "wedge" | "land" => ("∧", Bin, Symbol),
        "vee" | "lor" => ("∨", Bin, Symbol),
        // Relations.
        "le" | "leq" => ("≤", Rel, Symbol),
        "ge" | "geq" => ("≥", Rel, Symbol),
        "ne" | "neq" => ("≠", Rel, Symbol),
        "approx" => ("≈", Rel, Symbol),
        "equiv" => ("≡", Rel, Symbol),
        "sim" => ("∼", Rel, Symbol),
        "simeq" => ("≃", Rel, Symbol),
        "cong" => ("≅", Rel, Symbol),
        "propto" => ("∝", Rel, Symbol),
        "ll" => ("≪", Rel, Symbol),
        "gg" => ("≫", Rel, Symbol),
        "in" => ("∈", Rel, Symbol),
        "notin" => ("∉", Rel, Symbol),
        "ni" => ("∋", Rel, Symbol),
        "subset" => ("⊂", Rel, Symbol),
        "subseteq" => ("⊆", Rel, Symbol),
        "supset" => ("⊃", Rel, Symbol),
        "supseteq" => ("⊇", Rel, Symbol),
        "to" | "rightarrow" => ("→", Rel, Symbol),
        "leftarrow" | "gets" => ("←", Rel, Symbol),
        "Rightarrow" | "implies" => ("⇒", Rel, Symbol),
        "Leftarrow" => ("⇐", Rel, Symbol),
        "Leftrightarrow" | "iff" => ("⇔", Rel, Symbol),
        "leftrightarrow" => ("↔", Rel, Symbol),
        "mapsto" => ("↦", Rel, Symbol),
        "perp" => ("⊥", Rel, Symbol),
        "parallel" => ("∥", Rel, Symbol),
        "mid" => ("∣", Rel, Symbol),
        // Ordinary symbols.
        "infty" => ("∞", Ord, Symbol),
        "partial" => ("∂", Ord, Symbol),
        "nabla" => ("∇", Ord, Symbol),
        "forall" => ("∀", Ord, Symbol),
        "exists" => ("∃", Ord, Symbol),
        "emptyset" | "varnothing" => ("∅", Ord, Symbol),
        "angle" => ("∠", Ord, Symbol),
        "neg" | "lnot" => ("¬", Ord, Upright),
        "prime" => ("′", Ord, Upright),
        "hbar" => ("ℏ", Ord, Symbol),
        "ell" => ("ℓ", Ord, Symbol),
        "Re" => ("ℜ", Ord, Symbol),
        "Im" => ("ℑ", Ord, Symbol),
        "aleph" => ("ℵ", Ord, Symbol),
        "degree" => ("°", Ord, Upright),
        "ldots" | "dots" => ("…", Inner, Upright),
        "cdots" => ("⋯", Inner, Symbol),
        "vdots" => ("⋮", Ord, Symbol),
        "ddots" => ("⋱", Ord, Symbol),
        "langle" => ("⟨", Open, Symbol),
        "rangle" => ("⟩", Close, Symbol),
        "lfloor" => ("⌊", Open, Symbol),
        "rfloor" => ("⌋", Close, Symbol),
        "lceil" => ("⌈", Open, Symbol),
        "rceil" => ("⌉", Close, Symbol),
        "{" | "lbrace" => ("{", Open, Upright),
        "}" | "rbrace" => ("}", Close, Upright),
        "|" | "Vert" => ("‖", Ord, Symbol),
        "vert" => ("|", Ord, Upright),
        "_" => ("_", Ord, Upright),
        "%" => ("%", Ord, Upright),
        "#" => ("#", Ord, Upright),
        "$" => ("$", Ord, Upright),
        "&" => ("&", Ord, Upright),
        _ => return None,
    })
}

fn big_op(name: &str) -> Option<(&'static str, bool)> {
    Some(match name {
        "sum" => ("∑", false),
        "prod" => ("∏", false),
        "coprod" => ("∐", false),
        "bigcup" => ("⋃", false),
        "bigcap" => ("⋂", false),
        "bigoplus" => ("⨁", false),
        "int" => ("∫", true),
        "iint" => ("∬", true),
        "iiint" => ("∭", true),
        "oint" => ("∮", true),
        _ => return None,
    })
}

const FUNCS: &[&str] = &[
    "sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh",
    "log", "ln", "lg", "exp", "det", "dim", "ker", "deg", "gcd", "arg", "hom", "mod",
];
const LIMIT_FUNCS: &[&str] = &["lim", "limsup", "liminf", "max", "min", "sup", "inf", "Pr", "argmax", "argmin"];

fn double_struck(c: char) -> char {
    match c {
        'C' => 'ℂ',
        'H' => 'ℍ',
        'N' => 'ℕ',
        'P' => 'ℙ',
        'Q' => 'ℚ',
        'R' => 'ℝ',
        'Z' => 'ℤ',
        'A'..='Z' => char::from_u32(0x1D538 + (c as u32 - 'A' as u32)).unwrap_or(c),
        'a'..='z' => char::from_u32(0x1D552 + (c as u32 - 'a' as u32)).unwrap_or(c),
        '0'..='9' => char::from_u32(0x1D7D8 + (c as u32 - '0' as u32)).unwrap_or(c),
        _ => c,
    }
}

fn calligraphic(c: char) -> char {
    match c {
        'B' => 'ℬ',
        'E' => 'ℰ',
        'F' => 'ℱ',
        'H' => 'ℋ',
        'I' => 'ℐ',
        'L' => 'ℒ',
        'M' => 'ℳ',
        'R' => 'ℛ',
        'A'..='Z' => char::from_u32(0x1D49C + (c as u32 - 'A' as u32)).unwrap_or(c),
        _ => c,
    }
}

struct Parser {
    s: Vec<char>,
    i: usize,
    depth: u32,
}

/// Nesting limit: deeper input is shown as an error instead of overflowing the stack.
const MAX_DEPTH: u32 = 40;
/// Longest formula source that gets typeset.
pub const MAX_SRC: usize = 4000;

impl Parser {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    fn skip_ws(&mut self) {
        while self.peek().is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
    }

    fn peek_command(&self) -> Option<String> {
        if self.peek() != Some('\\') {
            return None;
        }
        let mut j = self.i + 1;
        let start = j;
        while j < self.s.len() && self.s[j].is_ascii_alphabetic() {
            j += 1;
        }
        if j == start && j < self.s.len() {
            j += 1;
        }
        Some(self.s[start..j].iter().collect())
    }

    fn read_command(&mut self) -> String {
        let name = self.peek_command().unwrap_or_default();
        self.i += 1 + name.chars().count();
        name
    }

    /// Raw text of a `{...}` group (for \text and friends).
    fn read_raw_group(&mut self) -> String {
        self.skip_ws();
        if self.peek() != Some('{') {
            return self.peek().map(|c| {
                self.i += 1;
                c.to_string()
            }).unwrap_or_default();
        }
        self.i += 1;
        let mut depth = 1;
        let mut out = String::new();
        while let Some(c) = self.peek() {
            self.i += 1;
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            out.push(c);
        }
        out
    }

    fn read_delim(&mut self) -> String {
        self.skip_ws();
        match self.peek() {
            Some('\\') => {
                let name = self.read_command();
                match symbol(&name) {
                    Some((s, ..)) => s.to_string(),
                    None => ".".to_string(),
                }
            }
            Some(c) => {
                self.i += 1;
                c.to_string()
            }
            None => ".".to_string(),
        }
    }

    fn at_row_end(&self) -> bool {
        match self.peek() {
            None | Some('}') | Some('&') | Some(']') => true,
            Some('\\') => matches!(self.peek_command().as_deref(), Some("right" | "end" | "\\" | "cr")),
            _ => false,
        }
    }

    fn parse_row(&mut self, stop_at_bracket: bool) -> Vec<Node> {
        if self.depth >= MAX_DEPTH {
            self.i = self.s.len();
            return vec![Node::Sym { text: "…".into(), font: MFont::Upright, class: Class::Ord, error: true }];
        }
        self.depth += 1;
        let out = self.parse_row_inner(stop_at_bracket);
        self.depth -= 1;
        out
    }

    fn parse_row_inner(&mut self, stop_at_bracket: bool) -> Vec<Node> {
        let mut out = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(']') && !stop_at_bracket {
                self.i += 1;
                out.push(sym("]", Class::Close, MFont::Upright));
                continue;
            }
            if self.at_row_end() {
                break;
            }
            let Some(atom) = self.parse_atom() else { break };
            let atom = self.parse_scripts(atom);
            out.push(atom);
        }
        out
    }

    fn parse_scripts(&mut self, mut base: Node) -> Node {
        loop {
            self.skip_ws();
            match self.peek() {
                Some('^') | Some('_') => {
                    let is_sup = self.peek() == Some('^');
                    self.i += 1;
                    let arg = self.parse_arg();
                    let (b, mut sup, mut sub) = match base {
                        Node::Scripts { base, sup, sub } => (base, sup, sub),
                        other => (Box::new(other), None, None),
                    };
                    if is_sup { sup = Some(Box::new(arg)) } else { sub = Some(Box::new(arg)) }
                    base = Node::Scripts { base: b, sup, sub };
                }
                Some('\'') => {
                    let mut primes = String::new();
                    while self.peek() == Some('\'') {
                        self.i += 1;
                        primes.push('′');
                    }
                    let (b, sup, sub) = match base {
                        Node::Scripts { base, sup, sub } => (base, sup, sub),
                        other => (Box::new(other), None, None),
                    };
                    let p = sym(&primes, Class::Ord, MFont::Upright);
                    let sup = Some(Box::new(match sup {
                        Some(s) => Node::Group(vec![p, *s]),
                        None => p,
                    }));
                    base = Node::Scripts { base: b, sup, sub };
                }
                _ => return base,
            }
        }
    }

    fn parse_arg(&mut self) -> Node {
        self.skip_ws();
        if self.depth >= MAX_DEPTH {
            // Too deep: swallow the rest so the caller unwinds quickly.
            self.i = self.s.len();
            return Node::Sym { text: "…".into(), font: MFont::Upright, class: Class::Ord, error: true };
        }
        self.depth += 1;
        let n = self.parse_arg_inner();
        self.depth -= 1;
        n
    }

    fn parse_arg_inner(&mut self) -> Node {
        match self.peek() {
            Some('{') => {
                self.i += 1;
                let row = self.parse_row(false);
                if self.peek() == Some('}') {
                    self.i += 1;
                }
                Node::Group(row)
            }
            Some(_) => self.parse_atom().unwrap_or(Node::Group(vec![])),
            None => Node::Group(vec![]),
        }
    }

    fn parse_atom(&mut self) -> Option<Node> {
        self.skip_ws();
        let c = self.peek()?;
        if c == '{' {
            return Some(self.parse_arg());
        }
        if c == '^' || c == '_' {
            return Some(Node::Group(vec![]));
        }
        if c == '\\' {
            return Some(self.parse_command());
        }
        self.i += 1;
        Some(match c {
            '0'..='9' | '.' => {
                let mut s = c.to_string();
                while let Some(d) = self.peek().filter(|d| d.is_ascii_digit() || *d == '.') {
                    s.push(d);
                    self.i += 1;
                }
                sym(&s, Class::Ord, MFont::Upright)
            }
            'a'..='z' | 'A'..='Z' => sym(&c.to_string(), Class::Ord, MFont::Italic),
            '+' => sym("+", Class::Bin, MFont::Upright),
            '-' => sym("−", Class::Bin, MFont::Upright),
            '*' => sym("∗", Class::Bin, MFont::Symbol),
            '=' | '<' | '>' | ':' => sym(&c.to_string(), Class::Rel, MFont::Upright),
            ',' | ';' => sym(&c.to_string(), Class::Punct, MFont::Upright),
            '(' | '[' => sym(&c.to_string(), Class::Open, MFont::Upright),
            ')' | '!' | '?' => sym(&c.to_string(), Class::Close, MFont::Upright),
            '|' | '/' => sym(&c.to_string(), Class::Ord, MFont::Upright),
            '~' => Node::Space(0.33),
            c if ('\u{391}'..='\u{3c9}').contains(&c) => {
                sym(&c.to_string(), Class::Ord, if c.is_lowercase() { MFont::Italic } else { MFont::Upright })
            }
            c if c.is_alphanumeric() => sym(&c.to_string(), Class::Ord, MFont::Upright),
            c => sym(&c.to_string(), Class::Ord, MFont::Symbol),
        })
    }

    fn parse_command(&mut self) -> Node {
        let name = self.read_command();
        if let Some((s, class, font)) = symbol(&name) {
            return sym(s, class, font);
        }
        if let Some((s, integral)) = big_op(&name) {
            return Node::BigOp { text: s.into(), integral };
        }
        if FUNCS.contains(&name.as_str()) {
            return Node::Func { name, limits: false };
        }
        if LIMIT_FUNCS.contains(&name.as_str()) {
            let name = match name.as_str() {
                "limsup" => "lim sup".to_string(),
                "liminf" => "lim inf".to_string(),
                "argmax" => "arg max".to_string(),
                "argmin" => "arg min".to_string(),
                _ => name,
            };
            return Node::Func { name, limits: true };
        }
        match name.as_str() {
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                let num = self.parse_arg();
                let den = self.parse_arg();
                Node::Frac { num: Box::new(num), den: Box::new(den), bar: true }
            }
            "binom" => {
                let num = self.parse_arg();
                let den = self.parse_arg();
                Node::Delim {
                    left: "(".into(),
                    right: ")".into(),
                    body: Box::new(Node::Frac { num: Box::new(num), den: Box::new(den), bar: false }),
                }
            }
            "sqrt" => {
                self.skip_ws();
                let index = if self.peek() == Some('[') {
                    self.i += 1;
                    let row = self.parse_row(true);
                    if self.peek() == Some(']') {
                        self.i += 1;
                    }
                    Some(Box::new(Node::Group(row)))
                } else {
                    None
                };
                Node::Sqrt { index, body: Box::new(self.parse_arg()) }
            }
            "text" | "textrm" | "mathrm" | "textup" | "mbox" => {
                let raw = self.read_raw_group();
                sym(&raw, Class::Ord, MFont::Upright)
            }
            "textit" | "mathit" => sym(&self.read_raw_group(), Class::Ord, MFont::Italic),
            "textbf" | "mathbf" | "boldsymbol" | "bm" => sym(&self.read_raw_group(), Class::Ord, MFont::Bold),
            "operatorname" => Node::Func { name: self.read_raw_group(), limits: false },
            "mathbb" => {
                let raw: String = self.read_raw_group().chars().map(double_struck).collect();
                sym(&raw, Class::Ord, MFont::Symbol)
            }
            "mathcal" => {
                let raw: String = self.read_raw_group().chars().map(calligraphic).collect();
                sym(&raw, Class::Ord, MFont::Symbol)
            }
            "left" => {
                let left = self.read_delim();
                let body = self.parse_row(false);
                let right = if self.peek_command().as_deref() == Some("right") {
                    self.read_command();
                    self.read_delim()
                } else {
                    ".".into()
                };
                Node::Delim { left, right, body: Box::new(Node::Group(body)) }
            }
            "right" => Node::Group(vec![]),
            "begin" => self.parse_env(),
            "hat" | "widehat" => self.accent(Accent::Hat),
            "bar" => self.accent(Accent::Bar),
            "vec" | "overrightarrow" => self.accent(Accent::Vec),
            "dot" => self.accent(Accent::Dot),
            "ddot" => self.accent(Accent::Ddot),
            "tilde" | "widetilde" => self.accent(Accent::Tilde),
            "overline" => self.accent(Accent::Overline),
            "underline" => self.accent(Accent::Underline),
            "quad" => Node::Space(1.0),
            "qquad" => Node::Space(2.0),
            "," | "thinspace" => Node::Space(3.0 / 18.0),
            ":" | ">" | "medspace" => Node::Space(4.0 / 18.0),
            ";" | "thickspace" => Node::Space(5.0 / 18.0),
            "!" => Node::Space(-3.0 / 18.0),
            " " | "enspace" => Node::Space(0.5),
            "displaystyle" | "textstyle" | "limits" | "nolimits" | "left." | "big" | "Big" | "bigg"
            | "Bigg" | "bigl" | "bigr" | "Bigl" | "Bigr" => Node::Group(vec![]),
            _ => Node::Sym { text: format!("\\{name}"), font: MFont::Upright, class: Class::Ord, error: true },
        }
    }

    fn accent(&mut self, kind: Accent) -> Node {
        Node::Accent { kind, body: Box::new(self.parse_arg()) }
    }

    fn parse_env(&mut self) -> Node {
        let env = self.read_raw_group();
        let mut rows: Vec<Vec<Node>> = vec![vec![]];
        loop {
            let cell = self.parse_row(false);
            rows.last_mut().unwrap().push(Node::Group(cell));
            self.skip_ws();
            match self.peek() {
                Some('&') => self.i += 1,
                Some('\\') => match self.read_command().as_str() {
                    "\\" | "cr" => rows.push(vec![]),
                    "end" => {
                        self.read_raw_group();
                        break;
                    }
                    _ => break,
                },
                Some('}') => self.i += 1,
                _ => break,
            }
        }
        if rows.len() > 1 && rows.last().is_some_and(|r| r.iter().all(|c| matches!(c, Node::Group(g) if g.is_empty()))) {
            rows.pop();
        }
        let cols = rows.iter().map(|r| r.len()).max().unwrap_or(1);
        let (left, right, align): (&str, &str, Vec<char>) = match env.as_str() {
            "pmatrix" => ("(", ")", vec!['c'; cols]),
            "bmatrix" => ("[", "]", vec!['c'; cols]),
            "Bmatrix" => ("{", "}", vec!['c'; cols]),
            "vmatrix" => ("|", "|", vec!['c'; cols]),
            "Vmatrix" => ("‖", "‖", vec!['c'; cols]),
            "cases" => ("{", ".", vec!['l'; cols]),
            "aligned" | "align" | "align*" | "split" => {
                (".", ".", (0..cols).map(|i| if i % 2 == 0 { 'r' } else { 'l' }).collect())
            }
            _ => (".", ".", vec!['c'; cols]),
        };
        let m = Node::Matrix { rows, align };
        if left == "." && right == "." {
            m
        } else {
            Node::Delim { left: left.into(), right: right.into(), body: Box::new(m) }
        }
    }
}

fn sym(text: &str, class: Class, font: MFont) -> Node {
    Node::Sym { text: text.to_string(), font, class, error: false }
}

// ---- layout -------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum MStyle {
    Display,
    Text,
    Script,
    ScriptScript,
}

impl MStyle {
    fn scale(self) -> f32 {
        match self {
            MStyle::Display | MStyle::Text => 1.0,
            MStyle::Script => 0.7,
            MStyle::ScriptScript => 0.5,
        }
    }
    fn frac(self) -> MStyle {
        match self {
            MStyle::Display => MStyle::Text,
            MStyle::Text => MStyle::Script,
            _ => MStyle::ScriptScript,
        }
    }
    fn script(self) -> MStyle {
        match self {
            MStyle::Display | MStyle::Text => MStyle::Script,
            _ => MStyle::ScriptScript,
        }
    }
}

const ASC: f32 = 0.70;
const DESC: f32 = 0.22;
const AXIS: f32 = 0.25;
const RULE: f32 = 0.055;

struct Ctx<'a> {
    base: f32,
    m: &'a mut dyn Measure,
}

fn glyph_box(ctx: &mut Ctx, text: &str, font: MFont, size: f32, error: bool) -> MathLayout {
    let w = ctx.m.width(text, font, size);
    let tall = text.chars().any(|c| "()[]{}|‖/".contains(c));
    let (asc, desc) = if tall { (0.76, 0.26) } else { (ASC, DESC) };
    MathLayout {
        width: w,
        ascent: asc * size,
        descent: desc * size,
        glyphs: vec![Glyph { x: 0.0, y: 0.0, text: text.into(), size, font, error }],
        ..Default::default()
    }
}

fn spacing(prev: Class, cur: Class) -> f32 {
    use Class::*;
    match (prev, cur) {
        (_, Bin) | (Bin, _) => 4.0 / 18.0,
        (Rel, Rel) | (Rel, Punct) | (Rel, Close) | (Open, Rel) => 0.0,
        (_, Rel) | (Rel, _) => 5.0 / 18.0,
        (Punct, _) => 3.0 / 18.0,
        (Op, Ord) | (Ord, Op) | (Op, Op) | (Close, Op) | (Op, Inner) | (Inner, Op) => 3.0 / 18.0,
        (Inner, Ord) | (Ord, Inner) | (Inner, Inner) | (Close, Inner) | (Inner, Open) => 3.0 / 18.0,
        _ => 0.0,
    }
}

fn layout_row(ctx: &mut Ctx, nodes: &[Node], st: MStyle) -> MathLayout {
    let size = ctx.base * st.scale();
    let mut out = MathLayout::default();
    let mut prev: Option<Class> = None;
    let mut x = 0.0;
    for (i, n) in nodes.iter().enumerate() {
        let mut class = n.class();
        // A binary operator with nothing to its left is unary (e.g. "-x").
        if class == Some(Class::Bin) {
            let next_ok = nodes[i + 1..].iter().find_map(|n| n.class());
            if matches!(prev, None | Some(Class::Bin | Class::Op | Class::Rel | Class::Open | Class::Punct))
                || matches!(next_ok, None | Some(Class::Rel | Class::Close | Class::Punct))
            {
                class = Some(Class::Ord);
            }
        }
        if let (Some(p), Some(c)) = (prev, class) {
            if st <= MStyle::Text {
                x += spacing(p, c) * size;
            }
        }
        let b = layout(ctx, n, st);
        out.place(&b, x, 0.0);
        x += b.width;
        out.ascent = out.ascent.max(b.ascent);
        out.descent = out.descent.max(b.descent);
        if class.is_some() {
            prev = class;
        }
    }
    out.width = x;
    if nodes.is_empty() {
        out.ascent = ASC * size * 0.5;
    }
    out
}

fn layout(ctx: &mut Ctx, node: &Node, st: MStyle) -> MathLayout {
    let size = ctx.base * st.scale();
    let axis = AXIS * size;
    let t = (RULE * size).max(0.6);
    match node {
        Node::Sym { text, font, error, .. } => glyph_box(ctx, text, *font, size, *error),
        Node::Group(nodes) => layout_row(ctx, nodes, st),
        Node::Space(em) => MathLayout { width: em * size, ..Default::default() },
        Node::Func { name, .. } => glyph_box(ctx, name, MFont::Upright, size, false),
        Node::BigOp { text, integral } => {
            let gs = size * if st == MStyle::Display { if *integral { 1.9 } else { 1.5 } } else { 1.15 };
            let mut b = glyph_box(ctx, text, MFont::Symbol, gs, false);
            let (ga, gd) = if *integral { (0.82 * gs, 0.30 * gs) } else { (0.78 * gs, 0.22 * gs) };
            // Center the glyph on the math axis.
            let y = (ga - gd) / 2.0 - axis;
            b.glyphs[0].y = y;
            b.ascent = ga - y;
            b.descent = gd + y;
            b.width += 0.08 * size;
            b
        }
        Node::Frac { num, den, bar } => {
            let n = layout(ctx, num, st.frac());
            let d = layout(ctx, den, st.frac());
            let gap = if st == MStyle::Display { 0.2 } else { 0.12 } * size;
            let pad = 0.12 * size;
            let w = n.width.max(d.width) + 2.0 * pad;
            let ny = -(axis + t / 2.0 + gap + n.descent);
            let dy = -axis + t / 2.0 + gap + d.ascent;
            let mut out = MathLayout { width: w, ..Default::default() };
            out.place(&n, (w - n.width) / 2.0, ny);
            out.place(&d, (w - d.width) / 2.0, dy);
            if *bar {
                out.rules.push((v2(0.04 * size, -axis - t / 2.0), v2(w - 0.04 * size, -axis + t / 2.0)));
            }
            out.ascent = -ny + n.ascent;
            out.descent = dy + d.descent;
            out
        }
        Node::Sqrt { index, body } => {
            let b = layout(ctx, body, st);
            let gap = 0.14 * size;
            let top = b.ascent + gap + t;
            let bottom = b.descent + 0.06 * size;
            let h = top + bottom;
            let sign_w = 0.5 * size + 0.06 * h;
            let mut out = MathLayout::default();
            let mut dx = 0.0;
            let idx = index.as_ref().map(|i| layout(ctx, i, MStyle::ScriptScript));
            if let Some(ix) = &idx {
                dx = (ix.width - 0.45 * sign_w).max(0.0);
                let iy = -top + h * 0.5 - 0.1 * size - ix.descent;
                out.place(ix, dx + 0.45 * sign_w - ix.width.min(0.45 * sign_w + dx), iy);
                out.ascent = out.ascent.max(-iy + ix.ascent);
            }
            let y0 = -top + t / 2.0;
            out.paths.push((
                vec![
                    v2(dx + 0.02 * size, -top + h * 0.62),
                    v2(dx + 0.22 * sign_w, -top + h * 0.53),
                    v2(dx + 0.5 * sign_w, bottom),
                    v2(dx + sign_w, y0),
                    v2(dx + sign_w + b.width + 0.12 * size, y0),
                ],
                t,
            ));
            out.place(&b, dx + sign_w + 0.06 * size, 0.0);
            out.width = dx + sign_w + b.width + 0.18 * size;
            out.ascent = out.ascent.max(top + t / 2.0);
            out.descent = bottom + t;
            out
        }
        Node::Scripts { base, sup, sub } => {
            let b = layout(ctx, base, st);
            let ss = st.script();
            let sp = sup.as_ref().map(|s| layout(ctx, s, ss));
            let sb = sub.as_ref().map(|s| layout(ctx, s, ss));
            let limits = match base.as_ref() {
                Node::BigOp { integral, .. } => !integral && st == MStyle::Display,
                Node::Func { limits, .. } => *limits && st == MStyle::Display,
                _ => false,
            };
            let mut out = MathLayout::default();
            if limits {
                let w = b.width.max(sp.as_ref().map_or(0., |s| s.width)).max(sb.as_ref().map_or(0., |s| s.width));
                out.place(&b, (w - b.width) / 2.0, 0.0);
                out.ascent = b.ascent;
                out.descent = b.descent;
                if let Some(s) = &sp {
                    let y = -(b.ascent + 0.1 * size + s.descent);
                    out.place(s, (w - s.width) / 2.0, y);
                    out.ascent = -y + s.ascent;
                }
                if let Some(s) = &sb {
                    let y = b.descent + 0.1 * size + s.ascent;
                    out.place(s, (w - s.width) / 2.0, y);
                    out.descent = y + s.descent;
                }
                out.width = w;
                return out;
            }
            out.place(&b, 0.0, 0.0);
            out.ascent = b.ascent;
            out.descent = b.descent;
            let is_integral = matches!(base.as_ref(), Node::BigOp { integral: true, .. });
            let small_base = matches!(base.as_ref(), Node::Sym { .. });
            let mut u = if small_base { 0.38 * size } else { (b.ascent - 0.3 * size).max(0.38 * size) };
            let mut v = if small_base { 0.2 * size } else { (b.descent - 0.15 * size).max(0.2 * size) };
            if let (Some(p), Some(q)) = (&sp, &sb) {
                v = v.max(0.25 * size);
                let clash = 0.2 * size - ((u - p.descent) - (q.ascent - v));
                if clash > 0.0 {
                    u += clash / 2.0;
                    v += clash / 2.0;
                }
            }
            let mut w = b.width;
            if let Some(p) = &sp {
                let x = b.width + if is_integral { 0.05 * size } else { 0.03 * size };
                out.place(p, x, -u);
                out.ascent = out.ascent.max(u + p.ascent);
                w = w.max(x + p.width);
            }
            if let Some(q) = &sb {
                let x = b.width - if is_integral { 0.25 * size } else { 0.0 };
                out.place(q, x, v);
                out.descent = out.descent.max(v + q.descent);
                w = w.max(x + q.width);
            }
            out.width = w + 0.04 * size;
            out
        }
        Node::Delim { left, right, body } => {
            let b = layout(ctx, body, st);
            let half = (b.ascent - axis).max(b.descent + axis) + 0.08 * size;
            let mut out = MathLayout::default();
            let mut x = 0.0;
            let small = half * 2.0 <= 1.1 * size;
            let put = |out: &mut MathLayout, ctx: &mut Ctx, d: &str, x: &mut f32, is_left: bool| {
                if d == "." {
                    *x += 0.05 * size;
                    return;
                }
                if small {
                    let font = if "()[]{}|".contains(d) { MFont::Upright } else { MFont::Symbol };
                    let g = glyph_box(ctx, d, font, size, false);
                    out.place(&g, *x, 0.0);
                    out.ascent = out.ascent.max(g.ascent);
                    out.descent = out.descent.max(g.descent);
                    *x += g.width;
                } else {
                    let dw = (0.32 * size + 0.05 * half).min(0.7 * size);
                    let top = -axis - half;
                    let bot = -axis + half;
                    let lw = (0.07 * size).max(1.0);
                    for p in delimiter_path(d, *x, dw, top, bot, -axis, is_left) {
                        out.paths.push((p, lw));
                    }
                    out.ascent = out.ascent.max(-top + lw);
                    out.descent = out.descent.max(bot + lw);
                    *x += dw;
                }
            };
            put(&mut out, ctx, left, &mut x, true);
            out.place(&b, x + 0.04 * size, 0.0);
            x += b.width + 0.08 * size;
            put(&mut out, ctx, right, &mut x, false);
            out.width = x;
            out.ascent = out.ascent.max(b.ascent);
            out.descent = out.descent.max(b.descent);
            out
        }
        Node::Accent { kind, body } => {
            let b = layout(ctx, body, st);
            let mut out = MathLayout::default();
            out.place(&b, 0.0, 0.0);
            out.width = b.width;
            out.ascent = b.ascent;
            out.descent = b.descent;
            let w = b.width;
            let narrow = w < 0.7 * size;
            let (x0, x1) = if narrow { (w * 0.5 - 0.22 * size, w * 0.5 + 0.22 * size) } else { (0.05 * w, 0.95 * w) };
            // Italic letters lean right; nudge accents to match.
            let (x0, x1) = if narrow { (x0 + 0.06 * size, x1 + 0.06 * size) } else { (x0, x1) };
            let y = -b.ascent - 0.08 * size;
            let lw = t;
            match kind {
                Accent::Bar | Accent::Overline => {
                    let (a, z) = if matches!(kind, Accent::Overline) { (0.0, w) } else { (x0, x1) };
                    out.rules.push((v2(a, y - t), v2(z, y)));
                    out.ascent += 0.08 * size + t;
                }
                Accent::Underline => {
                    let y = b.descent + 0.08 * size;
                    out.rules.push((v2(0.0, y), v2(w, y + t)));
                    out.descent += 0.08 * size + t;
                }
                Accent::Hat => {
                    let m = (x0 + x1) / 2.0;
                    out.paths.push((vec![v2(x0, y), v2(m, y - 0.18 * size), v2(x1, y)], lw));
                    out.ascent += 0.28 * size;
                }
                Accent::Vec => {
                    let yy = y - 0.08 * size;
                    out.paths.push((vec![v2(x0, yy), v2(x1, yy)], lw));
                    out.paths.push((vec![v2(x1 - 0.12 * size, yy - 0.08 * size), v2(x1, yy), v2(x1 - 0.12 * size, yy + 0.08 * size)], lw));
                    out.ascent += 0.24 * size;
                }
                Accent::Tilde => {
                    let pts = (0..=12)
                        .map(|i| {
                            let f = i as f32 / 12.0;
                            v2(x0 + (x1 - x0) * f, y - 0.08 * size - (f * std::f32::consts::TAU).sin() * 0.05 * size)
                        })
                        .collect();
                    out.paths.push((pts, lw));
                    out.ascent += 0.22 * size;
                }
                Accent::Dot | Accent::Ddot => {
                    let r = 0.045 * size;
                    let m = (x0 + x1) / 2.0;
                    let xs: Vec<f32> = if matches!(kind, Accent::Dot) { vec![m] } else { vec![m - 0.1 * size, m + 0.1 * size] };
                    for cx in xs {
                        out.rules.push((v2(cx - r, y - 0.1 * size - r), v2(cx + r, y - 0.1 * size + r)));
                    }
                    out.ascent += 0.2 * size;
                }
            }
            out
        }
        Node::Matrix { rows, align } => {
            let cst = if st == MStyle::Display { MStyle::Text } else { st };
            let cells: Vec<Vec<MathLayout>> =
                rows.iter().map(|r| r.iter().map(|c| layout(ctx, c, cst)).collect()).collect();
            let cols = cells.iter().map(|r| r.len()).max().unwrap_or(0);
            let mut col_w = vec![0.0f32; cols];
            for r in &cells {
                for (c, b) in r.iter().enumerate() {
                    col_w[c] = col_w[c].max(b.width);
                }
            }
            let row_asc: Vec<f32> = cells.iter().map(|r| r.iter().map(|b| b.ascent).fold(0.7 * size, f32::max)).collect();
            let row_desc: Vec<f32> = cells.iter().map(|r| r.iter().map(|b| b.descent).fold(0.25 * size, f32::max)).collect();
            let gap_y = 0.3 * size;
            let gap_x = 0.9 * size;
            let total_h: f32 = row_asc.iter().sum::<f32>() + row_desc.iter().sum::<f32>() + gap_y * (cells.len().max(1) - 1) as f32;
            let mut y = -axis - total_h / 2.0;
            let mut out = MathLayout::default();
            for (ri, r) in cells.iter().enumerate() {
                let base = y + row_asc[ri];
                let mut x = 0.0;
                for (c, b) in r.iter().enumerate() {
                    let a = align.get(c).copied().unwrap_or('c');
                    let off = match a {
                        'l' => 0.0,
                        'r' => col_w[c] - b.width,
                        _ => (col_w[c] - b.width) / 2.0,
                    };
                    out.place(b, x + off, base);
                    x += col_w[c] + if a == 'r' { 0.15 * size } else { gap_x };
                }
                y = base + row_desc[ri] + gap_y;
            }
            out.width = col_w.iter().sum::<f32>() + gap_x * (cols.max(1) - 1) as f32;
            out.ascent = axis + total_h / 2.0;
            out.descent = total_h / 2.0 - axis;
            out
        }
    }
}

/// Stretchy delimiters drawn as strokes.
fn delimiter_path(d: &str, x: f32, w: f32, top: f32, bot: f32, mid: f32, is_left: bool) -> Vec<Vec<V2>> {
    let h = bot - top;
    let opening = match d {
        ")" => "(",
        "]" => "[",
        "}" => "{",
        "⟩" => "⟨",
        "⌋" => "⌊",
        "⌉" => "⌈",
        other => other,
    };
    // Shapes are defined as left delimiters; right ones are mirrored.
    let _ = is_left;
    // Closing delimiters are drawn as mirrored opening ones.
    let is_left = opening == d;
    let mk = |pts: Vec<V2>| pts.into_iter().map(|p| if is_left { v2(x + p.x, p.y) } else { v2(x + w - p.x, p.y) }).collect::<Vec<_>>();
    match opening {
        "(" => vec![mk((0..=16)
            .map(|i| {
                let f = i as f32 / 16.0;
                v2(w * 0.8 - w * 0.55 * (f * std::f32::consts::PI).sin(), top + h * f)
            })
            .collect())],
        "[" => vec![mk(vec![v2(w * 0.8, top), v2(w * 0.3, top), v2(w * 0.3, bot), v2(w * 0.8, bot)])],
        "⌊" => vec![mk(vec![v2(w * 0.3, top), v2(w * 0.3, bot), v2(w * 0.8, bot)])],
        "⌈" => vec![mk(vec![v2(w * 0.8, top), v2(w * 0.3, top), v2(w * 0.3, bot)])],
        "{" => {
            let q = |a: V2, c: V2, b: V2| -> Vec<V2> {
                (0..=8)
                    .map(|i| {
                        let t = i as f32 / 8.0;
                        a * ((1. - t) * (1. - t)) + c * (2. * (1. - t) * t) + b * (t * t)
                    })
                    .collect()
            };
            let xm = w * 0.5;
            let mut pts = q(v2(w * 0.85, top), v2(xm, top), v2(xm, top + h * 0.12));
            pts.extend(q(v2(xm, mid - h * 0.1), v2(xm, mid), v2(w * 0.15, mid)));
            pts.extend(q(v2(w * 0.15, mid), v2(xm, mid), v2(xm, mid + h * 0.1)));
            pts.extend(q(v2(xm, bot - h * 0.12), v2(xm, bot), v2(w * 0.85, bot)));
            vec![mk(pts)]
        }
        "⟨" => vec![mk(vec![v2(w * 0.8, top), v2(w * 0.25, mid), v2(w * 0.8, bot)])],
        "|" => vec![vec![v2(x + w * 0.5, top), v2(x + w * 0.5, bot)]],
        "‖" => vec![
            vec![v2(x + w * 0.35, top), v2(x + w * 0.35, bot)],
            vec![v2(x + w * 0.65, top), v2(x + w * 0.65, bot)],
        ],
        _ => vec![],
    }
}

/// Typesets LaTeX `src` at font size `size` (display style).
pub fn typeset(src: &str, size: f32, m: &mut dyn Measure) -> MathLayout {
    let mut p = Parser { s: src.chars().take(MAX_SRC).collect(), i: 0, depth: 0 };
    let mut nodes = Vec::new();
    while p.i < p.s.len() {
        nodes.extend(p.parse_row(false));
        // Stray closers: show them rather than looping forever.
        if p.i < p.s.len() {
            let c = p.s[p.i];
            p.i += 1;
            if c == '\\' {
                p.i -= 1;
                let name = p.read_command();
                if name == "\\" || name == "cr" {
                    continue;
                }
                nodes.push(Node::Sym { text: format!("\\{name}"), font: MFont::Upright, class: Class::Ord, error: true });
            } else if c != '&' {
                nodes.push(Node::Sym { text: c.to_string(), font: MFont::Upright, class: Class::Ord, error: true });
            }
        }
    }
    let mut ctx = Ctx { base: size, m };
    layout_row(&mut ctx, &nodes, MStyle::Display)
}

/// Extracts the formula from text wrapped in `$$…$$`, `$…$` or `\[…\]`.
pub fn strip_math_delims(text: &str) -> Option<&str> {
    let t = text.trim();
    for (a, b) in [("$$", "$$"), ("\\[", "\\]"), ("$", "$")] {
        if t.len() > a.len() + b.len() && t.starts_with(a) && t.ends_with(b) {
            return Some(t[a.len()..t.len() - b.len()].trim());
        }
    }
    None
}
