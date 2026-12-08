//! VoiceRemedy: an offline singing coach with a spoken guide.

pub mod audio;
pub mod coaching;
pub mod data;
pub mod i18n;
pub mod importer;
pub mod legacy;
#[cfg(not(target_os = "android"))]
pub mod living;
pub mod look;
pub mod pitch;
pub mod session;
pub mod song;
pub mod store;
pub mod update;
pub mod view;

use std::rc::Rc;

use remedy_ui::reactive::Effect;
use remedy_ui::{App, AppConfig, Ui, WindowSpec};

use audio::Host;
use session::Session;
use store::Store;

pub fn config() -> AppConfig {
    AppConfig::new("VoiceRemedy")
        .app_id("com.ahmidarrow.voiceremedy")
        .theme(look::theme(""), look::sheet)
        .single_instance()
}

/// Opens the coach with the platform's sound.
pub fn app(app: &App) {
    if let Some(data) = app.data_dir() {
        let profiles = legacy::profiles(&data);
        legacy::import(&Store(Some(data)), &profiles);
    }
    open(app, remedy_ui::playback::platform_host().ok(), |x| update::start(&x));
}

/// Opens the coach on `host` (tests give their own), handing the session to `ready`.
pub fn open(app: &App, host: Option<Host>, ready: impl FnOnce(Rc<Session>) + 'static) {
    let spec = WindowSpec::new("VoiceRemedy · Your singing studio")
        .size(900.0, 880.0)
        .min_size(360.0, 560.0)
        .persist_geometry("main");
    let app_handle = app.clone();
    app.open(spec, move |ui: &Ui, _window| {
        let store = Store(app_handle.data_dir());
        let prefs = store.preferences();
        let locale = prefs
            .locale
            .as_deref()
            .and_then(i18n::index_of)
            .unwrap_or_else(|| i18n::detect(&app_handle.preferred_locales()));
        let x = Session::new(app_handle.clone(), ui.clone(), store, host, locale, &prefs);
        let me = x.clone();
        app_handle.on_leave(move |_| me.leave());
        // Behind everything, so it is added first.
        #[cfg(not(target_os = "android"))]
        living::add(ui, &x);
        ui.root().child(view::root(ui, x.clone()));
        let me = x.clone();
        let root = ui.root();
        root.clone().bind(move || me.save_preferences());
        let (handle, s) = (app_handle.clone(), x.s);
        Effect::new(move || handle.set_locale(Some(i18n::LOCALES[s.locale.get()].0.to_owned())));
        let handle = app_handle.clone();
        Effect::new(move || s.font.with(|f| handle.set_theme(look::theme(f))));
        ready(x);
    });
}

#[cfg(target_os = "android")]
fn android_start() {
    if let Err(e) = remedy_ui::run(config(), app) {
        remedy_ui::android::log(&format!("VoiceRemedy: {e}"));
    }
}

#[cfg(target_os = "android")]
remedy_ui::android::main!(android_start);
