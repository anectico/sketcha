use crate::model::text::RichText;
use serde::{Deserialize, Serialize};
use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct V2 {
    pub x: f32,
    pub y: f32,
}

pub const fn v2(x: f32, y: f32) -> V2 {
    V2 { x, y }
}

impl V2 {
    pub fn len(self) -> f32 {
        self.x.hypot(self.y)
    }
    pub fn norm(self) -> V2 {
        let l = self.len();
        if l < 1e-6 { v2(0., 0.) } else { v2(self.x / l, self.y / l) }
    }
    pub fn perp(self) -> V2 {
        v2(-self.y, self.x)
    }
    pub fn rotate(self, a: f32) -> V2 {
        let (s, c) = a.sin_cos();
        v2(self.x * c - self.y * s, self.x * s + self.y * c)
    }
    pub fn lerp(self, o: V2, t: f32) -> V2 {
        self + (o - self) * t
    }
    pub fn min(self, o: V2) -> V2 {
        v2(self.x.min(o.x), self.y.min(o.y))
    }
    pub fn max(self, o: V2) -> V2 {
        v2(self.x.max(o.x), self.y.max(o.y))
    }
    pub fn cross(self, o: V2) -> f32 {
        self.x * o.y - self.y * o.x
    }
}

impl Add for V2 {
    type Output = V2;
    fn add(self, o: V2) -> V2 {
        v2(self.x + o.x, self.y + o.y)
    }
}
impl Sub for V2 {
    type Output = V2;
    fn sub(self, o: V2) -> V2 {
        v2(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f32> for V2 {
    type Output = V2;
    fn mul(self, s: f32) -> V2 {
        v2(self.x * s, self.y * s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub min: V2,
    pub max: V2,
}

impl Rect {
    pub fn from_points(a: V2, b: V2) -> Rect {
        Rect { min: a.min(b), max: a.max(b) }
    }
    pub fn size(&self) -> V2 {
        self.max - self.min
    }
    pub fn center(&self) -> V2 {
        self.min.lerp(self.max, 0.5)
    }
    pub fn contains(&self, p: V2) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }
    pub fn contains_rect(&self, o: &Rect) -> bool {
        self.contains(o.min) && self.contains(o.max)
    }
    pub fn intersects(&self, o: &Rect) -> bool {
        self.min.x <= o.max.x && o.min.x <= self.max.x && self.min.y <= o.max.y && o.min.y <= self.max.y
    }
    pub fn union(&self, o: &Rect) -> Rect {
        Rect { min: self.min.min(o.min), max: self.max.max(o.max) }
    }
    pub fn inflate(&self, d: f32) -> Rect {
        Rect { min: self.min - v2(d, d), max: self.max + v2(d, d) }
    }
    pub fn corners(&self) -> [V2; 4] {
        [self.min, v2(self.max.x, self.min.y), self.max, v2(self.min.x, self.max.y)]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Hand,
    Select,
    Rectangle,
    Diamond,
    Ellipse,
    Arrow,
    Line,
    Pencil,
    Highlighter,
    Text,
    Code,
    Math,
    Table,
    Image,
    Frame,
    Eraser,
}

impl Tool {
    pub const ALL: [Tool; 16] = [
        Tool::Hand,
        Tool::Select,
        Tool::Rectangle,
        Tool::Diamond,
        Tool::Ellipse,
        Tool::Arrow,
        Tool::Line,
        Tool::Pencil,
        Tool::Highlighter,
        Tool::Text,
        Tool::Code,
        Tool::Math,
        Tool::Table,
        Tool::Image,
        Tool::Frame,
        Tool::Eraser,
    ];

    pub fn shortcut(self) -> &'static str {
        match self {
            Tool::Hand => "H",
            Tool::Select => "V",
            Tool::Rectangle => "R",
            Tool::Diamond => "D",
            Tool::Ellipse => "O",
            Tool::Arrow => "A",
            Tool::Line => "L",
            Tool::Pencil => "P",
            Tool::Highlighter => "M",
            Tool::Text => "T",
            Tool::Code => "C",
            Tool::Math => "F",
            Tool::Table => "B",
            Tool::Image => "I",
            Tool::Frame => "S",
            Tool::Eraser => "E",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tool::Hand => "Hand",
            Tool::Select => "Select",
            Tool::Rectangle => "Rectangle",
            Tool::Diamond => "Diamond",
            Tool::Ellipse => "Ellipse",
            Tool::Arrow => "Arrow",
            Tool::Line => "Line",
            Tool::Pencil => "Pencil",
            Tool::Highlighter => "Highlighter",
            Tool::Text => "Text",
            Tool::Code => "Code",
            Tool::Math => "Math",
            Tool::Table => "Table",
            Tool::Image => "Image",
            Tool::Frame => "Frame",
            Tool::Eraser => "Eraser",
        }
    }

    pub fn from_key(key: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|t| t.shortcut().eq_ignore_ascii_case(key))
    }

    pub fn shape(self) -> Option<Shape> {
        Some(match self {
            Tool::Rectangle => Shape::Rectangle,
            Tool::Diamond => Shape::Diamond,
            Tool::Ellipse => Shape::Ellipse,
            Tool::Arrow => Shape::Arrow,
            Tool::Line => Shape::Line,
            Tool::Pencil | Tool::Highlighter => Shape::Pencil,
            Tool::Text => Shape::Text,
            Tool::Code => Shape::Code,
            Tool::Math => Shape::Math,
            Tool::Table => Shape::Table,
            Tool::Frame => Shape::Frame,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Shape {
    Rectangle,
    Diamond,
    Ellipse,
    Arrow,
    Line,
    Pencil,
    Text,
    Code,
    Math,
    Table,
    Image,
    Frame,
}

impl Shape {
    pub fn is_box(self) -> bool {
        matches!(self, Shape::Rectangle | Shape::Diamond | Shape::Ellipse)
    }
    pub fn is_linear(self) -> bool {
        matches!(self, Shape::Arrow | Shape::Line)
    }
    pub fn bindable(self) -> bool {
        !matches!(self, Shape::Arrow | Shape::Line | Shape::Pencil | Shape::Frame)
    }
    pub fn is_block(self) -> bool {
        matches!(self, Shape::Text | Shape::Code | Shape::Math | Shape::Table | Shape::Image)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum FillStyle {
    Hachure,
    CrossHatch,
    Solid,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub stroke: u32,
    pub fill: Option<u32>,
    pub fill_style: FillStyle,
    pub width: f32,
    pub roughness: f32,
    pub font_size: f32,
    pub opacity: f32,
    pub rounded: bool,
    pub arrowhead: f32,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            stroke: 0x1e1e1e,
            fill: None,
            fill_style: FillStyle::Hachure,
            width: 2.0,
            roughness: 1.0,
            font_size: 24.0,
            opacity: 1.0,
            rounded: false,
            arrowhead: 0.8,
        }
    }
}

pub const TEXT_LINE_HEIGHT: f32 = 1.3;
pub const CODE_PAD: f32 = 14.0;
pub const MATH_PAD: f32 = 10.0;
pub const MATH_SRC_FS: f32 = 14.0;
pub const CELL_PAD_X: f32 = 10.0;
pub const CELL_PAD_Y: f32 = 6.0;
pub const FRAME_LABEL_FS: f32 = 15.0;
pub const FRAME_LABEL_GAP: f32 = 6.0;
pub const MAX_TABLE_ROWS: usize = 500;
pub const MAX_TABLE_COLS: usize = 100;
const FRAME_ROW_TOLERANCE: f32 = 80.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Table {
    pub cols: Vec<f32>,
    pub rows: Vec<f32>,
    pub cells: Vec<Vec<RichText>>,
    pub header: bool,
}

impl Table {
    pub fn new(rows: usize, cols: usize, font_size: f32) -> Table {
        Table {
            cols: vec![120.0; cols],
            rows: vec![font_size * TEXT_LINE_HEIGHT + CELL_PAD_Y * 2.0; rows],
            cells: vec![vec![RichText::default(); cols]; rows],
            header: true,
        }
    }

    pub fn from_rows(data: Vec<Vec<String>>, header: bool, font_size: f32) -> Table {
        let cols = data.iter().map(|r| r.len()).max().unwrap_or(1).clamp(1, MAX_TABLE_COLS);
        let rows = data.len().clamp(1, MAX_TABLE_ROWS);
        let mut t = Table::new(rows, cols, font_size);
        for (r, row) in data.into_iter().take(rows).enumerate() {
            for (c, cell) in row.into_iter().take(cols).enumerate() {
                t.cells[r][c] = RichText::from(cell.as_str());
            }
        }
        t.header = header;
        t
    }

    pub fn size(&self) -> V2 {
        v2(self.cols.iter().sum(), self.rows.iter().sum())
    }

    pub fn cell_origin(&self, r: usize, c: usize) -> V2 {
        v2(self.cols.iter().take(c).sum(), self.rows.iter().take(r).sum())
    }

    pub fn cell_at(&self, local: V2) -> Option<(usize, usize)> {
        if local.x < 0.0 || local.y < 0.0 {
            return None;
        }
        let find = |sizes: &[f32], v: f32| {
            let mut acc = 0.0;
            sizes.iter().position(|s| {
                acc += s;
                v < acc
            })
        };
        Some((find(&self.rows, local.y)?, find(&self.cols, local.x)?))
    }

    pub fn add_row(&mut self, at: usize, font_size: f32) {
        if self.rows.len() >= MAX_TABLE_ROWS {
            return;
        }
        let at = at.min(self.rows.len());
        self.rows.insert(at, font_size * TEXT_LINE_HEIGHT + CELL_PAD_Y * 2.0);
        self.cells.insert(at, vec![RichText::default(); self.cols.len()]);
    }

    pub fn add_col(&mut self, at: usize) {
        if self.cols.len() >= MAX_TABLE_COLS {
            return;
        }
        let at = at.min(self.cols.len());
        self.cols.insert(at, 120.0);
        for row in &mut self.cells {
            row.insert(at, RichText::default());
        }
    }

    pub fn remove_row(&mut self, at: usize) {
        if self.rows.len() > 1 && at < self.rows.len() {
            self.rows.remove(at);
            self.cells.remove(at);
        }
    }

    pub fn remove_col(&mut self, at: usize) {
        if self.cols.len() > 1 && at < self.cols.len() {
            self.cols.remove(at);
            for row in &mut self.cells {
                row.remove(at);
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Element {
    pub id: u64,
    pub shape: Shape,
    pub points: Vec<V2>,
    pub style: Style,
    pub seed: u32,
    #[serde(default)]
    pub text: RichText,
    #[serde(default)]
    pub table: Option<Table>,
    #[serde(default)]
    pub layer: u32,
    #[serde(default)]
    pub start_bind: Option<u64>,
    #[serde(default)]
    pub end_bind: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pressures: Vec<f32>,
    #[serde(skip)]
    pub measured: V2,
    #[serde(skip)]
    pub measured_key: u64,
}

impl Element {
    pub fn new(id: u64, shape: Shape, points: Vec<V2>, style: Style, seed: u32, layer: u32) -> Element {
        Element {
            id,
            shape,
            points,
            style,
            seed,
            text: RichText::default(),
            table: None,
            layer,
            start_bind: None,
            end_bind: None,
            file: None,
            group: None,
            pressures: Vec::new(),
            measured: V2::default(),
            measured_key: 0,
        }
    }

    fn text_size(&self) -> V2 {
        if self.measured.x > 0.0 {
            return self.measured;
        }
        let fs = self.style.font_size;
        let s = self.text.to_string();
        let lines: Vec<&str> = s.split('\n').collect();
        let max_chars = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0).max(1);
        v2(max_chars as f32 * fs * 0.5, lines.len() as f32 * fs * TEXT_LINE_HEIGHT)
    }

    pub fn bounds(&self) -> Rect {
        let o = self.points[0];
        match self.shape {
            Shape::Text => return Rect { min: o, max: o + self.text_size() },
            Shape::Code => {
                let s = self.text_size().max(v2(self.style.font_size * 8.0, 0.0));
                return Rect { min: o, max: o + s + v2(CODE_PAD * 2.0, CODE_PAD * 2.0) };
            }
            Shape::Table => {
                return Rect { min: o, max: o + self.table.as_ref().map_or(v2(1., 1.), |t| t.size()) };
            }
            Shape::Math => {
                let fs = self.style.font_size;
                let s = self.measured.max(v2(fs * 1.5, fs));
                return Rect { min: o, max: o + s + v2(MATH_PAD * 2.0, MATH_PAD * 2.0) };
            }
            _ => {}
        }
        let mut r = Rect { min: o, max: o };
        for p in &self.points[1..] {
            r.min = r.min.min(*p);
            r.max = r.max.max(*p);
        }
        r
    }

    pub fn corner_radius(&self) -> f32 {
        let s = self.bounds().size();
        if self.style.rounded { (s.x.min(s.y) * 0.2).min(32.0) } else { 0.0 }
    }

    pub fn polygon(&self) -> Option<Vec<V2>> {
        let b = self.bounds();
        match self.shape {
            Shape::Rectangle => {
                let r = self.corner_radius();
                if r <= 0.0 {
                    return Some(b.corners().to_vec());
                }
                let mut pts = Vec::new();
                let centers = [
                    (b.min + v2(r, r), std::f32::consts::PI),
                    (v2(b.max.x - r, b.min.y + r), -std::f32::consts::FRAC_PI_2),
                    (b.max - v2(r, r), 0.0),
                    (v2(b.min.x + r, b.max.y - r), std::f32::consts::FRAC_PI_2),
                ];
                for (c, start) in centers {
                    for i in 0..=6 {
                        let a = start + i as f32 / 6.0 * std::f32::consts::FRAC_PI_2;
                        pts.push(c + v2(a.cos(), a.sin()) * r);
                    }
                }
                Some(pts)
            }
            Shape::Diamond => {
                let c = b.center();
                Some(vec![v2(c.x, b.min.y), v2(b.max.x, c.y), v2(c.x, b.max.y), v2(b.min.x, c.y)])
            }
            Shape::Ellipse => {
                let c = b.center();
                let r = b.size() * 0.5;
                Some(
                    (0..64)
                        .map(|i| {
                            let t = i as f32 / 64.0 * std::f32::consts::TAU;
                            v2(c.x + r.x * t.cos(), c.y + r.y * t.sin())
                        })
                        .collect(),
                )
            }
            Shape::Text | Shape::Code | Shape::Math | Shape::Table | Shape::Image | Shape::Frame => {
                Some(b.corners().to_vec())
            }
            _ => None,
        }
    }

    pub fn hit(&self, p: V2, tol: f32) -> bool {
        let tol = tol + self.style.width * self.stroke_half_width_factor();
        if self.shape.is_block() {
            return self.bounds().inflate(tol).contains(p);
        }
        if self.shape == Shape::Frame {
            let b = self.bounds();
            return self.frame_label_rect().inflate(tol).contains(p)
                || polyline_distance(&b.corners(), true, p) <= tol * 1.5;
        }
        if let Some(poly) = self.polygon() {
            if self.style.fill.is_some() && point_in_polygon(p, &poly) {
                return true;
            }
            return polyline_distance(&poly, true, p) <= tol;
        }
        if self.points.len() == 1 {
            return (self.points[0] - p).len() <= tol;
        }
        polyline_distance(&self.points, false, p) <= tol
    }

    pub fn stroke_half_width_factor(&self) -> f32 {
        if self.pressures.is_empty() {
            return 0.5;
        }
        let peak = self.pressures.iter().fold(0.0f32, |acc, p| acc.max(p.clamp(0.0, 1.0)));
        0.2 + peak * 1.1
    }

    pub fn translate(&mut self, d: V2) {
        for p in &mut self.points {
            *p = *p + d;
        }
    }

    pub fn remap(&mut self, original: &[V2], from: Rect, to_a: V2, to_b: V2) {
        let fs = from.size();
        let sx = if fs.x.abs() < 1e-3 { 1.0 } else { (to_b.x - to_a.x) / fs.x };
        let sy = if fs.y.abs() < 1e-3 { 1.0 } else { (to_b.y - to_a.y) / fs.y };
        self.points = original
            .iter()
            .map(|p| v2(to_a.x + (p.x - from.min.x) * sx, to_a.y + (p.y - from.min.y) * sy))
            .collect();
    }

    pub fn frame_label_rect(&self) -> Rect {
        let b = self.bounds();
        let w = (self.text.len().max(5) as f32 * FRAME_LABEL_FS * 0.6 + 8.0 + FRAME_LABEL_FS * 2.4).min(b.size().x.max(60.0));
        let h = FRAME_LABEL_FS * TEXT_LINE_HEIGHT;
        let min = v2(b.min.x, b.min.y - FRAME_LABEL_GAP - h);
        Rect { min, max: min + v2(w, h) }
    }

    pub fn is_finite(&self) -> bool {
        self.points.iter().all(|p| p.x.is_finite() && p.y.is_finite())
    }

    pub fn math_editor_rect(&self) -> Rect {
        let b = self.bounds();
        let lines = self.text.lines();
        let max_chars = lines.iter().map(|l| l.len()).max().unwrap_or(0) as f32;
        let w = (max_chars * 0.6 * MATH_SRC_FS + 26.0).max(300.0);
        let h = lines.len() as f32 * MATH_SRC_FS * TEXT_LINE_HEIGHT + 16.0;
        let min = v2(b.min.x, b.max.y + 10.0);
        Rect { min, max: min + v2(w, h) }
    }

    pub fn boundary_toward(&self, toward: V2, gap: f32) -> V2 {
        let b = self.bounds();
        let c = b.center();
        let dir = (toward - c).norm();
        if dir.len() == 0.0 {
            return c;
        }
        let far = c + dir * (b.size().len() + 10.0);
        let poly = self.polygon().unwrap_or_else(|| b.corners().to_vec());
        let mut best: Option<f32> = None;
        for i in 0..poly.len() {
            if let Some(t) = segment_intersection(c, far, poly[i], poly[(i + 1) % poly.len()]) {
                best = Some(best.map_or(t, |b: f32| b.max(t)));
            }
        }
        let t = best.unwrap_or(0.0);
        c + (far - c) * t + dir * gap
    }
}

fn segment_intersection(a: V2, b: V2, c: V2, d: V2) -> Option<f32> {
    let r = b - a;
    let s = d - c;
    let den = r.cross(s);
    if den.abs() < 1e-9 {
        return None;
    }
    let t = (c - a).cross(s) / den;
    let u = (c - a).cross(r) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t)
}

pub fn segment_distance(p: V2, a: V2, b: V2) -> f32 {
    let ab = b - a;
    let l2 = ab.x * ab.x + ab.y * ab.y;
    if l2 < 1e-9 {
        return (p - a).len();
    }
    let t = (((p - a).x * ab.x + (p - a).y * ab.y) / l2).clamp(0.0, 1.0);
    (p - (a + ab * t)).len()
}

pub fn polyline_distance(pts: &[V2], closed: bool, p: V2) -> f32 {
    let mut best = f32::MAX;
    for w in pts.windows(2) {
        best = best.min(segment_distance(p, w[0], w[1]));
    }
    if closed && pts.len() > 2 {
        best = best.min(segment_distance(p, pts[pts.len() - 1], pts[0]));
    }
    best
}

pub fn point_in_polygon(p: V2, poly: &[V2]) -> bool {
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Layer {
    pub id: u32,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Paper {
    Blank,
    Dots,
    Grid,
    Ruled,
    Isometric,
}

impl Paper {
    pub const ALL: [Paper; 5] = [Paper::Blank, Paper::Dots, Paper::Grid, Paper::Ruled, Paper::Isometric];
    pub fn label(self) -> &'static str {
        match self {
            Paper::Blank => "Blank",
            Paper::Dots => "Dots",
            Paper::Grid => "Grid",
            Paper::Ruled => "Ruled",
            Paper::Isometric => "Isometric",
        }
    }
}

#[derive(Clone)]
pub struct Snapshot {
    pub elements: Vec<Element>,
    pub layers: Vec<Layer>,
}

pub fn new_uid() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let t = crate::platform::now_ms() as u64;
    let mut x = t ^ ((n as u64) << 40) ^ 0x9e37_79b9_7f4a_7c15;
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    format!("{t:x}-{x:016x}")
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Doc {
    #[serde(default = "new_uid")]
    pub uid: String,
    pub name: String,
    pub elements: Vec<Element>,
    pub layers: Vec<Layer>,
    pub active_layer: u32,
    pub pan: V2,
    pub zoom: f32,
    pub paper: Paper,
    pub next_id: u64,
    #[serde(skip)]
    pub undo: Vec<Snapshot>,
    #[serde(skip)]
    pub redo: Vec<Snapshot>,
}

impl Doc {
    pub fn new(name: impl Into<String>) -> Doc {
        Doc {
            uid: new_uid(),
            name: name.into(),
            elements: Vec::new(),
            layers: vec![Layer { id: 1, name: "Layer 1".into(), visible: true, locked: false }],
            active_layer: 1,
            pan: v2(0., 0.),
            zoom: 1.0,
            paper: Paper::Dots,
            next_id: 1,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub fn layer(&self, id: u32) -> Option<&Layer> {
        self.layers.iter().find(|l| l.id == id)
    }

    pub fn layer_index(&self, id: u32) -> usize {
        self.layers.iter().position(|l| l.id == id).unwrap_or(0)
    }

    pub fn paint_order(&self) -> Vec<usize> {
        let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); self.layers.len().max(1) * 2];
        let mut last: Option<(u32, Option<usize>)> = None;
        for (i, e) in self.elements.iter().enumerate() {
            let rank = match last {
                Some((id, rank)) if id == e.layer => rank,
                _ => {
                    let rank = self.layers.iter().position(|l| l.id == e.layer);
                    last = Some((e.layer, rank));
                    rank
                }
            };
            if rank.is_some_and(|r| !self.layers[r].visible) {
                continue;
            }
            let bucket = rank.unwrap_or(0) * 2 + usize::from(e.shape != Shape::Frame);
            buckets[bucket].push(i);
        }
        buckets.concat()
    }

    pub fn is_editable(&self, el: &Element) -> bool {
        self.layer(el.layer).is_none_or(|l| l.visible && !l.locked)
    }

    pub fn frames(&self) -> Vec<u64> {
        let mut f: Vec<(Rect, u64)> = self
            .elements
            .iter()
            .filter(|e| e.shape == Shape::Frame && self.layer(e.layer).is_none_or(|l| l.visible))
            .map(|e| (e.bounds(), e.id))
            .collect();
        f.sort_by(|(a, _), (b, _)| a.min.y.total_cmp(&b.min.y));
        let mut row = 0usize;
        let mut row_top = f.first().map_or(0.0, |(r, _)| r.min.y);
        let mut keyed: Vec<(usize, f32, u64)> = f
            .into_iter()
            .map(|(r, id)| {
                if r.min.y - row_top > FRAME_ROW_TOLERANCE {
                    row += 1;
                    row_top = r.min.y;
                }
                (row, r.min.x, id)
            })
            .collect();
        keyed.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        keyed.into_iter().map(|(_, _, id)| id).collect()
    }
}
