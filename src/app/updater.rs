use gpui::App;

#[cfg(feature = "sparkle")]
mod sparkle {
    use gpui::{App, Global};
    use sparkle_updater::{MainThreadMarker, SparkleUpdater, UpdaterConfig};
    use std::rc::Rc;

    struct Updater(Rc<SparkleUpdater>);

    impl Global for Updater {}

    pub fn start(cx: &mut App) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        match SparkleUpdater::new(mtm, UpdaterConfig::default()) {
            Ok(Some(updater)) => cx.set_global(Updater(Rc::new(updater))),
            Ok(None) => {}
            Err(err) => eprintln!("automatic updates are unavailable: {err}"),
        }
    }

    pub fn check(cx: &mut App) -> bool {
        let Some(updater) = cx.try_global::<Updater>() else { return false };
        let _ = updater.0.check_for_updates();
        true
    }
}

#[cfg(not(feature = "sparkle"))]
mod sparkle {
    use gpui::App;

    pub fn start(_cx: &mut App) {}

    pub fn check(_cx: &mut App) -> bool {
        false
    }
}

pub fn start(cx: &mut App) {
    sparkle::start(cx);
}

pub fn check_for_updates(cx: &mut App) {
    if !sparkle::check(cx) {
        cx.open_url(super::RELEASES_URL);
    }
}
