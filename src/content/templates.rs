use crate::model::scene::*;
use crate::model::text::RichText;

pub struct Template {
    pub name: &'static str,
    pub description: &'static str,
    pub build: fn() -> Doc,
}

pub const TEMPLATES: &[Template] = &[
    Template { name: "Blank", description: "An empty board", build: blank },
    Template { name: "Flowchart", description: "Start, steps, a decision and connected arrows", build: flowchart },
    Template { name: "Retrospective", description: "Went well · To improve · Actions, with sticky notes", build: retro },
    Template { name: "Kanban", description: "To do · Doing · Done columns", build: kanban },
    Template { name: "Maths worksheet", description: "Ruled paper, problems as formulas, answer boxes", build: worksheet },
    Template { name: "Lesson slides", description: "Frames ready for presentation mode (Present)", build: slides },
    Template { name: "Mind map", description: "A central idea with branches", build: mind_map },
    Template { name: "Tier list", description: "S · A · B · C · D rows to rank anything", build: tier_list },
];

pub struct B {
    pub doc: Doc,
    seed: u32,
}

impl B {
    pub fn new(name: &str) -> B {
        B { doc: Doc::new(name), seed: 0x51ed_270b }
    }

    pub fn add(&mut self, shape: Shape, points: Vec<V2>, style: Style) -> u64 {
        let id = self.doc.next_id;
        self.doc.next_id += 1;
        self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let layer = self.doc.active_layer;
        self.doc.elements.push(Element::new(id, shape, points, style, self.seed, layer));
        id
    }

    pub fn el(&mut self, id: u64) -> &mut Element {
        self.doc.elements.iter_mut().find(|e| e.id == id).unwrap()
    }

    pub fn shape(&mut self, shape: Shape, x: f32, y: f32, w: f32, h: f32, style: Style) -> u64 {
        self.add(shape, vec![v2(x, y), v2(x + w, y + h)], style)
    }

    pub fn text(&mut self, x: f32, y: f32, s: &str, fs: f32, color: u32) -> u64 {
        let id = self.add(Shape::Text, vec![v2(x, y)], Style { font_size: fs, stroke: color, ..Style::default() });
        self.el(id).text = RichText::from(s);
        id
    }

    pub fn label(&mut self, on: u64, s: &str, fs: f32) -> u64 {
        let b = self.el(on).bounds();
        let c = b.center();
        let longest = s.lines().map(|l| l.chars().count()).max().unwrap_or(1) as f32;
        let lines = s.lines().count().max(1) as f32;
        let x = c.x - longest * fs * 0.24;
        let y = c.y - lines * fs * TEXT_LINE_HEIGHT * 0.5;
        self.text(x, y, s, fs, 0x1e1e1e)
    }

    pub fn arrow(&mut self, from: u64, to: u64) -> u64 {
        let (a, b) = (self.el(from).bounds().center(), self.el(to).bounds().center());
        let id = self.add(Shape::Arrow, vec![a, b], Style { roughness: 0.8, ..Style::default() });
        let e = self.el(id);
        e.start_bind = Some(from);
        e.end_bind = Some(to);
        id
    }

    pub fn frame(&mut self, x: f32, y: f32, w: f32, h: f32, name: &str, fill: Option<u32>) -> u64 {
        let id = self.shape(Shape::Frame, x, y, w, h, Style { fill, ..Style::default() });
        self.el(id).text = RichText::from(name);
        id
    }

    pub fn math(&mut self, x: f32, y: f32, src: &str, fs: f32) -> u64 {
        let id = self.add(Shape::Math, vec![v2(x, y)], Style { font_size: fs, ..Style::default() });
        self.el(id).text = RichText::from(src);
        id
    }

    pub fn group(&mut self, ids: &[u64]) {
        let gid = self.doc.next_id;
        self.doc.next_id += 1;
        for &id in ids {
            self.el(id).group = Some(gid);
        }
    }

    pub fn sticky(&mut self, x: f32, y: f32, s: &str, fill: u32) -> u64 {
        let style = Style { fill: Some(fill), fill_style: FillStyle::Solid, rounded: true, roughness: 0.5, width: 1.0, stroke: 0x868e96, ..Style::default() };
        let id = self.shape(Shape::Rectangle, x, y, 170., 110., style);
        self.text(x + 14., y + 14., s, 20., 0x1e1e1e);
        id
    }

    pub fn finish(mut self) -> Doc {
        let snapshot = self.doc.elements.clone();
        for e in &mut self.doc.elements {
            if !e.shape.is_linear() {
                continue;
            }
            let find = |id: Option<u64>| id.and_then(|id| snapshot.iter().find(|x| x.id == id));
            let (s, t) = (find(e.start_bind), find(e.end_bind));
            let last = e.points.len() - 1;
            let sc = s.map_or(e.points[0], |x| x.bounds().center());
            let tc = t.map_or(e.points[last], |x| x.bounds().center());
            if let Some(s) = s {
                e.points[0] = s.boundary_toward(tc, 6.0);
            }
            if let Some(t) = t {
                e.points[last] = t.boundary_toward(sc, 6.0);
            }
        }
        self.doc
    }
}

fn blank() -> Doc {
    Doc::new("Board")
}

fn flowchart() -> Doc {
    let mut b = B::new("Flowchart");
    let s = Style { roughness: 0.8, ..Style::default() };
    let start = b.shape(Shape::Ellipse, 80., 80., 180., 80., Style { fill: Some(0xb2f2bb), ..s });
    b.label(start, "Start", 22.);
    let step = b.shape(Shape::Rectangle, 340., 80., 200., 80., Style { rounded: true, fill: Some(0xa5d8ff), ..s });
    b.label(step, "Do the thing", 22.);
    let check = b.shape(Shape::Diamond, 620., 50., 200., 140., Style { fill: Some(0xffec99), ..s });
    b.label(check, "Done?", 22.);
    let fix = b.shape(Shape::Rectangle, 620., 280., 200., 80., Style { rounded: true, fill: Some(0xffc9c9), ..s });
    b.label(fix, "Fix it", 22.);
    let end = b.shape(Shape::Ellipse, 900., 80., 160., 80., Style { fill: Some(0xb2f2bb), ..s });
    b.label(end, "End", 22.);
    b.arrow(start, step);
    b.arrow(step, check);
    b.arrow(check, end);
    b.arrow(check, fix);
    b.arrow(fix, step);
    b.text(845., 92., "yes", 18., 0x2f9e44);
    b.text(728., 218., "no", 18., 0xe03131);
    b.text(80., 420., "Tip: drag a shape — arrows stay attached. Double-click a shape to label it.", 18., 0x868e96);
    b.finish()
}

fn columns(name: &str, cols: &[(&str, u32, &[&str])]) -> Doc {
    let mut b = B::new(name);
    b.doc.paper = Paper::Blank;
    b.text(40., -80., name, 36., 0x1e1e1e);
    for (i, (title, tint, notes)) in cols.iter().enumerate() {
        let x = 40. + i as f32 * 300.;
        b.frame(x, 0., 260., 620., title, Some(*tint));
        for (j, n) in notes.iter().enumerate() {
            b.sticky(x + 45., 30. + j as f32 * 135., n, 0xffec99);
        }
    }
    b.finish()
}

fn retro() -> Doc {
    columns(
        "Retrospective",
        &[
            ("Went well", 0xebfbee, &["Shipped on time", "Great pairing"]),
            ("To improve", 0xfff5f5, &["Flaky tests", "Long meetings"]),
            ("Action items", 0xe7f5ff, &["Fix CI by Friday"]),
        ],
    )
}

fn kanban() -> Doc {
    columns(
        "Kanban",
        &[
            ("To do", 0xf8f9fa, &["Write docs", "Design review", "Plan sprint"]),
            ("Doing", 0xfff9db, &["Image paste"]),
            ("Done", 0xebfbee, &["Dark mode"]),
        ],
    )
}

fn worksheet() -> Doc {
    let mut b = B::new("Maths worksheet");
    b.doc.paper = Paper::Ruled;
    b.text(0., -6., "Worksheet: algebra & calculus", 34., 0x1971c2);
    b.text(0., 58., "Name: ________________     Date: __________", 20., 0x495057);
    let problems = [
        ("1. Solve for x:", "x^2 - 5x + 6 = 0"),
        ("2. Differentiate:", "\\frac{d}{dx}\\left(x^3 + 2x\\right)"),
        ("3. Evaluate:", "\\int_0^1 x^2 \\, dx"),
        ("4. Simplify:", "\\sqrt{50} + \\sqrt{8}"),
    ];
    for (i, (q, f)) in problems.iter().enumerate() {
        let y = 140. + i as f32 * 150.;
        b.text(0., y, q, 22., 0x1e1e1e);
        b.math(190., y - 14., f, 28.);
        b.shape(Shape::Rectangle, 560., y - 18., 300., 90., Style { rounded: true, stroke: 0xadb5bd, width: 1.0, roughness: 0.5, ..Style::default() });
        b.text(572., y - 12., "Answer", 16., 0xadb5bd);
    }
    b.finish()
}

fn slides() -> Doc {
    let mut b = B::new("Lesson slides");
    b.doc.paper = Paper::Blank;
    let (w, h, gap) = (960., 540., 120.);
    b.frame(0., 0., w, h, "Title", Some(0xf8f9fa));
    b.text(80., 180., "Pythagoras' theorem", 56., 0x1e1e1e);
    b.text(84., 270., "A short lesson · click Present to start", 26., 0x868e96);

    let x2 = w + gap;
    b.frame(x2, 0., w, h, "The idea", Some(0xf8f9fa));
    b.text(x2 + 60., 50., "The idea", 40., 0x1971c2);
    b.text(x2 + 60., 130., "In a right triangle, the square on the\nhypotenuse equals the sum of the\nsquares on the other two sides.", 26., 0x1e1e1e);
    b.math(x2 + 300., 340., "a^2 + b^2 = c^2", 48.);

    let x3 = (w + gap) * 2.0;
    b.frame(x3, 0., w, h, "Example", Some(0xf8f9fa));
    b.text(x3 + 60., 50., "Example", 40., 0x1971c2);
    b.add(Shape::Line, vec![v2(x3 + 120., 420.), v2(x3 + 420., 420.)], Style::default());
    b.add(Shape::Line, vec![v2(x3 + 420., 420.), v2(x3 + 420., 195.)], Style::default());
    b.add(Shape::Line, vec![v2(x3 + 420., 195.), v2(x3 + 120., 420.)], Style::default());
    b.text(x3 + 250., 430., "4", 24., 0x1e1e1e);
    b.text(x3 + 432., 295., "3", 24., 0x1e1e1e);
    b.text(x3 + 230., 270., "c", 24., 0xe03131);
    b.math(x3 + 520., 260., "c = \\sqrt{3^2 + 4^2} = 5", 34.);
    b.finish()
}

fn mind_map() -> Doc {
    let mut b = B::new("Mind map");
    let s = Style { roughness: 1.0, ..Style::default() };
    let center = b.shape(Shape::Ellipse, 380., 260., 240., 120., Style { fill: Some(0xd0bfff), fill_style: FillStyle::Solid, ..s });
    b.label(center, "Big idea", 28.);
    let ideas = [("Why", 0xffc9c9), ("Who", 0xb2f2bb), ("How", 0xa5d8ff), ("When", 0xffec99), ("Risks", 0xffd8a8)];
    for (i, (name, fill)) in ideas.iter().enumerate() {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / ideas.len() as f32;
        let c = v2(500., 320.) + v2(a.cos() * 360., a.sin() * 240.);
        let n = b.shape(Shape::Rectangle, c.x - 80., c.y - 34., 160., 68., Style { rounded: true, fill: Some(*fill), fill_style: FillStyle::Solid, ..s });
        b.label(n, name, 22.);
        let l = b.add(Shape::Line, vec![v2(0., 0.), v2(1., 1.)], s);
        let e = b.el(l);
        e.start_bind = Some(center);
        e.end_bind = Some(n);
    }
    b.finish()
}

fn tier_list() -> Doc {
    let mut b = B::new("Tier list");
    b.doc.paper = Paper::Blank;
    b.doc.layers = vec![
        Layer { id: 1, name: "Tiers".into(), visible: true, locked: false },
        Layer { id: 2, name: "Items".into(), visible: true, locked: false },
    ];
    b.doc.active_layer = 1;
    b.text(0., -90., "Tier list", 40., 0x1e1e1e);
    let tiers = [("S", 0xff8787), ("A", 0xffc078), ("B", 0xffe066), ("C", 0xd8f5a2), ("D", 0x99e9f2)];
    let (label_w, row_w, row_h, gap) = (110., 1040., 110., 8.);
    let flat = Style { roughness: 0.4, width: 1.0, stroke: 0x868e96, fill_style: FillStyle::Solid, ..Style::default() };
    for (i, (tier, fill)) in tiers.iter().enumerate() {
        let y = i as f32 * (row_h + gap);
        let label = b.shape(Shape::Rectangle, 0., y, label_w, row_h, Style { fill: Some(*fill), ..flat });
        b.label(label, tier, 48.);
        b.shape(Shape::Rectangle, label_w + gap, y, row_w, row_h, Style { fill: Some(0xf8f9fa), ..flat });
    }
    let tray_y = tiers.len() as f32 * (row_h + gap) + 50.;
    b.frame(0., tray_y, label_w + gap + row_w, 150., "Unranked", Some(0xf1f3f5));
    b.text(0., tray_y + 175., "Drag items into a tier, or paste images to rank pictures.\nThe rows are on the locked Tiers layer: unlock it in Layers to change them.", 18., 0x868e96);
    b.doc.active_layer = 2;
    let item = Style { rounded: true, roughness: 0.5, width: 1.0, stroke: 0x495057, fill: Some(0xffffff), fill_style: FillStyle::Solid, ..Style::default() };
    for i in 0..6 {
        let card = b.shape(Shape::Rectangle, 24. + i as f32 * 130., tray_y + 30., 110., 90., item);
        let label = b.label(card, &format!("Item {}", i + 1), 20.);
        b.group(&[card, label]);
    }
    let mut doc = b.finish();
    for l in &mut doc.layers {
        l.locked = l.id == 1;
    }
    doc
}

pub fn builtin_library() -> Vec<(&'static str, Vec<Element>)> {
    let mut out = Vec::new();
    let s = Style { roughness: 0.8, ..Style::default() };

    let mut b = B::new("");
    b.sticky(0., 0., "Note", 0xffec99);
    out.push(("Sticky note", b.doc.elements));

    let mut b = B::new("");
    let d = b.shape(Shape::Diamond, 0., 0., 160., 110., Style { fill: Some(0xffec99), ..s });
    b.label(d, "Yes?", 20.);
    out.push(("Decision", b.doc.elements));

    let mut b = B::new("");
    let fill = Style { fill: Some(0xa5d8ff), fill_style: FillStyle::Solid, ..s };
    b.shape(Shape::Rectangle, 0., 15., 120., 110., Style { stroke: 0xa5d8ff, ..fill });
    b.shape(Shape::Ellipse, 0., 105., 120., 30., fill);
    b.add(Shape::Line, vec![v2(0., 18.), v2(0., 120.)], s);
    b.add(Shape::Line, vec![v2(120., 18.), v2(120., 120.)], s);
    b.shape(Shape::Ellipse, 0., 0., 120., 34., Style { fill: Some(0xd0ebff), fill_style: FillStyle::Solid, ..s });
    b.add(Shape::Pencil, (0..=16).map(|i| {
        let t = std::f32::consts::PI * i as f32 / 16.0;
        v2(60. - 60. * t.cos(), 120. + 15. * t.sin())
    }).collect(), Style { roughness: 0.0, ..s });
    out.push(("Database", b.doc.elements));

    let mut b = B::new("");
    b.shape(Shape::Ellipse, 30., 0., 40., 40., s);
    b.add(Shape::Line, vec![v2(50., 40.), v2(50., 100.)], s);
    b.add(Shape::Line, vec![v2(15., 60.), v2(85., 60.)], s);
    b.add(Shape::Line, vec![v2(50., 100.), v2(22., 140.)], s);
    b.add(Shape::Line, vec![v2(50., 100.), v2(78., 140.)], s);
    out.push(("Person", b.doc.elements));

    let mut b = B::new("");
    let c = Style { fill: Some(0xe7f5ff), fill_style: FillStyle::Solid, stroke: 0x1971c2, ..s };
    b.shape(Shape::Ellipse, 0., 30., 90., 60., c);
    b.shape(Shape::Ellipse, 50., 0., 100., 80., c);
    b.shape(Shape::Ellipse, 110., 30., 90., 60., c);
    b.shape(Shape::Ellipse, 40., 45., 120., 55., Style { stroke: 0xe7f5ff, ..c });
    out.push(("Cloud", b.doc.elements));

    let mut b = B::new("");
    let r = b.shape(Shape::Rectangle, 0., 0., 200., 90., Style { rounded: true, ..s });
    b.label(r, "Server", 22.);
    b.add(Shape::Line, vec![v2(20., 70.), v2(60., 70.)], Style { width: 4.0, stroke: 0x2f9e44, ..s });
    out.push(("Box + label", b.doc.elements));
    out
}
