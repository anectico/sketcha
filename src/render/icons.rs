use crate::model::scene::Tool;
use crate::render::paint::Icon;
use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

macro_rules! lucide {
    ($($name:literal),* $(,)?) => {
        const ICONS: &[(&str, &[u8])] = &[$(($name, include_bytes!(concat!("../../assets/icons/", $name, ".svg")))),*];
    };
}

lucide!(
    "align-center-horizontal",
    "align-center-vertical",
    "align-end-horizontal",
    "align-end-vertical",
    "align-horizontal-distribute-center",
    "align-start-horizontal",
    "align-start-vertical",
    "align-vertical-distribute-center",
    "chevron-down",
    "chevron-right",
    "chevron-up",
    "circle",
    "code-xml",
    "diamond",
    "download",
    "ellipsis",
    "eraser",
    "eye",
    "eye-off",
    "frame",
    "grid-3x3",
    "hand",
    "highlighter",
    "history",
    "image",
    "layers",
    "library-big",
    "link",
    "lock",
    "lock-open",
    "magnet",
    "menu",
    "minus",
    "moon",
    "palette",
    "mouse-pointer-2",
    "move-up-right",
    "pencil",
    "play",
    "plus",
    "redo-2",
    "sigma",
    "square",
    "sun",
    "table",
    "type",
    "undo-2",
    "x",
);

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let name = path.strip_prefix("icons/").and_then(|p| p.strip_suffix(".svg"));
        Ok(ICONS.iter().find(|(n, _)| Some(*n) == name).map(|(_, data)| Cow::Borrowed(*data)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS.iter().map(|(n, _)| format!("icons/{n}.svg")).filter(|p| p.starts_with(path)).map(SharedString::from).collect())
    }
}

pub fn lucide_path(icon: Icon) -> Option<&'static str> {
    let name = match icon {
        Icon::Tool(t) => match t {
            Tool::Hand => "hand",
            Tool::Select => "mouse-pointer-2",
            Tool::Rectangle => "square",
            Tool::Diamond => "diamond",
            Tool::Ellipse => "circle",
            Tool::Arrow => "move-up-right",
            Tool::Line => "minus",
            Tool::Pencil => "pencil",
            Tool::Highlighter => "highlighter",
            Tool::Text => "type",
            Tool::Code => "code-xml",
            Tool::Math => "sigma",
            Tool::Table => "table",
            Tool::Image => "image",
            Tool::Frame => "frame",
            Tool::Eraser => "eraser",
        },
        Icon::Undo => "undo-2",
        Icon::Redo => "redo-2",
        Icon::Eye(true) => "eye",
        Icon::Eye(false) => "eye-off",
        Icon::Lock(true) => "lock",
        Icon::Lock(false) => "lock-open",
        Icon::Plus => "plus",
        Icon::Close => "x",
        Icon::Up => "chevron-up",
        Icon::Down => "chevron-down",
        Icon::Moon => "moon",
        Icon::Sun => "sun",
        Icon::Play => "play",
        Icon::Clock => "history",
        Icon::Books => "library-big",
        Icon::Layers => "layers",
        Icon::Menu => "menu",
        Icon::More => "ellipsis",
        Icon::Collapse => "chevron-right",
        Icon::Link => "link",
        Icon::Download => "download",
        Icon::Align(0) => "align-start-vertical",
        Icon::Align(1) => "align-center-vertical",
        Icon::Align(2) => "align-end-vertical",
        Icon::Align(3) => "align-start-horizontal",
        Icon::Align(4) => "align-center-horizontal",
        Icon::Align(_) => "align-end-horizontal",
        Icon::Distribute(true) => "align-horizontal-distribute-center",
        Icon::Distribute(false) => "align-vertical-distribute-center",
        Icon::Snap => "magnet",
        Icon::Palette => "palette",
        Icon::Paper => "grid-3x3",
        Icon::Width(_) | Icon::Rough(_) | Icon::Fill(_) | Icon::Transparent | Icon::Sharp | Icon::Round | Icon::Arrowhead(_) => {
            return None;
        }
    };
    ICONS.iter().find(|(n, _)| *n == name).map(|(n, _)| *n)
}
