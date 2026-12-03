//! Updates, as every Remedy app does them: a check 20 seconds after start and every four hours
//! (sooner again after failures, backing off). A newer release is only offered: nothing is
//! downloaded or installed until the person presses Update. That one press downloads, verifies,
//! runs Setup silently and Setup reopens the new app. Pressed while a lesson, the microphone, a
//! preview, a sound or a song import is under way, it says so and installs as soon as that ends
//! (Cancel drops it).
//!
//! What is trusted: a download signed with VoiceRemedy's update key (`pack/update.pub`, built
//! in). A build without that file offers no updates at all and says so.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

#[cfg(not(target_os = "android"))]
use remedy_ui::update::Apply;
use remedy_ui::update::{self as up, BannerText, Feed, Release, UpdateConfig, UpdateState};
use remedy_ui::reactive::{Effect, Signal, untrack};
use remedy_ui::{El, Ui};

use crate::i18n::Tr;
use crate::session::Session;

/// The public half of the update key, when this build has one.
pub const PUBLIC_KEY: Option<&str> = option_env!("VOICEREMEDY_UPDATE_KEY");
/// The newest release's list of downloads.
pub const FEED: &str = "https://github.com/AhmiDarrow/VoiceRemedy/releases/latest/download/latest.json";
pub const RELEASES: &str = "https://github.com/AhmiDarrow/VoiceRemedy/releases";
const NAME: &str = "VoiceRemedy";
const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const FIRST_CHECK: Duration = Duration::from_secs(20);
pub const EVERY: Duration = Duration::from_secs(4 * 3600);
/// Setup runs with no window, closes the app if it is still open, and reopens it.
#[cfg(windows)]
pub const INSTALLER_ARGS: [&str; 6] =
    ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS", "/FORCECLOSEAPPLICATIONS", "/CURRENTUSER"];

/// What the updater holds for one window.
pub struct Updates {
    pub state: Signal<UpdateState>,
    release: RefCell<Option<Release>>,
    downloaded: RefCell<Option<PathBuf>>,
    failures: Cell<u32>,
    check_mode: Cell<Option<CheckMode>>,
    /// `--install-update`: press Update once the check finds the release.
    asked: Cell<bool>,
    /// Tests: another feed and key in place of the built-in ones.
    pub custom: RefCell<Option<UpdateConfig>>,
    /// Tests: what runs a verified download in place of Setup (or Android's installer).
    pub installer: RefCell<Option<Installer>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CheckMode {
    Quiet,
    Visible,
    IgnoreResult,
}

/// Runs a verified download in place of the real install (tests).
pub type Installer = Rc<dyn Fn(&Path) -> Result<(), String>>;

impl Updates {
    pub fn new() -> Updates {
        Updates {
            state: Signal::new(UpdateState::Idle),
            release: RefCell::default(),
            downloaded: RefCell::default(),
            failures: Cell::new(0),
            check_mode: Cell::new(None),
            asked: Cell::new(false),
            custom: RefCell::default(),
            installer: RefCell::default(),
        }
    }
}

impl Default for Updates {
    fn default() -> Self {
        Updates::new()
    }
}

/// Another place to ask, for the release tests: a download from there must still be signed
/// with the update key.
fn feed() -> String {
    // On Android an app has no environment of its own; a launch extra says the same
    // (`adb shell am start ... --es VOICEREMEDY_UPDATE_FEED <url>`).
    #[cfg(target_os = "android")]
    let asked = remedy_ui::android::launch_extra("VOICEREMEDY_UPDATE_FEED");
    #[cfg(not(target_os = "android"))]
    let asked = std::env::var("VOICEREMEDY_UPDATE_FEED").ok();
    asked.filter(|f| !f.trim().is_empty()).unwrap_or_else(|| FEED.into())
}

/// `VOICEREMEDY_NO_UPDATE=1` turns the automatic checks off.
fn checks_off() -> bool {
    std::env::var("VOICEREMEDY_NO_UPDATE")
        .is_ok_and(|v| matches!(v.trim().to_lowercase().as_str(), "1" | "true" | "yes" | "on"))
}

/// The updater's settings, or none in a build without the update key.
pub fn config() -> Option<UpdateConfig> {
    config_with(PUBLIC_KEY?)
}

pub fn config_with(key: &str) -> Option<UpdateConfig> {
    Some(UpdateConfig::new(VERSION, Feed::Json(feed()), key))
}

/// The wait before the next automatic check after `failures` failed ones in a row.
pub fn next_check(failures: u32) -> Duration {
    if failures == 0 {
        return EVERY;
    }
    Duration::from_secs(15 * 60).saturating_mul(1u32 << (failures - 1).min(16)).min(EVERY)
}

/// Starts the automatic checks, and installs an update the person asked for as soon as nothing
/// would be cut off. Does nothing in a build without the update key.
pub fn start(x: &Rc<Session>) {
    if PUBLIC_KEY.is_none() {
        return;
    }
    let weak = Rc::downgrade(x);
    Effect::new(move || {
        let Some(x) = weak.upgrade() else { return };
        if x.safe_to_restart() && matches!(x.updates.state.get(), UpdateState::Ready) {
            untrack(|| install_when_safe(&x));
        }
    });
    // `--install-update` (the release tests) checks at once and presses Update itself.
    if std::env::args().any(|a| a == "--install-update") {
        x.updates.asked.set(true);
        check(x, true);
    }
    schedule(x, FIRST_CHECK);
}

fn schedule(x: &Rc<Session>, after: Duration) {
    let weak = Rc::downgrade(x);
    x.app.after(after, move || {
        let Some(x) = weak.upgrade() else { return };
        if checks_off() { schedule(&x, EVERY) } else { check(&x, false) }
    });
}

fn busy(x: &Session) -> bool {
    matches!(
        untrack(|| x.updates.state.get()),
        UpdateState::Checking | UpdateState::Downloading(_) | UpdateState::Ready
    )
}

/// About's button: the answer is always shown.
pub fn check_now(x: &Rc<Session>) {
    check(x, true);
}

/// The session's updater settings: a test's own, else the built-in ones.
fn config_of(x: &Session) -> Option<UpdateConfig> {
    x.updates.custom.borrow().clone().or_else(config)
}

fn check(x: &Rc<Session>, by_hand: bool) {
    let Some(config) = config_of(x) else { return };
    if busy(x) {
        if !by_hand {
            schedule(x, EVERY);
        }
        return;
    }
    let mode = if by_hand { CheckMode::Visible } else { CheckMode::Quiet };
    if let Some(check) = x.updates.check_mode.get() {
        if by_hand && check == CheckMode::Quiet {
            x.updates.check_mode.set(Some(CheckMode::Visible));
            x.updates.state.set(UpdateState::Checking);
        } else if !by_hand {
            schedule(x, EVERY);
        }
        return;
    }
    x.updates.check_mode.set(Some(mode));
    // An automatic check says nothing until it finds something.
    if by_hand {
        x.updates.state.set(UpdateState::Checking);
    }
    let done = x.clone();
    x.app.background(
        move || up::check(&config),
        move |found| {
            let x = done;
            let mode = x.updates.check_mode.take();
            if mode == Some(CheckMode::IgnoreResult) {
                if !by_hand {
                    schedule(&x, EVERY);
                }
                return;
            }
            let visible = mode == Some(CheckMode::Visible);
            let failures = match found {
                Ok(Some(release)) => {
                    *x.updates.release.borrow_mut() = Some(release.clone());
                    x.updates.state.set(UpdateState::Available(release));
                    if x.updates.asked.replace(false) {
                        update_now(&x);
                    }
                    0
                }
                Ok(None) => {
                    x.updates.state.set(if visible { UpdateState::UpToDate } else { UpdateState::Idle });
                    if visible {
                        dismiss_later(&x);
                    }
                    0
                }
                Err(e) => {
                    x.updates.state.set(if visible {
                        UpdateState::Failed(e.to_string())
                    } else {
                        UpdateState::Idle
                    });
                    x.updates.failures.get() + 1
                }
            };
            x.updates.failures.set(failures);
            if !by_hand {
                schedule(&x, next_check(failures));
            }
        },
    );
}

fn dismiss_later(x: &Rc<Session>) {
    let weak = Rc::downgrade(x);
    x.app.after(Duration::from_secs(6), move || {
        let Some(x) = weak.upgrade() else { return };
        if matches!(untrack(|| x.updates.state.get()), UpdateState::UpToDate) {
            x.updates.state.set(UpdateState::Idle);
        }
    });
}

#[cfg(not(target_os = "android"))]
fn download_folder() -> Option<PathBuf> {
    Some(std::env::temp_dir().join(format!("{NAME}-update")))
}

/// The app's cache: Android has no shared temporary folder an app may write.
#[cfg(target_os = "android")]
fn cache_folder() -> Option<PathBuf> {
    Some(remedy_ui::android::data_dir()?.parent()?.join("cache"))
}

#[cfg(target_os = "android")]
fn download_folder() -> Option<PathBuf> {
    Some(cache_folder()?.join(format!("{NAME}-update")))
}

/// The Update button (and Try again): downloads, verifies and installs the release found, and
/// Setup reopens the app. Over work in progress it waits for the work to end.
pub fn update_now(x: &Rc<Session>) {
    match untrack(|| x.updates.state.get()) {
        UpdateState::Available(_) | UpdateState::Failed(_) => download(x),
        UpdateState::Ready => install_when_safe(x),
        _ => {}
    }
}

/// Cancel while an update waits for work to end: nothing is installed, Update is offered again.
pub fn cancel(x: &Rc<Session>) {
    if !matches!(untrack(|| x.updates.state.get()), UpdateState::Ready) {
        return;
    }
    x.updates.downloaded.borrow_mut().take();
    if let Some(release) = x.updates.release.borrow().clone() {
        x.updates.state.set(UpdateState::Available(release));
    }
}

/// Whether Update (or Try again) has something to fetch.
pub fn can_update(x: &Session, state: &UpdateState) -> bool {
    match state {
        UpdateState::Available(_) => true,
        UpdateState::Failed(_) => x.updates.release.borrow().is_some(),
        _ => false,
    }
}

/// Downloads and verifies the release found; it installs once nothing would be cut off.
fn download(x: &Rc<Session>) {
    let (Some(release), Some(config)) = (x.updates.release.borrow().clone(), config_of(x)) else { return };
    if x.updates.check_mode.get().is_some() {
        x.updates.check_mode.set(Some(CheckMode::IgnoreResult));
    }
    x.updates.state.set(UpdateState::Downloading(None));
    let state = x.updates.state;
    let waker = remedy_ui::reactive::waker().ok();
    let Some(folder) = download_folder() else { return fail(x, "there is nowhere to download to") };
    let done = x.clone();
    x.app.background(
        move || {
            up::download(&config, &release, &folder, |got, total| {
                if let (Some(waker), Some(total)) = (&waker, total.filter(|t| *t > 0)) {
                    let fraction = (got as f64 / total as f64) as f32;
                    let _ = waker.post(move || {
                        // Only while still downloading: a late report must not undo the end.
                        if matches!(state.get_untracked(), Ok(UpdateState::Downloading(_))) {
                            let _ = state.try_set(UpdateState::Downloading(Some(fraction)));
                        }
                    });
                }
            })
        },
        move |file| match file {
            Ok(file) => {
                *done.updates.downloaded.borrow_mut() = Some(file);
                done.updates.state.set(UpdateState::Ready);
                install_when_safe(&done);
            }
            Err(e) => fail(&done, &e.to_string()),
        },
    );
}

/// Installs a downloaded update unless a lesson, the microphone, a preview, a sound or a song
/// import would be cut off; `start`'s watch calls it again when they end.
pub fn install_when_safe(x: &Rc<Session>) {
    if !matches!(untrack(|| x.updates.state.get()), UpdateState::Ready) || !untrack(|| x.safe_to_restart()) {
        return;
    }
    let (Some(file), Some(release)) = (x.updates.downloaded.borrow_mut().take(), x.updates.release.borrow().clone())
    else {
        return;
    };
    let hook = x.updates.installer.borrow().clone();
    match hook {
        Some(run) => {
            if let Err(e) = run(&file) {
                fail(x, &e);
            }
        }
        None => install(x, &file, &release),
    }
}

#[cfg(not(target_os = "android"))]
fn install(x: &Rc<Session>, file: &Path, _release: &Release) {
    #[cfg(windows)]
    let how = Apply::RunInstaller(INSTALLER_ARGS.iter().map(|a| (*a).to_owned()).collect());
    // Elsewhere the new program takes this one's place and starts as this one exits.
    #[cfg(not(windows))]
    let how = Apply::ReplaceExecutable;
    match up::apply(file, &how) {
        Ok(()) => x.app.quit(),
        Err(e) => fail(x, &e.to_string()),
    }
}

/// Hands a verified APK to Android's installer, which asks the person to confirm. The APK
/// goes where RemedyUI's file provider serves it from.
#[cfg(target_os = "android")]
fn offer_apk(file: &Path) -> Result<remedy_ui::android::ApkInstall, String> {
    // A request number of the updater's own, apart from the ones sharing counts up from.
    const REQUEST: &str = "1000001";
    let name = "VoiceRemedy.apk";
    let folder = cache_folder().ok_or("there is no cache folder")?.join("remedy-share").join(REQUEST).join("0");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    std::fs::copy(file, folder.join(name)).map_err(|e| e.to_string())?;
    remedy_ui::android::install_apk(REQUEST, 0, "application/vnd.android.package-archive", name)
}

/// Android installs nothing without the person's yes, and ends the app itself once they give it.
#[cfg(target_os = "android")]
fn install(x: &Rc<Session>, file: &Path, release: &Release) {
    match offer_apk(file) {
        // If the install is refused instead, nothing tells the app, so the offer stays up.
        Ok(remedy_ui::android::ApkInstall::Started) => x.updates.state.set(UpdateState::Available(release.clone())),
        Ok(remedy_ui::android::ApkInstall::NeedPermission) => {
            x.updates.state.set(UpdateState::Available(release.clone()));
            x.s.error.set(Tr(x.s.locale).t("update.allowInstalls"));
        }
        Err(e) => fail(x, &e),
    }
}

/// Says what went wrong, and opens the download page so the update can be done by hand.
fn fail(x: &Rc<Session>, detail: &str) {
    x.updates.state.set(UpdateState::Failed(detail.to_owned()));
    if x.updates.custom.borrow().is_none() {
        x.app.open_url(RELEASES, |_| {});
    }
}

/// The strip at the top of the page: what an update is doing. Empty while idle.
pub fn banner(ui: &Ui, x: &Rc<Session>, tr: Tr) -> El {
    let mut words = BannerText::localized("en");
    words.checking = tr.t("update.checking");
    words.up_to_date = tr.t("update.upToDate");
    words.available = tr.t("update.available");
    words.downloading = tr.t("update.downloading");
    words.ready = tr.t("update.ready");
    words.install = tr.t("update.install");
    // Setup reopens the app, so the button beside "ready" (shown only while it waits for work
    // to end) cancels instead.
    words.restart = Some(tr.t("update.cancel"));
    words.progress = tr.t("update.progress");
    words.failure = Rc::new(move |detail: &str| tr.fill("update.failed", &[("detail", detail)]));
    let weak = Rc::downgrade(x);
    let again = weak.clone();
    up::update_banner_with(
        ui,
        x.updates.state,
        &words,
        move || {
            if let Some(x) = weak.upgrade() {
                update_now(&x);
            }
        },
        move || {
            if let Some(x) = again.upgrade() {
                cancel(&x);
            }
        },
    )
}

/// One line for About.
pub fn describe(state: &UpdateState, tr: Tr) -> String {
    if PUBLIC_KEY.is_none() {
        return tr.t("update.unavailable");
    }
    describe_state(state, tr)
}

pub fn describe_state(state: &UpdateState, tr: Tr) -> String {
    match state {
        UpdateState::Checking => tr.t("update.checking"),
        UpdateState::UpToDate => tr.t("update.upToDate"),
        UpdateState::Available(r) => tr.fill("update.available", &[("version", r.version.trim_start_matches('v'))]),
        UpdateState::Downloading(Some(f)) => {
            tr.fill("update.downloadingPercent", &[("percent", &tr.percent(f64::from(*f) * 100.0))])
        }
        UpdateState::Downloading(None) => tr.t("update.downloading"),
        UpdateState::Ready => tr.t("update.ready"),
        UpdateState::Failed(why) => tr.fill("update.failed", &[("detail", why)]),
        _ => String::new(),
    }
}
