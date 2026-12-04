use super::*;
use gpui::{App, Div, InteractiveElement, KeyBinding, Keystroke, Menu, MenuItem, OsAction, PromptLevel, SystemMenuType, actions};

pub const WEBSITE: &str = "https://sketcha.cc";
pub const ISSUES: &str = "https://github.com/anectico/sketcha/issues";

actions!(
    sketcha,
    [
        About,
        CheckForUpdates,
        HideSketcha,
        HideOthers,
        ShowAll,
        Quit,
        NewBoard,
        OpenBoard,
        SaveBoard,
        SaveBoardAs,
        BackupAll,
        CopyBoardLink,
        SaveAsTemplate,
        InsertImage,
        ExportPng,
        ExportSvg,
        CloseWindow,
        Undo,
        Redo,
        Cut,
        Copy,
        Paste,
        Duplicate,
        SelectAll,
        Group,
        Ungroup,
        ZoomIn,
        ZoomOut,
        ActualSize,
        ToggleDarkMode,
        Present,
        ToggleFullScreen,
        Minimize,
        Zoom,
        OpenWebsite,
        ReportIssue,
    ]
);


pub fn install(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", HideSketcha, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-n", NewBoard, None),
        KeyBinding::new("cmd-o", OpenBoard, None),
        KeyBinding::new("cmd-s", SaveBoard, None),
        KeyBinding::new("alt-cmd-s", SaveBoardAs, None),
        KeyBinding::new("shift-cmd-s", BackupAll, None),
        KeyBinding::new("shift-cmd-e", ExportPng, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("cmd-z", Undo, None),
        KeyBinding::new("shift-cmd-z", Redo, None),
        KeyBinding::new("cmd-x", Cut, None),
        KeyBinding::new("cmd-c", Copy, None),
        KeyBinding::new("cmd-v", Paste, None),
        KeyBinding::new("cmd-d", Duplicate, None),
        KeyBinding::new("cmd-a", SelectAll, None),
        KeyBinding::new("cmd-g", Group, None),
        KeyBinding::new("shift-cmd-g", Ungroup, None),
        KeyBinding::new("cmd-=", ZoomIn, None),
        KeyBinding::new("cmd--", ZoomOut, None),
        KeyBinding::new("cmd-0", ActualSize, None),
        KeyBinding::new("ctrl-cmd-f", ToggleFullScreen, None),
        KeyBinding::new("cmd-m", Minimize, None),
    ]);
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &HideSketcha, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &CheckForUpdates, cx| cx.open_url(RELEASES_URL));
    cx.on_action(|_: &OpenWebsite, cx| cx.open_url(WEBSITE));
    cx.on_action(|_: &ReportIssue, cx| cx.open_url(ISSUES));
    cx.set_menus([
        Menu::new("Sketcha").items([
            MenuItem::action("About Sketcha", About),
            MenuItem::action("Check for Updates…", CheckForUpdates),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide Sketcha", HideSketcha),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit Sketcha", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New Board", NewBoard),
            MenuItem::action("Open…", OpenBoard),
            MenuItem::separator(),
            MenuItem::action("Save", SaveBoard),
            MenuItem::action("Save As…", SaveBoardAs),
            MenuItem::action("Back Up All Boards…", BackupAll),
            MenuItem::separator(),
            MenuItem::action("Copy Link to Board", CopyBoardLink),
            MenuItem::action("Save Board as Template", SaveAsTemplate),
            MenuItem::separator(),
            MenuItem::action("Insert Image…", InsertImage),
            MenuItem::action("Export as PNG…", ExportPng),
            MenuItem::action("Export as SVG…", ExportSvg),
            MenuItem::separator(),
            MenuItem::action("Close Window", CloseWindow),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", Undo, OsAction::Undo),
            MenuItem::os_action("Redo", Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::action("Duplicate", Duplicate),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
            MenuItem::separator(),
            MenuItem::action("Group", Group),
            MenuItem::action("Ungroup", Ungroup),
        ]),
        Menu::new("View").items([
            MenuItem::action("Zoom In", ZoomIn),
            MenuItem::action("Zoom Out", ZoomOut),
            MenuItem::action("Actual Size", ActualSize),
            MenuItem::separator(),
            MenuItem::action("Dark Mode", ToggleDarkMode),
            MenuItem::action("Present Frames", Present),
            MenuItem::separator(),
            MenuItem::action("Enter Full Screen", ToggleFullScreen),
        ]),
        Menu::new("Window").items([MenuItem::action("Minimize", Minimize), MenuItem::action("Zoom", Zoom)]),
        Menu::new("Help").items([
            MenuItem::action("Sketcha Website", OpenWebsite),
            MenuItem::action("Report an Issue", ReportIssue),
        ]),
    ]);
}

impl Whiteboard {
    pub(crate) fn menu_actions(&self, root: Div, cx: &mut Context<Self>) -> Div {
        root.on_action(cx.listener(|this, _: &About, window, cx| this.show_about(window, cx)))
            .on_action(cx.listener(|this, _: &NewBoard, _, cx| this.run(cx, |this, _| this.new_board_from(&crate::content::templates::TEMPLATES[0]))))
            .on_action(cx.listener(|this, _: &OpenBoard, window, cx| this.press("cmd-o", window, cx)))
            .on_action(cx.listener(|this, _: &SaveBoard, window, cx| this.press("cmd-s", window, cx)))
            .on_action(cx.listener(|this, _: &SaveBoardAs, window, cx| this.press("alt-cmd-s", window, cx)))
            .on_action(cx.listener(|this, _: &BackupAll, window, cx| this.press("shift-cmd-s", window, cx)))
            .on_action(cx.listener(|this, _: &CopyBoardLink, _, cx| this.run(cx, |this, cx| this.copy_board_link(cx))))
            .on_action(cx.listener(|this, _: &SaveAsTemplate, _, cx| this.run(cx, |this, cx| this.save_board_as_template(cx))))
            .on_action(cx.listener(|this, _: &InsertImage, _, cx| this.run(cx, |this, cx| this.set_tool(Tool::Image, cx))))
            .on_action(cx.listener(|this, _: &ExportPng, window, cx| this.press("shift-cmd-e", window, cx)))
            .on_action(cx.listener(|this, _: &ExportSvg, window, cx| {
                this.end_preview();
                this.export_image(false, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|_, _: &CloseWindow, window, _| window.remove_window()))
            .on_action(cx.listener(|this, _: &Undo, window, cx| this.press("cmd-z", window, cx)))
            .on_action(cx.listener(|this, _: &Redo, window, cx| this.press("shift-cmd-z", window, cx)))
            .on_action(cx.listener(|this, _: &Cut, window, cx| this.press("cmd-x", window, cx)))
            .on_action(cx.listener(|this, _: &Copy, window, cx| this.press("cmd-c", window, cx)))
            .on_action(cx.listener(|this, _: &Paste, window, cx| this.press("cmd-v", window, cx)))
            .on_action(cx.listener(|this, _: &Duplicate, window, cx| this.press("cmd-d", window, cx)))
            .on_action(cx.listener(|this, _: &SelectAll, window, cx| this.press("cmd-a", window, cx)))
            .on_action(cx.listener(|this, _: &Group, window, cx| this.press("cmd-g", window, cx)))
            .on_action(cx.listener(|this, _: &Ungroup, window, cx| this.press("shift-cmd-g", window, cx)))
            .on_action(cx.listener(|this, _: &ZoomIn, window, cx| this.press("cmd-=", window, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| this.press("cmd--", window, cx)))
            .on_action(cx.listener(|this, _: &ActualSize, window, cx| this.press("cmd-0", window, cx)))
            .on_action(cx.listener(|this, _: &ToggleDarkMode, _, cx| this.run(cx, |this, _| this.set_dark(!this.dark))))
            .on_action(cx.listener(|this, _: &Present, _, cx| this.run(cx, |this, cx| this.start_presenting(cx))))
            .on_action(cx.listener(|_, _: &ToggleFullScreen, window, _| window.toggle_fullscreen()))
            .on_action(cx.listener(|_, _: &Minimize, window, _| window.minimize_window()))
            .on_action(cx.listener(|_, _: &Zoom, window, _| window.zoom_window()))
    }

    fn run(&mut self, cx: &mut Context<Self>, command: impl FnOnce(&mut Self, &mut Context<Self>)) {
        self.close_menu();
        command(self, cx);
        cx.notify();
    }

    fn press(&mut self, keys: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(keystroke) = Keystroke::parse(keys) else { return };
        let ev = KeyDownEvent { keystroke, is_held: false, prefer_character_input: false };
        self.on_key_down(&ev, window, cx);
        cx.notify();
    }

    fn show_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let detail = format!(
            "Version {}\n\nA hand-drawn whiteboard that keeps your boards on your Mac.\nFree and open source under the AGPL-3.0 licence.",
            option_env!("SKETCHA_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
        );
        let answer = window.prompt(PromptLevel::Info, "Sketcha", Some(&detail), &["OK", "Website"], cx);
        cx.spawn(async move |_, cx| {
            if answer.await == Ok(1) {
                let _ = cx.update(|cx| cx.open_url(WEBSITE));
            }
        })
        .detach();
    }
}
