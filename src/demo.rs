//! Starter content: a welcome board showing the features, and a performance board.

use crate::rough::Rng;
use crate::scene::*;
use crate::text::{Mark, RichText};

fn rich(spans: &[(&str, Mark)]) -> RichText {
    let mut t = RichText::default();
    for (s, m) in spans {
        let at = t.len();
        t.insert(at, s, *m);
    }
    t
}

struct Builder {
    doc: Doc,
    seed: u32,
}

impl Builder {
    fn add(&mut self, shape: Shape, points: Vec<V2>, style: Style, layer: u32) -> u64 {
        let id = self.doc.next_id;
        self.doc.next_id += 1;
        self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        self.doc.elements.push(Element::new(id, shape, points, style, self.seed, layer));
        id
    }
    fn el(&mut self, id: u64) -> &mut Element {
        self.doc.elements.iter_mut().find(|e| e.id == id).unwrap()
    }
}

pub fn welcome_board() -> Doc {
    let mut doc = Doc::new("Welcome");
    doc.layers = vec![
        Layer { id: 1, name: "Diagram".into(), visible: true, locked: false },
        Layer { id: 2, name: "Notes".into(), visible: true, locked: false },
    ];
    doc.active_layer = 1;
    let mut b = Builder { doc, seed: 0x9e37_79b9 };
    let s = Style::default();
    let plain = Mark::default();
    let accent = Mark { color: Some(0x6965db), ..plain };
    let hl = Mark { highlight: Some(0xffec99), ..plain };
    let bold = Mark { bold: true, ..plain };

    // Title with inline colour + highlight (rich text).
    let id = b.add(Shape::Text, vec![v2(270., 112.)], Style { font_size: 34.0, ..s }, 2);
    b.el(id).text = rich(&[
        ("ex-concept", accent),
        (": the whiteboard ", plain),
        ("with tables, maths and code", hl),
    ]);

    // Table (most-wanted feature) with a header row.
    let rows = [
        ["Most wanted", "👍", "Here"],
        ["Tables", "260", "yes"],
        ["Highlight words", "185", "yes"],
        ["Colour text ranges", "145", "yes"],
        ["Tabs / many canvases", "88", "yes"],
        ["Notebook paper", "83", "yes"],
        ["LaTeX maths", "75", "yes"],
        ["Code blocks", "49", "yes"],
        ["Layers", "30", "yes"],
    ];
    let data: Vec<Vec<String>> = rows.iter().map(|r| r.iter().map(|c| c.to_string()).collect()).collect();
    let id = b.add(Shape::Table, vec![v2(270., 190.)], Style { font_size: 18.0, roughness: 1.0, ..s }, 1);
    let mut table = Table::from_rows(data, true, 18.0);
    for r in 1..table.cells.len() {
        let n = table.cells[r][2].len();
        table.cells[r][2].apply(0..n, |m| m.color = Some(0x2f9e44));
    }
    b.el(id).table = Some(table);

    // Code block with syntax highlighting.
    let id = b.add(Shape::Code, vec![v2(740., 190.)], Style { font_size: 15.0, ..s }, 1);
    b.el(id).text = RichText::from(
        "// rich text = a mark per character\nstruct Mark {\n    color: Option<u32>,\n    highlight: Option<u32>,\n    bold: bool,\n}",
    );

    // Typeset maths (LaTeX).
    for (pos, src) in [
        (v2(1100., 195.), "x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}"),
        (v2(1100., 310.), "\\sum_{n=1}^{\\infty} \\frac{1}{n^2} = \\frac{\\pi^2}{6}"),
        (v2(1100., 440.), "A = \\begin{pmatrix} \\cos\\theta & -\\sin\\theta \\\\ \\sin\\theta & \\cos\\theta \\end{pmatrix}"),
    ] {
        let id = b.add(Shape::Math, vec![pos], Style { font_size: 26.0, ..s }, 1);
        b.el(id).text = RichText::from(src);
    }

    // A small flow whose arrows stay attached when you move the shapes.
    let blue = Style { stroke: 0x1971c2, fill: Some(0xa5d8ff), rounded: true, ..s };
    let green = Style { stroke: 0x2f9e44, fill: Some(0xb2f2bb), fill_style: FillStyle::CrossHatch, ..s };
    let orange = Style { stroke: 0xf08c00, fill: Some(0xffec99), fill_style: FillStyle::Solid, ..s };
    let r1 = b.add(Shape::Rectangle, vec![v2(270., 600.), v2(440., 690.)], blue, 1);
    let r2 = b.add(Shape::Ellipse, vec![v2(560., 590.), v2(740., 700.)], green, 1);
    let r3 = b.add(Shape::Diamond, vec![v2(860., 585.), v2(1040., 705.)], orange, 1);
    for (a, z) in [(r1, r2), (r2, r3)] {
        let id = b.add(Shape::Arrow, vec![v2(0., 0.), v2(10., 0.)], s, 1);
        let e = b.el(id);
        e.start_bind = Some(a);
        e.end_bind = Some(z);
    }
    let t = Style { font_size: 20.0, ..s };
    for (pos, label) in [(v2(318., 630.), "Sketch"), (v2(610., 630.), "Connect"), (v2(918., 630.), "Share")] {
        let id = b.add(Shape::Text, vec![pos], t, 1);
        b.el(id).text = RichText::from(label);
    }

    // Notes layer: tips and a highlighter stroke.
    let id = b.add(Shape::Text, vec![v2(740., 400.)], Style { font_size: 18.0, stroke: 0x495057, ..s }, 2);
    b.el(id).text = rich(&[
        ("Try it: ", bold),
        ("double-click any text,\nselect a few words, then pick a\n", plain),
        ("colour", Mark { color: Some(0xe03131), ..plain }),
        (" or a ", plain),
        ("highlight", Mark { highlight: Some(0xb2f2bb), ..plain }),
        (".\nDrag the shapes below — the arrows\nstay attached. Paste a Markdown or\nspreadsheet table, or $$x^2$$ for maths.", plain),
    ]);
    let hl_style = Style { stroke: 0xffd43b, width: 14.0, opacity: 0.45, roughness: 0.0, ..s };
    let pts: Vec<V2> = (0..40).map(|i| v2(560. + i as f32 * 4.0, 735. + (i as f32 * 0.4).sin() * 1.5)).collect();
    b.add(Shape::Pencil, pts, hl_style, 2);

    b.doc
}

/// A board with many elements to show rendering speed.
pub fn perf_board(n: usize) -> Doc {
    let mut b = Builder { doc: Doc::new(format!("Perf test · {n}")), seed: 7 };
    b.doc.paper = Paper::Grid;
    let mut rng = Rng::new(42);
    let fills = [None, Some(0xffc9c9), Some(0xb2f2bb), Some(0xa5d8ff), Some(0xffec99)];
    let strokes = [0x1e1e1e, 0xe03131, 0x2f9e44, 0x1971c2, 0xf08c00];
    for i in 0..n {
        let x = rng.range(0., 6000.);
        let y = rng.range(0., 3600.);
        let w = rng.range(40., 160.);
        let h = rng.range(40., 120.);
        let style = Style {
            stroke: strokes[i % strokes.len()],
            fill: fills[(i / 3) % fills.len()],
            fill_style: if i % 2 == 0 { FillStyle::Hachure } else { FillStyle::Solid },
            ..Style::default()
        };
        let shape = match i % 4 {
            0 => Shape::Rectangle,
            1 => Shape::Ellipse,
            2 => Shape::Diamond,
            _ => Shape::Pencil,
        };
        let pts = if shape == Shape::Pencil {
            let mut p = v2(x, y);
            let mut a = rng.range(0., 6.28);
            (0..30)
                .map(|_| {
                    a += rng.range(-0.6, 0.6);
                    p = p + v2(a.cos(), a.sin()) * 5.0;
                    p
                })
                .collect()
        } else {
            vec![v2(x, y), v2(x + w, y + h)]
        };
        b.add(shape, pts, style, 1);
    }
    b.doc.zoom = 0.2;
    b.doc.pan = v2(300., 600.);
    b.doc
}
