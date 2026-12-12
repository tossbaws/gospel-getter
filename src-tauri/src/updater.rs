//! Updates: checking GitHub Releases for a newer version and, for release
//! installers, installing it after the reader agrees.
//!
//! The manifest is a static `latest.json` attached to each release (see
//! `tools/release/make_latest_json.py`), read through `tauri-plugin-updater`
//! from the endpoint in `tauri.conf.json`. Every download is checked against
//! the public key there, and with `requireSignedVersion` the signature must
//! also name the version the manifest announces.
//!
//! Whether a build may install updates itself is decided when it's built:
//! dist.yml sets `GOSPEL_GETTER_SELF_UPDATE=1` for the release installers.
//! At run time the bundler's marker says which installer this copy came
//! from: AppImage, .deb, NSIS or MSI. The plugin then picks the manifest
//! entry for exactly that installer (`linux-x86_64-deb`, ...). Any other
//! build (packaging/install.sh, the AUR recipe, `cargo build`) only says
//! that a new version exists and links to the releases page.
//!
//! The webview gets no updater or process permission (and there's no opener
//! plugin to grant): it calls the commands here, and only two of them open
//! a URL: `open_download_page`, always [`RELEASES_PAGE`], and
//! `open_release_notes`, always this version's page
//! ([`release_notes_page`]). Neither takes a URL from the page.
//!
//! Go back (About): each release also carries `previous.json`
//! (`tools/release/make_previous_json.py`), latest.json's shape plus
//! `schemaVersion`, naming the release kept before it and that release's
//! own signed installers. This build reads its own release's copy, at
//! [`previous_manifest`] of its own version (never a URL from the page),
//! with the same key and `requireSignedVersion`, and the only version it
//! takes from it is a lower, final one ([`is_valid_previous`], the
//! comparator of that one updater; the check for updates keeps
//! [`is_offered`]). It offers it only to a release installer, and only if
//! that release can use the database as it is now
//! (`migrate::older_app_can_use`); otherwise About says why. Going back
//! saves a whole backup beside the database first
//! (`save_backup_before_going_back`), and installs nothing until one is
//! saved for that version (`install_previous_version`). Both steps name
//! the version the reader confirmed, and refuse if it isn't the one
//! offered.

use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, Runtime, State};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

use crate::commands::AppState;
use crate::release_notes;

#[cfg(feature = "gui-test-updater")]
pub mod test_hook;

/// Where a build that can't update itself sends the reader.
pub const RELEASES_PAGE: &str = "https://github.com/tossbaws/gospel-getter/releases/latest";

/// Every release's page is this, then its version (`v2.6.0`'s for 2.6.0).
/// About's Release notes link builds the same URL in the page, to show it.
pub const RELEASE_NOTES_PREFIX: &str = "https://github.com/tossbaws/gospel-getter/releases/tag/v";

/// Every release's `previous.json` is under this, then its version (see
/// [`previous_manifest`]).
pub const PREVIOUS_PREFIX: &str = "https://github.com/tossbaws/gospel-getter/releases/download/v";

/// Where the release of `version` keeps its `previous.json`: its own
/// assets, so each release names the one kept before it.
#[must_use]
pub fn previous_manifest(version: &str) -> String {
    format!("{PREVIOUS_PREFIX}{version}/previous.json")
}

/// The release page for `version`: its notes and downloads.
#[must_use]
pub fn release_notes_page(version: &str) -> String {
    format!("{RELEASE_NOTES_PREFIX}{version}")
}

/// Set (to "1") at compile time by dist.yml, for the release installers only.
const SELF_UPDATE_MARKER: Option<&str> = option_env!("GOSPEL_GETTER_SELF_UPDATE");

/// The kind of package this copy of the app was installed from, as the
/// Tauri bundler marked it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bundle {
    AppImage,
    Deb,
    Rpm,
    Msi,
    Nsis,
    MacApp,
}

/// What an available update can offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateMode {
    /// A release installer: download, verify and install in place.
    SelfUpdate,
    /// Any other build: say a new version exists and link to it.
    LinkOnly,
}

/// Only the four kinds of installer dist.yml builds, signs and lists in
/// `latest.json`, from a build dist.yml made, update themselves.
pub fn update_mode(marker: Option<&str>, bundle: Option<Bundle>) -> UpdateMode {
    match (marker, bundle) {
        (Some("1"), Some(Bundle::AppImage | Bundle::Deb | Bundle::Msi | Bundle::Nsis)) => {
            UpdateMode::SelfUpdate
        }
        _ => UpdateMode::LinkOnly,
    }
}

/// The manifest entry a link-only build reads the new version from. It
/// never downloads anything, so any entry for its OS will do; asking for
/// one by name keeps the plugin from looking for this build's own bundle
/// type, which a link-only build usually doesn't have.
pub fn link_only_target(os: &str) -> Option<&'static str> {
    match os {
        "linux" => Some("linux-x86_64-appimage"),
        "windows" => Some("windows-x86_64-nsis"),
        _ => None,
    }
}

/// Whether to offer `remote` to a reader running `current`: only a newer,
/// final release. Pre-releases are never offered (there's no beta track),
/// and never an older or equal version. Build metadata (`+...`) doesn't
/// count, as SemVer says.
pub fn is_offered(current: &semver::Version, remote: &semver::Version) -> bool {
    remote.pre.is_empty() && remote.cmp_precedence(current).is_gt()
}

/// Whether Go back may install `remote` over `current`, from this
/// release's `previous.json`: only a lower, final release (never a
/// pre-release, nor this version or a newer one). The signature must also
/// be this app's key's and name `remote` (`requireSignedVersion`), which
/// the download checks.
pub fn is_valid_previous(current: &semver::Version, remote: &semver::Version) -> bool {
    remote.pre.is_empty() && remote.cmp_precedence(current).is_lt()
}

/// An available update, for the banner and About.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    /// The release notes, as plain text (the banner's What's new).
    pub notes: Option<String>,
    /// The same notes read as blocks of text (About shows them).
    pub note_blocks: Vec<release_notes::Block>,
    /// When it was published, as `YYYY-MM-DD`.
    pub date: Option<String>,
    /// Whether this build can install it (otherwise it links to it).
    pub can_self_update: bool,
}

impl UpdateInfo {
    /// `version`, with its notes (none if they're blank) also as blocks.
    pub fn new(
        version: String,
        notes: Option<String>,
        date: Option<String>,
        can_self_update: bool,
    ) -> Self {
        let notes = notes.filter(|n| !n.trim().is_empty());
        let note_blocks = notes
            .as_deref()
            .map(release_notes::blocks)
            .unwrap_or_default();
        Self {
            version,
            notes,
            note_blocks,
            date,
            can_self_update,
        }
    }
}

// Shared with the page, which reads them whole (see shared/wire.rs).
pub use crate::wire::{BackupSaved, DownloadEvent, PreviousInfo};

/// The messages the reader sees. The frontend tests use these too, through
/// the test bridge, so the wording is checked in one place.
pub mod messages {
    pub const OFFLINE: &str = "Couldn\u{2019}t reach GitHub to check for updates. Check your internet connection and try again.";
    pub const NO_RELEASE_INFO: &str =
        "Couldn\u{2019}t get the latest version from GitHub. Try again later.";
    pub const NOT_FOR_THIS_INSTALL: &str =
        "The latest version isn\u{2019}t available for this kind of installation yet.";
    pub const CHECK_FAILED: &str = "Couldn\u{2019}t check for updates.";
    pub const DOWNLOAD_FAILED: &str =
        "The update couldn\u{2019}t be downloaded. Check your internet connection and try again.";
    pub const NOT_VERIFIED: &str = "The update couldn\u{2019}t be verified as a genuine Gospel Getter release, so it wasn\u{2019}t installed.";
    pub const PACKAGE_NOT_INSTALLED: &str = "The update wasn\u{2019}t installed: installing it needs your password, and it wasn\u{2019}t given or wasn\u{2019}t accepted, or the package couldn\u{2019}t be installed. Nothing was changed.";
    pub const INSTALL_FAILED: &str = "The update couldn\u{2019}t be installed.";
    pub const INSTALLER_DIDNT_START: &str = "The update didn\u{2019}t start: its installer couldn\u{2019}t be opened. Nothing was changed, and Gospel Getter is still open. Try again, or download the new version from the releases page.";
    pub const NOTHING_TO_INSTALL: &str =
        "There\u{2019}s no update to install. Check for updates first.";
    pub const LINK_ONLY: &str = "This copy of Gospel Getter can\u{2019}t update itself. Download the new version from the releases page.";
    pub const OPEN_FAILED: &str = "Couldn\u{2019}t open the releases page in your browser.";
    pub const NOTES_OPEN_FAILED: &str = "Couldn\u{2019}t open the release notes in your browser.";
    pub const NOTHING_TO_GO_BACK_TO: &str =
        "There\u{2019}s no earlier version to go back to. Check for updates first.";
    pub const BACKUP_FAILED: &str = "Your notes, bookmarks, highlights and settings couldn\u{2019}t be backed up, so Gospel Getter didn\u{2019}t go back. Nothing was changed.";
    pub const NOT_BACKED_UP: &str =
        "Gospel Getter goes back only once it has saved a backup. Nothing was changed.";
    pub const GO_BACK_CHANGED: &str = "The version to go back to has changed. Check for updates, then try again. Nothing was changed.";
}

/// How long a check for updates may take: one that hasn't answered by then
/// is given up on, with [`messages::OFFLINE`] (as if GitHub couldn't be
/// reached), and its answer, if it ever comes, is dropped with it. The
/// download isn't limited: a slow one is still going somewhere.
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(20);

/// `check`, given up on after `limit` with [`messages::OFFLINE`].
pub async fn within_check_time<T>(
    limit: Duration,
    check: impl Future<Output = Result<T, String>>,
) -> Result<T, String> {
    match tokio::time::timeout(limit, check).await {
        Ok(answer) => answer,
        Err(_) => {
            tracing::warn!("The check for updates didn't answer within {limit:?}");
            Err(messages::OFFLINE.to_string())
        }
    }
}

/// What went wrong, in the terms the reader needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// No connection to GitHub, or it timed out.
    Offline,
    /// GitHub answered, but not with a usable manifest (none published
    /// yet, a server error, or malformed JSON).
    NoReleaseInfo,
    /// The manifest has no entry for this installer.
    NotForThisInstall,
    /// The download's signature or signed version didn't check out.
    NotVerified,
    /// The .deb wasn't installed: its password prompt was cancelled or
    /// failed, or the package manager couldn't install it. The updater
    /// can't tell these apart: it tries pkexec, then a zenity or kdialog
    /// password prompt, then sudo, and when none installs it says only
    /// `PackageInstallFailed` (tauri-plugin-updater 2.13.2,
    /// `try_install_with_privileges`). Either way nothing was changed: the
    /// .deb has no install scripts, and dpkg undoes an install that fails
    /// part-way.
    PackageNotInstalled,
    /// Windows: the installer didn't start (`ShellExecuteW` refused it,
    /// after the app had got ready for it). The app carries on as it was.
    InstallerDidntStart,
    Other,
}

/// What the reader is told when checking fails.
pub fn check_message(problem: Problem) -> &'static str {
    match problem {
        Problem::Offline => messages::OFFLINE,
        Problem::NoReleaseInfo => messages::NO_RELEASE_INFO,
        Problem::NotForThisInstall => messages::NOT_FOR_THIS_INSTALL,
        _ => messages::CHECK_FAILED,
    }
}

/// What the reader is told when downloading or installing fails.
pub fn install_message(problem: Problem) -> &'static str {
    match problem {
        Problem::Offline => messages::DOWNLOAD_FAILED,
        Problem::NotVerified => messages::NOT_VERIFIED,
        Problem::PackageNotInstalled => messages::PACKAGE_NOT_INSTALLED,
        Problem::InstallerDidntStart => messages::INSTALLER_DIDNT_START,
        _ => messages::INSTALL_FAILED,
    }
}

/// `error` and each error under it (its `source()`, and theirs), apart by
/// ": ", as `{:#}` shows an `anyhow` error: for the log, where an updater
/// error's own words ("error sending request") leave out why. A cause
/// whose words the line already ends with isn't repeated.
pub fn with_causes(error: &dyn std::error::Error) -> String {
    let mut line = error.to_string();
    let mut cause = error.source();
    while let Some(e) = cause {
        let words = e.to_string();
        if !line.ends_with(&words) {
            line.push_str(": ");
            line.push_str(&words);
        }
        cause = e.source();
    }
    line
}

/// The update the last check found, for `install_update`, and the release
/// Go back offers, for `install_previous_version`.
#[derive(Default)]
pub struct PendingUpdate {
    update: Mutex<Option<Update>>,
    go_back: Mutex<GoBack>,
    /// The last ticket a check for Go back's release took
    /// ([`PendingUpdate::previous_ticket`]).
    go_back_tickets: AtomicU64,
    /// Set by the Windows hook ([`installer_hook`]) right before the
    /// installer is started: an install that returns once it's set
    /// didn't start the installer.
    installer_starting: Arc<AtomicBool>,
}

/// The release Go back offers: its version, the updater's update for it
/// (none under the frontend tests' bridge), and whether a backup has been
/// saved before going back to it.
struct Previous {
    version: String,
    update: Option<Update>,
    backed_up: bool,
}

/// The release Go back offers, and the ticket of the check whose answer
/// it is.
#[derive(Default)]
struct GoBack {
    previous: Option<Previous>,
    answered: u64,
}

impl GoBack {
    /// The release offered, if it's `version`, the one the reader
    /// confirmed: the page's version only names the offer, and never
    /// chooses what's downloaded.
    fn offered(&mut self, version: &str) -> Result<&mut Previous, &'static str> {
        let previous = self
            .previous
            .as_mut()
            .ok_or(messages::NOTHING_TO_GO_BACK_TO)?;
        if previous.version != version {
            return Err(messages::GO_BACK_CHANGED);
        }
        Ok(previous)
    }
}

impl PendingUpdate {
    fn go_back(&self) -> std::sync::MutexGuard<'_, GoBack> {
        self.go_back.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A ticket for a check for Go back's release, taken as it starts: its
    /// answer is for [`PendingUpdate::offer_previous`].
    fn previous_ticket(&self) -> u64 {
        self.go_back_tickets.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// What the check that took `ticket` found. Checks overlap (the
    /// launch's and Check now's, or two Check nows), and one started
    /// earlier can answer last: its answer is dropped once a later one's
    /// has been taken, or Go back could lose its backup, or name a release
    /// the reader didn't confirm, between its two steps. The release
    /// already offered, offered again, keeps its backup.
    fn offer_previous(&self, ticket: u64, previous: Option<Previous>) {
        let mut go_back = self.go_back();
        if go_back.answered > ticket {
            tracing::debug!(
                "A check for Go back's release answered after a later one; its answer is dropped"
            );
            return;
        }
        go_back.answered = ticket;
        match (go_back.previous.as_mut(), previous) {
            (Some(offered), Some(again)) if offered.version == again.version => {
                if let Some(update) = again.update.filter(|u| u.version == offered.version) {
                    offered.update = Some(update);
                }
            }
            (_, previous) => go_back.previous = previous,
        }
    }

    /// Go back may save its backup for `version`: it's the release offered.
    fn may_back_up_for(&self, version: &str) -> Result<(), &'static str> {
        self.go_back().offered(version).map(|_| ())
    }

    /// A backup was saved before going back to `version`: refused, and
    /// nothing marked, if it isn't the release offered (any more).
    fn backed_up_for(&self, version: &str) -> Result<(), &'static str> {
        self.go_back().offered(version)?.backed_up = true;
        Ok(())
    }

    /// The release to go back to, `version`, once a backup was saved for
    /// it; refused if it isn't the release offered.
    fn previous_to_install(&self, version: &str) -> Result<Option<Update>, &'static str> {
        let mut go_back = self.go_back();
        let previous = go_back.offered(version)?;
        if !previous.backed_up {
            return Err(messages::NOT_BACKED_UP);
        }
        Ok(previous.update.clone())
    }
}

/// The bundle type the Tauri bundler marked this binary with.
fn current_bundle() -> Option<Bundle> {
    use tauri::utils::config::BundleType;
    Some(match tauri::utils::platform::bundle_type()? {
        BundleType::AppImage => Bundle::AppImage,
        BundleType::Deb => Bundle::Deb,
        BundleType::Rpm => Bundle::Rpm,
        BundleType::Msi => Bundle::Msi,
        BundleType::Nsis => Bundle::Nsis,
        BundleType::App | BundleType::Dmg => Bundle::MacApp,
    })
}

pub fn current_mode() -> UpdateMode {
    update_mode(SELF_UPDATE_MARKER, current_bundle())
}

/// Where this copy looks for updates and what it may do with one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub mode: UpdateMode,
    /// How long a check may take ([`CHECK_TIMEOUT`]).
    pub timeout: std::time::Duration,
    /// An endpoint and public key in place of `tauri.conf.json`'s, and
    /// whether an update may be installed: only a GUI-check test build
    /// (feature `gui-test-updater`, see `test_hook`) can have anything
    /// but `None`, `None` and `true`; every other build checks
    /// `tauri.conf.json`'s endpoint, verifies with its key, and
    /// installs.
    pub endpoint: Option<tauri::Url>,
    pub pubkey: Option<String>,
    pub installs: bool,
    /// Where `previous.json` is in place of [`previous_manifest`] of this
    /// version: only a GUI-check test build's can be anything but `None`.
    pub previous: Option<tauri::Url>,
}

/// This build's [`Settings`]: `tauri.conf.json`'s endpoint and key (the
/// updater plugin's own configuration), the build's mode, and
/// [`CHECK_TIMEOUT`].
pub fn settings() -> Result<Settings, String> {
    #[cfg(feature = "gui-test-updater")]
    if let Some(settings) = test_hook::settings()? {
        return Ok(settings);
    }
    Ok(Settings {
        mode: current_mode(),
        timeout: CHECK_TIMEOUT,
        endpoint: None,
        pubkey: None,
        installs: true,
        previous: None,
    })
}

/// Sort an updater error into what the reader needs to know.
pub fn classify(error: &Error) -> Problem {
    match error {
        Error::Reqwest(e) if e.is_connect() || e.is_timeout() => Problem::Offline,
        Error::Reqwest(e) if e.is_decode() || e.is_status() => Problem::NoReleaseInfo,
        Error::Reqwest(_) => Problem::Offline,
        Error::Network(_) | Error::ReleaseNotFound | Error::Serialization(_) => {
            Problem::NoReleaseInfo
        }
        Error::TargetNotFound(_) | Error::TargetsNotFound(_) => Problem::NotForThisInstall,
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => Problem::NotVerified,
        // A cancelled or failed password prompt is this too: the
        // updater never returns `AuthenticationFailed` from an install.
        Error::PackageInstallFailed => Problem::PackageNotInstalled,
        _ => Problem::Other,
    }
}

/// Close the database, so nothing is left half-written when the app
/// restarts once an update is installed. Blocks until it's closed: call
/// it from synchronous code off the runtime's workers (`spawn_blocking`).
/// The pool is closed from a thread of its own.
fn close_database<R: Runtime>(app: &AppHandle<R>) {
    let store = app.state::<AppState>().store.clone();
    let closed = std::thread::spawn(move || tauri::async_runtime::block_on(store.close())).join();
    if closed.is_err() {
        tracing::error!("Failed to close the database before updating");
    }
}

/// Fold the database's write-ahead log into its file
/// (`Store::checkpoint`), leaving every connection open, so the app
/// carries on as it was if it doesn't exit. Blocks until it's done: the
/// Windows hook calls it, where the install runs, off the runtime's
/// workers; it runs on a thread of its own, as [`close_database`] does.
fn checkpoint_database<R: Runtime>(app: &AppHandle<R>) {
    let store = app.state::<AppState>().store.clone();
    let done =
        std::thread::spawn(move || tauri::async_runtime::block_on(store.checkpoint())).join();
    match done {
        Ok(Ok(true)) => {}
        Ok(Ok(false)) => tracing::warn!(
            "Part of the database's write-ahead log was still being read before updating; \
             it's folded in the next time the database is opened"
        ),
        Ok(Err(e)) => {
            tracing::error!("Failed to checkpoint the database before updating: {e:#}")
        }
        Err(_) => tracing::error!("Failed to checkpoint the database before updating"),
    }
}

/// The Windows hook (the updater's `on_before_exit`): what runs right
/// before the installer is started. If it starts, the updater exits with
/// `process::exit` (tauri-plugin-updater 2.13.2, `install_inner`), so no
/// exit event comes and nothing else runs; if it doesn't, the install
/// returns its error and the app carries on. So this does only what's
/// harmless either way: it notes that the installer is starting
/// (`starting`), saves the window's size and place, as an ordinary exit
/// does, and folds the database's write-ahead log into its file. It
/// closes nothing and cleans nothing up: the database stays open and the
/// window shown. An exit without closing the database leaves it whole:
/// SQLite commits each write atomically, and the write-ahead log is
/// empty by then.
pub(crate) fn installer_hook<R: Runtime>(
    app: AppHandle<R>,
    starting: Arc<AtomicBool>,
) -> impl Fn() + Send + Sync + 'static {
    move || {
        starting.store(true, Ordering::SeqCst);
        save_window_state(&app);
        checkpoint_database(&app);
    }
}

/// Save the window's size and place, as on an ordinary exit (see
/// `window::state_plugin`).
fn save_window_state<R: Runtime>(app: &AppHandle<R>) {
    use tauri_plugin_window_state::AppHandleExt;
    if let Err(e) = app.save_window_state(crate::window::state_flags()) {
        tracing::warn!("Failed to save the window's size and position: {e}");
    }
}

/// What an updater looks for: the update (the endpoint `tauri.conf.json`
/// or the settings name, any newer final release) or Go back's release
/// (this version's `previous.json`, a lower final release).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Looking {
    Update,
    Previous,
}

fn updater<R: Runtime>(
    app: &AppHandle<R>,
    settings: &Settings,
    installer_starting: &Arc<AtomicBool>,
    looking: Looking,
) -> Result<tauri_plugin_updater::Updater, Error> {
    let mut builder = app.updater_builder();
    match looking {
        Looking::Update => {
            builder = builder
                .version_comparator(|current, release| is_offered(&current, &release.version));
            if let Some(endpoint) = &settings.endpoint {
                builder = builder.endpoints(vec![endpoint.clone()])?;
            }
        }
        // Its own updater, so the lower version it accepts is only ever
        // this one manifest's: the check for updates never sees this
        // comparator.
        Looking::Previous => {
            let endpoint = match &settings.previous {
                Some(endpoint) => endpoint.clone(),
                None => previous_manifest(crate::commands::app_version()).parse()?,
            };
            builder = builder
                .version_comparator(|current, release| {
                    is_valid_previous(&current, &release.version)
                })
                .endpoints(vec![endpoint])?;
        }
    }
    if let Some(pubkey) = &settings.pubkey {
        builder = builder.pubkey(pubkey.clone());
    }
    match settings.mode {
        UpdateMode::SelfUpdate => {
            // Windows only: runs right before the installer starts.
            builder =
                builder.on_before_exit(installer_hook(app.clone(), installer_starting.clone()));
        }
        UpdateMode::LinkOnly => {
            if let Some(target) = link_only_target(std::env::consts::OS) {
                builder = builder.target(target);
            }
        }
    }
    builder.build()
}

fn update_info(update: &Update, mode: UpdateMode) -> UpdateInfo {
    UpdateInfo::new(
        update.version.clone(),
        update.body.clone(),
        update
            .date
            .map(|d| format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day())),
        mode == UpdateMode::SelfUpdate,
    )
}

/// The latest release, if it's newer than this one. A check that takes
/// longer than the settings' limit ([`CHECK_TIMEOUT`]) is given up on,
/// as if GitHub couldn't be reached.
#[tauri::command]
pub async fn check_for_update<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    pending: State<'_, PendingUpdate>,
) -> Result<Option<UpdateInfo>, String> {
    if let Some(script) = state.bridge_script() {
        let check = script.check_for_update();
        return within_check_time(check.limit, async move {
            match check.answer {
                Some(answer) => answer.map_err(|problem| check_message(problem).to_string()),
                None => std::future::pending().await,
            }
        })
        .await;
    }
    let settings = settings()?;
    let mode = settings.mode;
    let found = within_check_time(settings.timeout, async {
        let found = match updater(
            &app,
            &settings,
            &pending.installer_starting,
            Looking::Update,
        ) {
            Ok(updater) => updater.check().await,
            Err(e) => Err(e),
        };
        found.map_err(|e| {
            tracing::error!("Failed to check for updates: {}", with_causes(&e));
            check_message(classify(&e)).to_string()
        })
    })
    .await?;
    let info = found.as_ref().map(|u| update_info(u, mode));
    *pending.update.lock().unwrap_or_else(|e| e.into_inner()) = found;
    Ok(info)
}

/// Download the update the last check found, verify it, install it and
/// restart. On Windows the installer takes over and relaunches the app;
/// elsewhere this restarts once it's installed. Either way it only
/// returns on failure.
#[tauri::command]
pub async fn install_update<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    pending: State<'_, PendingUpdate>,
    on_event: Channel<DownloadEvent>,
) -> Result<(), String> {
    if let Some(script) = state.bridge_script() {
        return scripted_install(script, &on_event).await;
    }
    let settings = settings()?;
    if settings.mode != UpdateMode::SelfUpdate {
        return Err(messages::LINK_ONLY.to_string());
    }
    let update = pending
        .update
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .ok_or_else(|| messages::NOTHING_TO_INSTALL.to_string())?;
    download_and_install(app, &settings, &pending, update, on_event).await
}

/// Installing as the frontend tests' bridge scripts it (`BridgeScript`):
/// its progress, then its problem, or a restart, after which it never
/// answers.
async fn scripted_install(
    script: &dyn crate::commands::BridgeScript,
    on_event: &Channel<DownloadEvent>,
) -> Result<(), String> {
    let install = script.install_update();
    for event in install.events {
        let _ = on_event.send(event);
    }
    if let Some(problem) = install.problem {
        return Err(install_message(problem).to_string());
    }
    script.restart();
    std::future::pending().await
}

/// Download `update`, verify it, install it and restart (Update now's, and
/// Go back's): it only returns on failure.
async fn download_and_install<R: Runtime>(
    app: AppHandle<R>,
    settings: &Settings,
    pending: &PendingUpdate,
    update: Update,
    on_event: Channel<DownloadEvent>,
) -> Result<(), String> {
    let mut started = false;
    let progress = on_event.clone();
    let bytes = update
        .download(
            move |chunk_length, content_length| {
                if !started {
                    started = true;
                    let _ = progress.send(DownloadEvent::Started { content_length });
                }
                let _ = progress.send(DownloadEvent::Progress {
                    chunk_length: chunk_length as u64,
                });
            },
            || {},
        )
        .await
        .map_err(|e| {
            tracing::error!(
                "Failed to download update {}: {}",
                update.version,
                with_causes(&e)
            );
            install_message(classify(&e)).to_string()
        })?;
    let _ = on_event.send(DownloadEvent::Finished);
    // A GUI-check test build stops here, downloaded and verified: it
    // never replaces itself. (No other build's settings say this.)
    if !settings.installs {
        return Err(not_installed(&update.version));
    }

    let installing = update.clone();
    run_install(&pending.installer_starting, &update.version, move || {
        installing.install(bytes)
    })
    .await?;
    tracing::info!("Installed update {}; restarting", update.version);
    let closing = app.clone();
    if let Err(e) = tokio::task::spawn_blocking(move || close_database(&closing)).await {
        tracing::error!("Failed to close the database before restarting: {e}");
    }
    app.restart();
}

/// What a build whose settings say it doesn't install says once the
/// update is downloaded and verified: only a GUI-check test build's can
/// (see `Settings::installs`).
fn not_installed(version: &str) -> String {
    tracing::info!("Downloaded and verified update {version}; a test build doesn't install it");
    #[cfg(feature = "gui-test-updater")]
    return test_hook::DOESNT_INSTALL.to_string();
    #[cfg(not(feature = "gui-test-updater"))]
    messages::INSTALL_FAILED.to_string()
}

/// The release this one's `previous.json` names, for About's Go back,
/// fetched quietly beside each check for updates: `None`, with no error,
/// if this build can't install it (it links to the releases page), if
/// there's no `previous.json` (an older release, offline, or a 404), or if
/// what it names isn't a lower final release signed with this app's key
/// for its version. If it can't use the database as it is now, it's
/// returned as such and not offered.
#[tauri::command]
pub async fn check_previous_version<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    pending: State<'_, PendingUpdate>,
) -> Result<Option<PreviousInfo>, String> {
    let ticket = pending.previous_ticket();
    if let Some(script) = state.bridge_script() {
        let found = script
            .check_previous()
            .filter(|_| script.update_mode() == UpdateMode::SelfUpdate);
        let info = match found {
            Some(found) => previous_info(&state, &found.version, Some(found.schema_version)).await,
            None => None,
        };
        pending.offer_previous(
            ticket,
            info.as_ref()
                .filter(|i| i.reads_this_data)
                .map(|i| Previous {
                    version: i.version.clone(),
                    update: None,
                    backed_up: false,
                }),
        );
        return Ok(info);
    }
    let Ok(settings) = settings() else {
        return Ok(None);
    };
    if settings.mode != UpdateMode::SelfUpdate {
        pending.offer_previous(ticket, None);
        return Ok(None);
    }
    let found = within_check_time(settings.timeout, async {
        let found = match updater(
            &app,
            &settings,
            &pending.installer_starting,
            Looking::Previous,
        ) {
            Ok(updater) => updater.check().await,
            Err(e) => Err(e),
        };
        found.map_err(|e| with_causes(&e))
    })
    .await;
    let update = match found {
        Ok(Some(update)) => update,
        Ok(None) => {
            tracing::warn!("This release's previous.json names no lower, final release");
            pending.offer_previous(ticket, None);
            return Ok(None);
        }
        Err(e) => {
            tracing::info!("No earlier release to go back to: {e}");
            pending.offer_previous(ticket, None);
            return Ok(None);
        }
    };
    let schema = update
        .raw_json
        .get("schemaVersion")
        .and_then(serde_json::Value::as_i64);
    let info = previous_info(&state, &update.version, schema).await;
    pending.offer_previous(
        ticket,
        info.as_ref()
            .filter(|i| i.reads_this_data)
            .map(|i| Previous {
                version: i.version.clone(),
                update: Some(update.clone()),
                backed_up: false,
            }),
    );
    Ok(info)
}

/// What About says of going back to `version`, whose `previous.json` says
/// its schema is `schema`: nothing if it isn't a lower final release than
/// this one, or if its schema isn't given or the database's can't be read
/// (nothing then says it's safe).
async fn previous_info(
    state: &AppState,
    version: &str,
    schema: Option<i64>,
) -> Option<PreviousInfo> {
    let current = semver::Version::parse(crate::commands::app_version()).ok()?;
    let remote = semver::Version::parse(version).ok()?;
    if !is_valid_previous(&current, &remote) {
        tracing::warn!("previous.json names {version}, which isn't a release before this one");
        return None;
    }
    let Some(schema) = schema else {
        tracing::warn!("previous.json for {version} gives no schemaVersion");
        return None;
    };
    let database = match state.store.schema_version().await {
        Ok(database) => database,
        Err(e) => {
            tracing::error!("Couldn't read the database's schema for Go back: {e:#}");
            return None;
        }
    };
    let reads_this_data = crate::db::migrate::older_app_can_use(schema, database);
    if !reads_this_data {
        tracing::info!(
            "Go back to {version} isn't offered: it's built for schema {schema}, and the \
             database is at {database}"
        );
    }
    Some(PreviousInfo {
        version: version.to_string(),
        reads_this_data,
    })
}

/// Go back's first step: save a whole backup of the reader's data (the
/// Export data… format, with the display `preferences` the page passes)
/// beside the database, under a name that says what it's for, never over
/// a file already there (`commands::save_backup_before`). Going back
/// installs nothing until this has succeeded for the release offered.
/// `version` is the one the reader confirmed: if another is offered by
/// now, nothing is saved.
#[tauri::command]
pub async fn save_backup_before_going_back(
    state: State<'_, AppState>,
    pending: State<'_, PendingUpdate>,
    preferences: crate::reader_data::Preferences,
    version: String,
) -> Result<BackupSaved, String> {
    pending.may_back_up_for(&version).map_err(|refused| {
        tracing::warn!("Go back to {version} refused before its backup: {refused}");
        refused.to_string()
    })?;
    let folder = match state.bridge_script().and_then(|s| s.backup_folder()) {
        Some(folder) => Ok(folder),
        None => state.store.database_file().await.and_then(|file| {
            file.parent()
                .map(std::path::Path::to_path_buf)
                .ok_or_else(|| anyhow::anyhow!("{} has no folder", file.display()))
        }),
    };
    let saved = match folder {
        Ok(folder) => {
            crate::commands::save_backup_before(&state, preferences, &folder, &version).await
        }
        Err(e) => Err(e),
    };
    let path = saved.map_err(|e| {
        tracing::error!("Failed to back up before going back to {version}: {e:#}");
        messages::BACKUP_FAILED.to_string()
    })?;
    tracing::info!(
        "Backed up before going back to {version}: {}",
        path.display()
    );
    // The offer can change while the backup is saved: this one is then for
    // a release that isn't offered, and Go back stops here.
    pending.backed_up_for(&version).map_err(|refused| {
        tracing::warn!("Go back to {version} refused after its backup: {refused}");
        refused.to_string()
    })?;
    Ok(BackupSaved {
        path: path.display().to_string(),
    })
}

/// Go back: download the release `previous.json` named, verify it with
/// this app's key and its version, install it and restart, exactly as
/// Update now does, with the same progress. Only `version`, the one the
/// reader confirmed, and only if it's still the release offered and a
/// backup was saved for it (`save_backup_before_going_back`); it only
/// returns on failure.
#[tauri::command]
pub async fn install_previous_version<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    pending: State<'_, PendingUpdate>,
    on_event: Channel<DownloadEvent>,
    version: String,
) -> Result<(), String> {
    let update = pending.previous_to_install(&version).map_err(|refused| {
        tracing::warn!("Go back to {version} refused: {refused}");
        refused.to_string()
    })?;
    if let Some(script) = state.bridge_script() {
        return scripted_install(script, &on_event).await;
    }
    let settings = settings()?;
    if settings.mode != UpdateMode::SelfUpdate {
        return Err(messages::LINK_ONLY.to_string());
    }
    let update = update.ok_or_else(|| messages::NOTHING_TO_GO_BACK_TO.to_string())?;
    tracing::info!("Going back to {version}");
    download_and_install(app, &settings, &pending, update, on_event).await
}

/// Run `install`, the updater's: on Windows it runs [`installer_hook`],
/// starts the installer and exits; elsewhere it can take minutes (a .deb
/// waits on pkexec's password prompt; an AppImage is copied), so it runs
/// off the runtime's workers. If it returns an error, what the reader is
/// told: once the hook has run (`installer_starting`), that the
/// installer didn't start, and the app carries on; before it, as for any
/// failure.
pub(crate) async fn run_install(
    installer_starting: &AtomicBool,
    version: &str,
    install: impl FnOnce() -> Result<(), Error> + Send + 'static,
) -> Result<(), String> {
    installer_starting.store(false, Ordering::SeqCst);
    let installed = tokio::task::spawn_blocking(install).await.map_err(|e| {
        tracing::error!("The install of update {version} stopped: {e}");
        install_message(Problem::Other).to_string()
    })?;
    installed.map_err(|e| {
        if installer_starting.load(Ordering::SeqCst) {
            tracing::error!(
                "The installer for update {version} didn't start, so the app carries on: {}",
                with_causes(&e)
            );
            install_message(Problem::InstallerDidntStart).to_string()
        } else {
            tracing::error!("Failed to install update {version}: {}", with_causes(&e));
            install_message(classify(&e)).to_string()
        }
    })
}

/// Open the releases page in the system browser (for builds that can't
/// update themselves).
#[tauri::command]
pub fn open_download_page(state: State<'_, AppState>) -> Result<(), String> {
    state.open_in_browser(RELEASES_PAGE).map_err(|e| {
        tracing::error!("Failed to open {RELEASES_PAGE}: {e}");
        messages::OPEN_FAILED.to_string()
    })
}

/// Open this version's release page in the system browser (About's
/// Release notes link). The version is the app's own, never the page's.
#[tauri::command]
pub fn open_release_notes(state: State<'_, AppState>) -> Result<(), String> {
    let url = release_notes_page(crate::commands::app_version());
    state.open_in_browser(&url).map_err(|e| {
        tracing::error!("Failed to open {url}: {e}");
        messages::NOTES_OPEN_FAILED.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An error with causes under it, as reqwest's are.
    #[derive(Debug)]
    struct Layer(&'static str, Option<Box<Layer>>);

    impl std::fmt::Display for Layer {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.0)
        }
    }

    impl std::error::Error for Layer {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            self.1.as_deref().map(|e| e as _)
        }
    }

    /// The log line for an updater error names every cause under it, each
    /// once.
    #[test]
    fn an_updater_error_is_logged_with_its_causes() {
        let error = Layer(
            "error sending request for url (https://example.invalid/latest.json)",
            Some(Box::new(Layer(
                "client error (Connect)",
                Some(Box::new(Layer("dns error: failed to lookup address", None))),
            ))),
        );
        assert_eq!(
            with_causes(&error),
            "error sending request for url (https://example.invalid/latest.json): client error \
             (Connect): dns error: failed to lookup address"
        );
        let alone = Layer("signature mismatch", None);
        assert_eq!(with_causes(&alone), "signature mismatch");
        // A cause the error's own words already end with isn't said twice.
        let repeated = Layer(
            "Network error: connection refused",
            Some(Box::new(Layer("connection refused", None))),
        );
        assert_eq!(with_causes(&repeated), "Network error: connection refused");
    }

    fn v(s: &str) -> semver::Version {
        semver::Version::parse(s).unwrap()
    }

    #[test]
    fn only_release_installers_update_themselves() {
        use Bundle::*;
        for bundle in [AppImage, Deb, Msi, Nsis] {
            assert_eq!(update_mode(Some("1"), Some(bundle)), UpdateMode::SelfUpdate);
            // install.sh's AppImage, the AUR's deb-style install, a local
            // `cargo tauri build`: no marker, so link-only.
            assert_eq!(update_mode(None, Some(bundle)), UpdateMode::LinkOnly);
        }
        // Not a bundle dist.yml signs, or no bundle at all (`cargo build`).
        for bundle in [Some(Rpm), Some(MacApp), None] {
            assert_eq!(update_mode(Some("1"), bundle), UpdateMode::LinkOnly);
        }
        // Only the exact marker.
        assert_eq!(update_mode(Some("0"), Some(AppImage)), UpdateMode::LinkOnly);
        assert_eq!(update_mode(Some(""), Some(Deb)), UpdateMode::LinkOnly);
    }

    #[test]
    fn link_only_builds_read_a_target_the_manifest_has() {
        assert_eq!(link_only_target("linux"), Some("linux-x86_64-appimage"));
        assert_eq!(link_only_target("windows"), Some("windows-x86_64-nsis"));
        assert_eq!(link_only_target("macos"), None);
    }

    #[test]
    fn only_newer_final_releases_are_offered() {
        assert!(is_offered(&v("2.5.0"), &v("2.6.0")));
        assert!(is_offered(&v("2.5.0"), &v("2.5.1")));
        assert!(is_offered(&v("2.5.0"), &v("3.0.0")));
        assert!(
            is_offered(&v("2.9.0"), &v("2.10.0")),
            "compared as numbers, not text"
        );
        assert!(!is_offered(&v("2.5.0"), &v("2.5.0")));
        assert!(!is_offered(&v("2.5.0"), &v("2.4.9")), "never a downgrade");
        assert!(
            !is_offered(&v("2.5.0"), &v("2.6.0-beta.1")),
            "no beta track"
        );
        // Build metadata doesn't make a release newer.
        assert!(!is_offered(&v("2.5.0"), &v("2.5.0+rebuild")));
        // A pre-release build is offered its final release.
        assert!(is_offered(&v("2.6.0-rc.1"), &v("2.6.0")));
    }

    /// Go back takes only a lower, final release from previous.json; the
    /// check for updates never takes one (`is_offered`, above), and the two
    /// never agree on a version.
    #[test]
    fn go_back_takes_only_a_lower_final_release() {
        let current = v("2.36.0");
        assert!(is_valid_previous(&current, &v("2.35.0")));
        assert!(is_valid_previous(&current, &v("2.35.9")));
        assert!(is_valid_previous(&current, &v("1.0.0")));
        assert!(
            is_valid_previous(&v("2.10.0"), &v("2.9.0")),
            "compared as numbers, not text"
        );
        assert!(!is_valid_previous(&current, &current), "not this version");
        assert!(!is_valid_previous(&current, &v("2.36.0+rebuild")));
        assert!(!is_valid_previous(&current, &v("2.37.0")), "never newer");
        assert!(
            !is_valid_previous(&current, &v("2.35.0-rc.1")),
            "no pre-release"
        );
        // A pre-release build may go back to the release before it.
        assert!(is_valid_previous(&v("2.36.0-beta.1"), &v("2.35.0")));
        for remote in ["2.35.0", "2.36.0", "2.37.0", "2.35.0-rc.1"] {
            assert!(
                !(is_valid_previous(&current, &v(remote)) && is_offered(&current, &v(remote))),
                "{remote}"
            );
        }
    }

    /// Each release reads its own previous.json, beside its own assets:
    /// never the Latest release's, never one the page names.
    #[test]
    fn previous_json_is_this_releases_own() {
        assert_eq!(
            previous_manifest("2.36.0"),
            "https://github.com/tossbaws/gospel-getter/releases/download/v2.36.0/previous.json"
        );
        assert!(previous_manifest(crate::commands::app_version()).starts_with(PREVIOUS_PREFIX));
        assert!(!previous_manifest("2.36.0").contains("/latest/"));
    }

    /// The release Go back offers, as a check's answer gives it.
    fn previous(version: &str) -> Option<Previous> {
        Some(Previous {
            version: version.into(),
            update: None,
            backed_up: false,
        })
    }

    /// Go back installs nothing until a backup was saved for the very
    /// release offered: none offered, one offered but not backed up, a
    /// backup for another version, then one for it.
    #[test]
    fn go_back_installs_only_once_backed_up() {
        let pending = PendingUpdate::default();
        assert_eq!(
            pending.previous_to_install("2.35.0").err(),
            Some(messages::NOTHING_TO_GO_BACK_TO)
        );
        pending.offer_previous(pending.previous_ticket(), previous("2.35.0"));
        assert_eq!(
            pending.previous_to_install("2.35.0").err(),
            Some(messages::NOT_BACKED_UP)
        );
        assert_eq!(
            pending.backed_up_for("2.34.0"),
            Err(messages::GO_BACK_CHANGED)
        );
        assert_eq!(
            pending.previous_to_install("2.35.0").err(),
            Some(messages::NOT_BACKED_UP)
        );
        assert_eq!(pending.backed_up_for("2.35.0"), Ok(()));
        assert!(pending.previous_to_install("2.35.0").is_ok());
        pending.offer_previous(pending.previous_ticket(), None);
        assert_eq!(
            pending.previous_to_install("2.35.0").err(),
            Some(messages::NOTHING_TO_GO_BACK_TO)
        );
    }

    /// Checks overlap: one started first and answering last, with a release
    /// or with none, doesn't replace a later one's answer; the next check's
    /// answer stands again.
    #[test]
    fn a_check_answering_after_a_later_one_is_dropped() {
        for late in [previous("2.34.0"), previous("2.35.0"), None] {
            let pending = PendingUpdate::default();
            let first = pending.previous_ticket();
            let second = pending.previous_ticket();
            pending.offer_previous(second, previous("2.35.0"));
            assert_eq!(pending.backed_up_for("2.35.0"), Ok(()));
            pending.offer_previous(first, late);
            assert!(pending.may_back_up_for("2.35.0").is_ok());
            assert!(pending.previous_to_install("2.35.0").is_ok());

            pending.offer_previous(pending.previous_ticket(), previous("2.34.0"));
            assert_eq!(
                pending.previous_to_install("2.35.0").err(),
                Some(messages::GO_BACK_CHANGED)
            );
        }
    }

    /// The release already offered, offered again by a later check, keeps
    /// the backup saved for it; another release, or none, is offered
    /// afresh.
    #[test]
    fn offering_the_same_release_again_keeps_its_backup() {
        let pending = PendingUpdate::default();
        pending.offer_previous(pending.previous_ticket(), previous("2.35.0"));
        assert_eq!(pending.backed_up_for("2.35.0"), Ok(()));
        pending.offer_previous(pending.previous_ticket(), previous("2.35.0"));
        assert!(pending.previous_to_install("2.35.0").is_ok());

        pending.offer_previous(pending.previous_ticket(), previous("2.34.0"));
        assert_eq!(
            pending.previous_to_install("2.34.0").err(),
            Some(messages::NOT_BACKED_UP)
        );
        pending.offer_previous(pending.previous_ticket(), previous("2.35.0"));
        assert_eq!(
            pending.previous_to_install("2.35.0").err(),
            Some(messages::NOT_BACKED_UP),
            "a release offered afresh is backed up afresh"
        );
        assert_eq!(pending.backed_up_for("2.35.0"), Ok(()));
        pending.offer_previous(pending.previous_ticket(), None);
        pending.offer_previous(pending.previous_ticket(), previous("2.35.0"));
        assert_eq!(
            pending.previous_to_install("2.35.0").err(),
            Some(messages::NOT_BACKED_UP)
        );
    }

    /// The version the reader confirmed, if it isn't the one offered, is
    /// refused at both steps, and marks nothing: the release offered still
    /// has no backup.
    #[test]
    fn a_version_not_offered_is_refused_and_marks_nothing() {
        let pending = PendingUpdate::default();
        pending.offer_previous(pending.previous_ticket(), previous("2.35.0"));
        assert_eq!(
            pending.may_back_up_for("2.34.0"),
            Err(messages::GO_BACK_CHANGED)
        );
        assert_eq!(
            pending.backed_up_for("2.34.0"),
            Err(messages::GO_BACK_CHANGED)
        );
        assert_eq!(
            pending.previous_to_install("2.34.0").err(),
            Some(messages::GO_BACK_CHANGED)
        );
        assert_eq!(
            pending.previous_to_install("2.35.0").err(),
            Some(messages::NOT_BACKED_UP),
            "nothing marked"
        );
        assert!(pending.may_back_up_for("2.35.0").is_ok());
    }

    /// Go back's backup: the whole of the reader's data in the Export
    /// data… format, beside the database, named for the step and the day,
    /// and never over a file already there; the day's second gets `-2`.
    #[tokio::test]
    async fn the_backup_before_going_back_is_a_whole_backup_beside_the_database() {
        use crate::db::test_support::fresh_database;
        let (db, pool) = fresh_database("go_back_backup").await;
        let state = AppState::load(pool).await.expect("load state");
        state
            .store
            .add_note(
                &crate::db::Passage {
                    book_id: 43,
                    chapter: 3,
                    verse_start: 16,
                    verse_end: 16,
                },
                "Before going back.",
                None,
            )
            .await
            .expect("a note");
        let folder = state
            .store
            .database_file()
            .await
            .expect("the database's file")
            .parent()
            .expect("its folder")
            .to_path_buf();
        assert_eq!(folder, db.path().parent().expect("its folder"));
        let preferences = || {
            serde_json::from_value::<crate::reader_data::Preferences>(
                serde_json::json!({ "theme": "vellum" }),
            )
            .expect("preferences")
        };
        let first = crate::commands::save_backup_before(&state, preferences(), &folder, "2.35.0")
            .await
            .expect("saved");
        let day = &state.store.now().await.expect("now")[..10];
        assert_eq!(first.parent(), Some(folder.as_path()));
        assert_eq!(
            first.file_name().and_then(|n| n.to_str()),
            Some(&*format!(
                "gospel-getter-backup-before-2.35.0-{day}.gospel-getter.json"
            ))
        );
        let text = std::fs::read_to_string(&first).expect("read it");
        let file: serde_json::Value = serde_json::from_str(&text).expect("JSON");
        assert_eq!(file["format"], crate::reader_data::FORMAT);
        assert_eq!(file["notes"][0]["body"], "Before going back.");
        assert_eq!(file["preferences"]["theme"], "vellum");

        let second = crate::commands::save_backup_before(&state, preferences(), &folder, "2.35.0")
            .await
            .expect("saved again");
        assert_ne!(second, first);
        assert!(
            second
                .to_string_lossy()
                .ends_with(&format!("2.35.0-{day}-2.gospel-getter.json")),
            "{}",
            second.display()
        );
        assert_eq!(std::fs::read_to_string(&first).expect("read it"), text);

        let nowhere = folder.join("not-a-folder.txt");
        std::fs::write(&nowhere, "a file").expect("a file");
        assert!(
            crate::commands::save_backup_before(&state, preferences(), &nowhere, "2.35.0")
                .await
                .is_err()
        );
        for path in [first, second, nowhere] {
            let _ = std::fs::remove_file(path);
        }
        drop(db);
    }

    /// 2.19.0-beta.1 reads releases/latest, 2.18.1 until 2.19.0 is out:
    /// SemVer puts 2.18.1 < 2.19.0-beta.1 < 2.19.0.
    #[test]
    fn the_beta_is_offered_its_release_and_not_the_one_before() {
        let beta = v("2.19.0-beta.1");
        assert!(!is_offered(&beta, &v("2.18.1")), "never back to 2.18.1");
        assert!(is_offered(&beta, &v("2.19.0")));
        assert!(is_offered(&beta, &v("2.19.1")));
        // 2.18.1 never sees the beta (it's not in latest.json either).
        assert!(!is_offered(&v("2.18.1"), &beta));
    }

    #[test]
    fn problems_have_messages_for_the_reader() {
        assert_eq!(check_message(Problem::Offline), messages::OFFLINE);
        assert_eq!(
            check_message(Problem::NoReleaseInfo),
            messages::NO_RELEASE_INFO
        );
        assert_eq!(
            check_message(Problem::NotForThisInstall),
            messages::NOT_FOR_THIS_INSTALL
        );
        assert_eq!(check_message(Problem::Other), messages::CHECK_FAILED);
        assert_eq!(install_message(Problem::Offline), messages::DOWNLOAD_FAILED);
        assert_eq!(
            install_message(Problem::NotVerified),
            messages::NOT_VERIFIED
        );
        assert_eq!(
            install_message(Problem::PackageNotInstalled),
            messages::PACKAGE_NOT_INSTALLED
        );
        assert_eq!(
            install_message(Problem::InstallerDidntStart),
            messages::INSTALLER_DIDNT_START
        );
        assert_eq!(install_message(Problem::Other), messages::INSTALL_FAILED);
    }

    /// The updater reads the release's `latest.json`, checks every download
    /// against the committed public key and the version it was signed for,
    /// and its installers are only signed in dist.yml (the overlay makes
    /// them updater artifacts; a release run's sign job signs them), so
    /// local and install.sh builds need no private key. The overlay
    /// publishes the installers as they are, not zipped as for Tauri v1
    /// (`"v1Compatible"`), which the updater, built without its `zip`
    /// feature, couldn't unpack. The webview gets no permission at all, so
    /// no updater or process permission.
    #[test]
    fn updater_config_and_permissions() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let updater = &config["plugins"]["updater"];
        assert_eq!(
            updater["endpoints"],
            serde_json::json!([
                "https://github.com/tossbaws/gospel-getter/releases/latest/download/latest.json"
            ])
        );
        assert_eq!(updater["requireSignedVersion"], true);
        assert!(updater.get("dangerousInsecureTransportProtocol").is_none());
        let pubkey = updater["pubkey"].as_str().unwrap();
        assert!(pubkey.starts_with("dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6"));
        assert!(config["bundle"].get("createUpdaterArtifacts").is_none());

        let overlay: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.updater.conf.json")).unwrap();
        assert_eq!(
            overlay,
            serde_json::json!({
                "$schema": "https://schema.tauri.app/config/2",
                "bundle": { "createUpdaterArtifacts": true }
            })
        );

        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        assert_eq!(capability["permissions"], serde_json::json!([]));
        assert_eq!(
            RELEASES_PAGE,
            "https://github.com/tossbaws/gospel-getter/releases/latest"
        );
    }

    /// About's Release notes link opens the release page of the version
    /// that's running.
    #[test]
    fn release_notes_page_is_this_versions_release() {
        assert_eq!(
            release_notes_page("2.6.0"),
            "https://github.com/tossbaws/gospel-getter/releases/tag/v2.6.0"
        );
        assert_eq!(
            release_notes_page(crate::commands::app_version()),
            format!(
                "https://github.com/tossbaws/gospel-getter/releases/tag/v{}",
                env!("CARGO_PKG_VERSION")
            )
        );
    }

    #[test]
    fn update_info_and_progress_serialize_as_the_frontend_reads_them() {
        let info = UpdateInfo::new(
            "2.6.0".into(),
            Some("**New**".into()),
            Some("2026-10-20".into()),
            true,
        );
        assert_eq!(
            serde_json::to_value(info).unwrap(),
            serde_json::json!({
                "version": "2.6.0", "notes": "**New**",
                "noteBlocks": [{ "kind": "paragraph", "spans": [{ "text": "New", "strong": true }] }],
                "date": "2026-10-20", "canSelfUpdate": true
            })
        );
        // Blank notes are none.
        let info = UpdateInfo::new("2.6.0".into(), Some(" \n".into()), None, false);
        assert_eq!((info.notes, info.note_blocks), (None, vec![]));
        assert_eq!(
            serde_json::to_value(DownloadEvent::Started {
                content_length: Some(10)
            })
            .unwrap(),
            serde_json::json!({ "event": "started", "data": { "contentLength": 10 } })
        );
        assert_eq!(
            serde_json::to_value(DownloadEvent::Progress { chunk_length: 4 }).unwrap(),
            serde_json::json!({ "event": "progress", "data": { "chunkLength": 4 } })
        );
        assert_eq!(
            serde_json::to_value(DownloadEvent::Finished).unwrap(),
            serde_json::json!({ "event": "finished" })
        );
    }

    #[test]
    fn updater_errors_are_classified() {
        use tauri_plugin_updater::Error;
        let cases = [
            (Error::ReleaseNotFound, Problem::NoReleaseInfo),
            (Error::Network("status 404".into()), Problem::NoReleaseInfo),
            (
                Error::TargetsNotFound(vec!["linux-x86_64-deb".into()]),
                Problem::NotForThisInstall,
            ),
            (
                Error::SignedVersionMismatch {
                    signed: "2.5.0".into(),
                    announced: "2.6.0".into(),
                },
                Problem::NotVerified,
            ),
            (Error::MissingSignedVersion, Problem::NotVerified),
            (Error::SignatureUtf8("x".into()), Problem::NotVerified),
            (Error::PackageInstallFailed, Problem::PackageNotInstalled),
            (Error::DebInstallFailed, Problem::Other),
            (Error::InsecureTransportProtocol, Problem::Other),
        ];
        for (error, problem) in cases {
            assert_eq!(classify(&error), problem, "{error}");
        }
        let bad_json: Error = serde_json::from_str::<serde_json::Value>("{")
            .unwrap_err()
            .into();
        assert_eq!(classify(&bad_json), Problem::NoReleaseInfo);
    }

    /// A .deb whose install didn't go ahead (a password prompt cancelled,
    /// which the updater reports as the package not installed) tells the
    /// reader nothing was changed, not that the install failed.
    #[test]
    fn a_deb_not_installed_says_nothing_was_changed() {
        let error = tauri_plugin_updater::Error::PackageInstallFailed;
        let message = install_message(classify(&error));
        assert!(message.ends_with("Nothing was changed."), "{message}");
        assert!(message.contains("password"), "{message}");
    }

    /// Windows' install as the updater runs it (`install_inner`), when the
    /// installer won't start: the hook, then `ShellExecuteW`'s error, here
    /// injected in its place. The app carries on as it was: the database
    /// reads and writes, the window is still there, the app's resources are
    /// still in place (the cleanup before an exit would have cleared them),
    /// and the reader is told the update didn't start. A failure before the
    /// hook (a download that can't be unpacked) is told as it always was,
    /// and leaves the app as it was too.
    #[test]
    fn an_installer_that_does_not_start_leaves_a_working_app() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        use tauri::Manager;
        use tauri_plugin_updater::Error;

        use crate::commands::AppState;
        use crate::db::test_support::fresh_database;

        /// Something of the app's in its resources table.
        struct Kept;
        impl tauri::Resource for Kept {}

        let (db, state) = tauri::async_runtime::block_on(async {
            let (db, pool) = fresh_database("installer_did_not_start").await;
            (db, AppState::load(pool).await.expect("load state"))
        });
        let data_dir = db.path().parent().expect("its folder").to_path_buf();
        let app = tauri::test::mock_builder()
            .plugin(crate::window::state_plugin(&data_dir).expect("the window-state plugin"))
            .manage(state)
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .expect("build the mock app");
        let window =
            tauri::WebviewWindowBuilder::new(&app, crate::window::MAIN, Default::default())
                .build()
                .expect("the window");
        let kept = app.resources_table().add(Kept);
        let carries_on = |when: &str| {
            let store = app.state::<AppState>().store.clone();
            tauri::async_runtime::block_on(async {
                let verses = store.chapter_verses(1, 43, 3).await;
                assert!(verses.is_ok_and(|v| !v.is_empty()), "{when}: reads");
                let saved = store.save_reading_position(1, 43, 3, None).await;
                assert!(saved.is_ok(), "{when}: writes: {saved:?}");
            });
            assert!(
                app.get_webview_window(crate::window::MAIN).is_some(),
                "{when}"
            );
            assert!(window.is_visible().expect("visible"), "{when}");
            assert!(
                app.resources_table().get::<Kept>(kept).is_ok(),
                "{when}: nothing cleaned up"
            );
        };

        let starting = Arc::new(AtomicBool::new(false));
        let hook = installer_hook(app.handle().clone(), starting.clone());
        let answer = tauri::async_runtime::block_on(run_install(&starting, "9.9.9", move || {
            hook();
            Err(Error::Io(std::io::Error::from_raw_os_error(2)))
        }));
        assert_eq!(answer, Err(messages::INSTALLER_DIDNT_START.to_string()));
        carries_on("after the hook");
        assert!(
            data_dir.join(crate::window::STATE_FILE).is_file(),
            "the window's size and place were saved"
        );

        let answer = tauri::async_runtime::block_on(run_install(&starting, "9.9.9", || {
            Err(Error::InvalidUpdaterFormat)
        }));
        assert_eq!(answer, Err(messages::INSTALL_FAILED.to_string()));
        assert!(!starting.load(Ordering::SeqCst));
        carries_on("before the hook");
        drop(db);
    }

    /// No network (here, nothing listening on the port): the reader is
    /// told to check their connection. The check goes through the updater
    /// plugin itself, so the error is the one it returns, and the plugin
    /// sets up its own TLS (this test installs no crypto provider: rustls
    /// 0.23.48 deprecated ring's, which the plugin still picks).
    #[test]
    fn a_refused_connection_means_offline() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        // The plugin's config needs a key; nothing is downloaded to check.
        context
            .config_mut()
            .plugins
            .0
            .insert("updater".into(), serde_json::json!({ "pubkey": "unused" }));
        let app = tauri::test::mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(context)
            .expect("build the mock app");
        // https, as the plugin requires; the refusal comes before any TLS.
        let endpoint = format!("https://127.0.0.1:{port}/latest.json")
            .parse()
            .unwrap();
        let updater = app
            .updater_builder()
            .endpoints(vec![endpoint])
            .unwrap()
            .build()
            .unwrap();
        let Err(error) = tauri::async_runtime::block_on(updater.check()) else {
            panic!("a check against a closed port should fail");
        };
        assert!(
            matches!(error, Error::Reqwest(ref e) if e.is_connect()),
            "{error:?}"
        );
        assert_eq!(classify(&error), Problem::Offline);
        assert_eq!(check_message(classify(&error)), messages::OFFLINE);
    }

    /// A check that hasn't answered within its limit is given up on with
    /// the "couldn't reach GitHub" message; one that answers in time keeps
    /// its answer, an update or the problem it had. The app's limit is 20 s.
    #[tokio::test]
    async fn a_check_that_takes_too_long_is_given_up_on_as_offline() {
        assert_eq!(CHECK_TIMEOUT, Duration::from_secs(20));
        let limit = Duration::from_millis(20);
        let never = within_check_time(limit, std::future::pending::<Result<u8, String>>());
        assert_eq!(never.await, Err(messages::OFFLINE.to_string()));
        let found = within_check_time(Duration::from_secs(5), async { Ok::<_, String>(7) });
        assert_eq!(found.await, Ok(7));
        let failed = within_check_time(Duration::from_secs(5), async {
            Err::<u8, _>(messages::NO_RELEASE_INFO.to_string())
        });
        assert_eq!(failed.await, Err(messages::NO_RELEASE_INFO.to_string()));
    }

    /// Without the GUI checks' test hook (every build but their test
    /// build), the updater checks the endpoint `tauri.conf.json` names and
    /// verifies with its public key: the app's context is
    /// `tauri.conf.json`'s updater configuration exactly, nothing replaces
    /// the endpoint or key, the build's own mode and the 20 s limit apply,
    /// and an update is installed.
    #[cfg(not(feature = "gui-test-updater"))]
    #[test]
    fn without_the_test_hook_the_updater_is_tauri_conf_jsons() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let context = crate::app_context();
        assert_eq!(
            context.config().plugins.0.get("updater"),
            Some(&config["plugins"]["updater"])
        );
        assert!(
            config["plugins"]["updater"]
                .get("dangerousInsecureTransportProtocol")
                .is_none()
        );
        assert_eq!(
            settings(),
            Ok(Settings {
                mode: current_mode(),
                timeout: CHECK_TIMEOUT,
                endpoint: None,
                pubkey: None,
                installs: true,
                previous: None,
            })
        );
    }
}
