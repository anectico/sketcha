//! Bundled fonts (subsetted; see tools/subset-fonts.sh). Shared by the app and SVG export.

pub struct FontFile {
    pub family: &'static str,
    /// CSS font-weight value (a range for variable fonts).
    pub weight: &'static str,
    pub italic: bool,
    pub data: &'static [u8],
}

pub const FONTS: &[FontFile] = &[
    FontFile {
        family: "IBM Plex Sans",
        weight: "400 700",
        italic: false,
        data: include_bytes!("../assets/fonts/IBMPlexSans.ttf"),
    },
    FontFile {
        family: "Kalam",
        weight: "400",
        italic: false,
        data: include_bytes!("../assets/fonts/Kalam-Regular.ttf"),
    },
    FontFile {
        family: "Kalam",
        weight: "700",
        italic: false,
        data: include_bytes!("../assets/fonts/Kalam-Bold.ttf"),
    },
    FontFile {
        family: "JetBrains Mono",
        weight: "400 700",
        italic: false,
        data: include_bytes!("../assets/fonts/JetBrainsMono.ttf"),
    },
    FontFile {
        family: "STIX Two Text",
        weight: "400 700",
        italic: false,
        data: include_bytes!("../assets/fonts/STIXTwoText.ttf"),
    },
    FontFile {
        family: "STIX Two Text",
        weight: "400 700",
        italic: true,
        data: include_bytes!("../assets/fonts/STIXTwoText-Italic.ttf"),
    },
    FontFile {
        family: "Noto Sans Math",
        weight: "400",
        italic: false,
        data: include_bytes!("../assets/fonts/NotoSansMath.ttf"),
    },
];
