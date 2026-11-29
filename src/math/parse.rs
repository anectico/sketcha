use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Class {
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
pub(crate) enum Accent {
    Hat,
    Bar,
    Vec,
    Dot,
    Ddot,
    Tilde,
    Overline,
    Underline,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Limits {
    DisplayOnly,
    Always,
    Never,
}

#[derive(Clone, Debug)]
pub(crate) enum Node {
    Sym { text: String, font: MFont, class: Class, error: bool },
    Group(Vec<Node>),
    Frac { num: Box<Node>, den: Box<Node>, bar: bool },
    Styled { style: MStyle, body: Box<Node> },
    Sqrt { index: Option<Box<Node>>, body: Box<Node> },
    Scripts { base: Box<Node>, sup: Option<Box<Node>>, sub: Option<Box<Node>> },
    BigOp { text: String, integral: bool, limits: Limits },
    Func { name: String, limits: Limits },
    Delim { left: String, right: String, body: Box<Node> },
    Accent { kind: Accent, body: Box<Node> },
    Space(f32),
    Matrix { rows: Vec<Vec<Node>>, align: Vec<char> },
}

impl Node {
    pub(crate) fn class(&self) -> Option<Class> {
        Some(match self {
            Node::Sym { class, .. } => *class,
            Node::BigOp { .. } | Node::Func { .. } => Class::Op,
            Node::Scripts { base, .. } => base.class().unwrap_or(Class::Ord),
            Node::Styled { body, .. } => return body.class(),
            Node::Frac { .. } | Node::Delim { .. } | Node::Matrix { .. } => Class::Inner,
            Node::Space(_) => return None,
            _ => Class::Ord,
        })
    }
}

pub(crate) fn symbol(name: &str) -> Option<(&'static str, Class, MFont)> {
    use Class::*;
    use MFont::*;
    Some(match name {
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
        "lbrack" => ("[", Open, Upright),
        "rbrack" => ("]", Close, Upright),
        "colon" => (":", Punct, Upright),
        "|" | "Vert" => ("‖", Ord, Symbol),
        "vert" => ("|", Ord, Upright),
        "lvert" => ("|", Open, Upright),
        "rvert" => ("|", Close, Upright),
        "lVert" => ("‖", Open, Symbol),
        "rVert" => ("‖", Close, Symbol),
        "_" => ("_", Ord, Upright),
        "%" => ("%", Ord, Upright),
        "#" => ("#", Ord, Upright),
        "$" => ("$", Ord, Upright),
        "&" => ("&", Ord, Upright),
        "backslash" | "textbackslash" => ("\\", Ord, Upright),
        _ => return None,
    })
}

pub(crate) fn big_op(name: &str) -> Option<(&'static str, bool)> {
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

pub(crate) const FUNCS: &[&str] = &[
    "sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh",
    "log", "ln", "lg", "exp", "det", "dim", "ker", "deg", "gcd", "arg", "hom", "mod",
];
pub(crate) const LIMIT_FUNCS: &[&str] = &["lim", "limsup", "liminf", "max", "min", "sup", "inf", "Pr", "argmax", "argmin"];

pub(crate) fn double_struck(c: char) -> char {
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

pub(crate) fn calligraphic(c: char) -> char {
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

pub(crate) struct Parser {
    pub(crate) s: Vec<char>,
    pub(crate) i: usize,
    pub(crate) depth: u32,
}

pub(crate) const MAX_DEPTH: u32 = 40;
pub const MAX_SRC: usize = 4000;

impl Parser {
    pub(crate) fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    pub(crate) fn skip_ws(&mut self) {
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => self.i += 1,
                Some('%') => {
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.i += 1;
                    }
                }
                _ => break,
            }
        }
    }

    pub(crate) fn peek_command(&self) -> Option<String> {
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

    pub(crate) fn read_command(&mut self) -> String {
        let name = self.peek_command().unwrap_or_default();
        self.i += 1 + name.chars().count();
        name
    }

    pub(crate) fn read_raw_group(&mut self) -> String {
        self.skip_ws();
        match self.peek() {
            Some('{') => {}
            None | Some('}' | '&') => return String::new(),
            Some('\\') => return format!("\\{}", self.read_command()),
            Some(c) => {
                self.i += 1;
                return c.to_string();
            }
        }
        self.i += 1;
        let mut depth = 1;
        let mut out = String::new();
        while let Some(c) = self.peek() {
            self.i += 1;
            match c {
                '\\' => {
                    out.push(c);
                    if let Some(escaped) = self.peek() {
                        self.i += 1;
                        out.push(if escaped.is_whitespace() { ' ' } else { escaped });
                    }
                    continue;
                }
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            out.push(if c.is_whitespace() { ' ' } else { c });
        }
        out
    }

    pub(crate) fn read_delim(&mut self) -> String {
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
                match c {
                    '<' => "⟨".to_string(),
                    '>' => "⟩".to_string(),
                    c => c.to_string(),
                }
            }
            None => ".".to_string(),
        }
    }

    pub(crate) fn at_row_end(&self) -> bool {
        match self.peek() {
            None | Some('}') | Some('&') | Some(']') => true,
            Some('\\') => matches!(self.peek_command().as_deref(), Some("right" | "end" | "\\" | "cr")),
            _ => false,
        }
    }

    pub(crate) fn parse_row(&mut self, stop_at_bracket: bool) -> Vec<Node> {
        if self.depth >= MAX_DEPTH {
            self.i = self.s.len();
            return vec![Node::Sym { text: "…".into(), font: MFont::Upright, class: Class::Ord, error: true }];
        }
        self.depth += 1;
        let out = self.parse_row_inner(stop_at_bracket);
        self.depth -= 1;
        out
    }

    pub(crate) fn parse_row_inner(&mut self, stop_at_bracket: bool) -> Vec<Node> {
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

    pub(crate) fn parse_scripts(&mut self, mut base: Node) -> Node {
        loop {
            self.skip_ws();
            if let Some(forced) = self.peek_command().and_then(|c| match c.as_str() {
                "limits" => Some(Limits::Always),
                "nolimits" => Some(Limits::Never),
                _ => None,
            }) {
                self.read_command();
                base = with_limits(base, forced);
                continue;
            }
            match self.peek() {
                Some('^') | Some('_') => {
                    let is_sup = self.peek() == Some('^');
                    self.i += 1;
                    let arg = self.parse_arg();
                    let (b, mut sup, mut sub) = match base {
                        Node::Scripts { base, sup, sub } => (base, sup, sub),
                        other => (Box::new(other), None, None),
                    };
                    if is_sup {
                        sup = Some(Box::new(match sup.map(|s| *s) {
                            Some(Node::Group(mut g)) => {
                                g.push(arg);
                                Node::Group(g)
                            }
                            Some(primes) => Node::Group(vec![primes, arg]),
                            None => arg,
                        }));
                    } else {
                        sub = Some(Box::new(match sub.map(|s| *s) {
                            Some(Node::Group(mut g)) => {
                                g.push(arg);
                                Node::Group(g)
                            }
                            Some(earlier) => Node::Group(vec![earlier, arg]),
                            None => arg,
                        }));
                    }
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
                    let sup = Some(Box::new(match sup.map(|s| *s) {
                        Some(Node::Group(mut g)) => {
                            g.insert(0, p);
                            Node::Group(g)
                        }
                        Some(s) => Node::Group(vec![p, s]),
                        None => p,
                    }));
                    base = Node::Scripts { base: b, sup, sub };
                }
                _ => return base,
            }
        }
    }

    pub(crate) fn parse_arg(&mut self) -> Node {
        self.skip_ws();
        if self.depth >= MAX_DEPTH {
            self.i = self.s.len();
            return Node::Sym { text: "…".into(), font: MFont::Upright, class: Class::Ord, error: true };
        }
        self.depth += 1;
        let n = self.parse_arg_inner();
        self.depth -= 1;
        n
    }

    pub(crate) fn parse_arg_inner(&mut self) -> Node {
        if self.at_row_end() {
            return Node::Group(vec![]);
        }
        match self.peek() {
            Some(c) if c.is_ascii_digit() => {
                self.i += 1;
                sym(&c.to_string(), Class::Ord, MFont::Upright)
            }
            Some('{') => {
                self.i += 1;
                let mut row = self.parse_row(false);
                while matches!(self.peek_command().as_deref(), Some("\\" | "cr")) {
                    self.read_command();
                    self.skip_row_spacing();
                    row.extend(self.parse_row(false));
                }
                if self.peek() == Some('}') {
                    self.i += 1;
                }
                Node::Group(row)
            }
            Some(_) => self.parse_atom().unwrap_or(Node::Group(vec![])),
            None => Node::Group(vec![]),
        }
    }

    pub(crate) fn parse_atom(&mut self) -> Option<Node> {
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

    pub(crate) fn parse_command(&mut self) -> Node {
        let name = self.read_command();
        if let Some((s, class, font)) = symbol(&name) {
            return sym(s, class, font);
        }
        if let Some((s, integral)) = big_op(&name) {
            let limits = if integral { Limits::Never } else { Limits::DisplayOnly };
            return Node::BigOp { text: s.into(), integral, limits };
        }
        if FUNCS.contains(&name.as_str()) {
            return Node::Func { name, limits: Limits::Never };
        }
        if LIMIT_FUNCS.contains(&name.as_str()) {
            let name = match name.as_str() {
                "limsup" => "lim sup".to_string(),
                "liminf" => "lim inf".to_string(),
                "argmax" => "arg max".to_string(),
                "argmin" => "arg min".to_string(),
                _ => name,
            };
            return Node::Func { name, limits: Limits::DisplayOnly };
        }
        match name.as_str() {
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                let num = self.parse_arg();
                let den = self.parse_arg();
                let frac = Node::Frac { num: Box::new(num), den: Box::new(den), bar: true };
                with_style(frac, &name)
            }
            "binom" | "dbinom" | "tbinom" => {
                let num = self.parse_arg();
                let den = self.parse_arg();
                let frac = Node::Frac { num: Box::new(num), den: Box::new(den), bar: false };
                with_style(Node::Delim { left: "(".into(), right: ")".into(), body: Box::new(frac) }, &name)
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
            "text" | "textrm" | "textup" | "mbox" => sym(&expand_symbols(&self.read_raw_group()), Class::Ord, MFont::Upright),
            "textit" => sym(&expand_symbols(&self.read_raw_group()), Class::Ord, MFont::Italic),
            "textbf" => sym(&expand_symbols(&self.read_raw_group()), Class::Ord, MFont::Bold),
            "mathrm" => sym(&self.read_math_text(), Class::Ord, MFont::Upright),
            "mathit" => sym(&self.read_math_text(), Class::Ord, MFont::Italic),
            "mathbf" | "boldsymbol" | "bm" => sym(&self.read_math_text(), Class::Ord, MFont::Bold),
            "operatorname" => {
                self.skip_ws();
                let starred = self.peek() == Some('*');
                if starred {
                    self.i += 1;
                }
                let limits = if starred { Limits::DisplayOnly } else { Limits::Never };
                Node::Func { name: expand_symbols(&self.read_raw_group()), limits }
            }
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
            "displaystyle" => self.styled_rest(MStyle::Display),
            "textstyle" => self.styled_rest(MStyle::Text),
            "scriptstyle" => self.styled_rest(MStyle::Script),
            "scriptscriptstyle" => self.styled_rest(MStyle::ScriptScript),
            "limits" | "nolimits" | "big" | "Big" | "bigg" | "Bigg" | "bigl" | "bigr" | "Bigl" | "Bigr" | "hline" => {
                Node::Space(0.0)
            }
            n if n.chars().next().is_some_and(char::is_whitespace) => Node::Space(0.5),
            _ => Node::Sym { text: format!("\\{name}"), font: MFont::Upright, class: Class::Ord, error: true },
        }
    }

    pub(crate) fn skip_row_spacing(&mut self) {
        let save = self.i;
        self.skip_ws();
        if self.peek() != Some('[') {
            self.i = save;
            return;
        }
        let body = &self.s[self.i + 1..];
        let close = body.iter().position(|c| *c == ']');
        let is_length = |len: usize| {
            body[..len].iter().any(|c| c.is_ascii_digit())
                && body[..len].iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | ' '))
        };
        match close.filter(|len| is_length(*len)) {
            Some(len) => self.i += len + 2,
            None => self.i = save,
        }
    }

    pub(crate) fn styled_rest(&mut self, style: MStyle) -> Node {
        Node::Styled { style, body: Box::new(Node::Group(self.parse_row(false))) }
    }

    pub(crate) fn read_math_text(&mut self) -> String {
        expand_symbols(&self.read_raw_group()).chars().filter(|c| !c.is_whitespace()).collect()
    }

    pub(crate) fn accent(&mut self, kind: Accent) -> Node {
        Node::Accent { kind, body: Box::new(self.parse_arg()) }
    }

    pub(crate) fn parse_env(&mut self) -> Node {
        let env = self.read_raw_group();
        self.skip_ws();
        let takes_arg = matches!(env.as_str(), "array" | "alignedat" | "alignat" | "alignat*");
        let arg = if takes_arg && self.peek() == Some('{') { self.read_raw_group() } else { String::new() };
        let spec: Vec<char> = if env == "array" { array_columns(&arg) } else { Vec::new() };
        let mut rows: Vec<Vec<Node>> = vec![vec![]];
        loop {
            let cell = self.parse_row(false);
            rows.last_mut().unwrap().push(Node::Group(cell));
            self.skip_ws();
            match self.peek() {
                Some('&') => self.i += 1,
                Some('\\') => match self.peek_command().as_deref() {
                    Some("\\" | "cr") => {
                        self.read_command();
                        self.skip_row_spacing();
                        rows.push(vec![]);
                    }
                    Some("end") => {
                        self.read_command();
                        self.read_raw_group();
                        break;
                    }
                    _ => break,
                },
                _ => break,
            }
        }
        if rows.len() > 1 && rows.last().is_some_and(|r| r.iter().all(is_blank_group)) {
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
            "aligned" | "align" | "align*" | "split" | "alignedat" | "alignat" | "alignat*" => {
                for row in &mut rows {
                    for cell in row.iter_mut().skip(1).step_by(2) {
                        if let Node::Group(g) = cell {
                            g.insert(0, Node::Group(vec![]));
                        }
                    }
                }
                (".", ".", (0..cols).map(|i| if i % 2 == 0 { 'R' } else { 'l' }).collect())
            }
            "array" if !spec.is_empty() => (".", ".", spec),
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

pub(crate) fn with_style(node: Node, command: &str) -> Node {
    let style = match command {
        "dfrac" | "cfrac" | "dbinom" => MStyle::Display,
        "tfrac" | "tbinom" => MStyle::Text,
        _ => return node,
    };
    Node::Styled { style, body: Box::new(node) }
}

pub(crate) fn is_blank_group(node: &Node) -> bool {
    matches!(node, Node::Group(g) if g.iter().all(is_blank_group))
}

pub(crate) fn with_limits(node: Node, forced: Limits) -> Node {
    match node {
        Node::BigOp { text, integral, .. } => Node::BigOp { text, integral, limits: forced },
        Node::Func { name, .. } => Node::Func { name, limits: forced },
        Node::Scripts { base, sup, sub } => Node::Scripts { base: Box::new(with_limits(*base, forced)), sup, sub },
        other => other,
    }
}

pub(crate) fn array_columns(spec: &str) -> Vec<char> {
    let mut depth = 0usize;
    let mut out = Vec::new();
    for c in spec.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            'l' | 'c' | 'r' if depth == 0 => out.push(c),
            'p' | 'm' | 'b' if depth == 0 => out.push('l'),
            _ => {}
        }
    }
    out
}

pub(crate) fn expand_symbols(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' {
            let word_end = (i + 1..chars.len()).find(|&j| !chars[j].is_ascii_alphabetic()).unwrap_or(chars.len());
            let end = if word_end == i + 1 { (i + 2).min(chars.len()) } else { word_end };
            let name: String = chars[i + 1..end].iter().collect();
            let expansion = symbol(&name).map(|(s, ..)| s).or_else(|| text_space(&name));
            if let Some(s) = expansion.filter(|_| !name.is_empty()) {
                out.push_str(s);
                let is_word = word_end > i + 1;
                i = end;
                while is_word && chars.get(i) == Some(&' ') {
                    i += 1;
                }
                continue;
            }
            out.extend(&chars[i..end]);
            i = end;
            continue;
        }
        match chars[i] {
            '$' => {}
            '~' => out.push('\u{a0}'),
            c => out.push(c),
        }
        i += 1;
    }
    out
}

fn text_space(name: &str) -> Option<&'static str> {
    Some(match name {
        "," | ":" | ">" | ";" | "thinspace" | "medspace" | "thickspace" => "\u{2009}",
        " " | "enspace" => " ",
        "quad" => "\u{2003}",
        "qquad" => "\u{2003}\u{2003}",
        "!" => "",
        "\\" => " ",
        _ => return None,
    })
}

pub(crate) fn sym(text: &str, class: Class, font: MFont) -> Node {
    Node::Sym { text: text.to_string(), font, class, error: false }
}
