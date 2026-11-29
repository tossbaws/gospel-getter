//! About's Report a problem and Open log folder: the ways a reader tells
//! the maker about a fault, since the app sends nothing itself (it has no
//! telemetry).
//!
//! Report a problem opens the reader's own mail program on a new message to
//! [`HELP_ADDRESS`], its subject this version and OS, built here from the
//! compiled version (nothing comes from the page). The app attaches
//! nothing and never reads the log into the message: the reader decides
//! what to send. A computer with no mail program may open nothing and
//! report no error, which is why About also shows the address as text.
//!
//! Open log folder opens the folder `log_file` keeps the log in, in the
//! system's file manager, so the reader can attach the newest file.

use std::path::{Path, PathBuf};

use tauri::Manager;

use crate::commands::AppState;

pub use crate::constants::HELP_ADDRESS;

/// The messages the reader sees.
pub mod messages {
    pub const MAIL_FAILED: &str = "Couldn\u{2019}t open your mail program.";
    pub const NO_LOG_FOLDER: &str = "There\u{2019}s no log folder on this computer yet.";
    pub const LOG_FOLDER_FAILED: &str = "Couldn\u{2019}t open the log folder.";
}

/// The new message's lines, which the reader fills in. The last names
/// About's own link, so move both together.
const BODY_LINES: [&str; 3] = [
    "What happened:",
    "What you expected:",
    "If it helps, attach the newest file from About \u{2192} Open log folder.",
];

/// The OS as the subject names it.
fn os_name(os: &str) -> &str {
    match os {
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    }
}

/// `text` percent-encoded for a `mailto:` header value, as RFC 6068 has it:
/// every byte of its UTF-8 but the unreserved characters as `%XX`, so a
/// space is `%20` and a line break `%0D%0A`. Never form encoding's `+` for
/// a space, which some mail programs show as it is.
fn mailto_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The `mailto:` Report a problem opens: a message to [`HELP_ADDRESS`]
/// about Gospel Getter `version` on `os` (`std::env::consts::OS`), with
/// `BODY_LINES` for the reader to fill in.
#[must_use]
pub fn problem_report_mailto(version: &str, os: &str) -> String {
    let subject = format!("Gospel Getter {version} on {}", os_name(os));
    let body = BODY_LINES.join("\r\n");
    format!(
        "mailto:{HELP_ADDRESS}?subject={}&body={}",
        mailto_encode(&subject),
        mailto_encode(&body)
    )
}

/// Open a new message to [`HELP_ADDRESS`] in the reader's mail program
/// (About's Report a problem, and the palette's).
#[tauri::command]
pub fn open_problem_report(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let mailto = problem_report_mailto(crate::commands::app_version(), std::env::consts::OS);
    state.open_in_browser(&mailto).map_err(|e| {
        tracing::error!("Failed to open a message to {HELP_ADDRESS}: {e}");
        messages::MAIL_FAILED.to_string()
    })
}

/// Opens `dir` with `open`, if it's a folder that's there: otherwise, or if
/// it can't be opened, the reader's sentence.
fn open_existing_folder(
    dir: &Path,
    open: impl FnOnce(&Path) -> std::io::Result<()>,
) -> Result<(), &'static str> {
    if !dir.is_dir() {
        tracing::warn!("No log folder to open at {}", dir.display());
        return Err(messages::NO_LOG_FOLDER);
    }
    open(dir).map_err(|e| {
        tracing::error!("Failed to open {}: {e}", dir.display());
        messages::LOG_FOLDER_FAILED
    })
}

/// Open the app's log folder in the system's file manager (About's Open
/// log folder).
#[tauri::command]
pub fn open_log_folder<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let dir: PathBuf = match state.bridge_script() {
        Some(script) => script.log_folder(),
        None => app.path().app_log_dir().map_err(|e| {
            tracing::error!("Failed to find the app's log folder: {e}");
            messages::LOG_FOLDER_FAILED.to_string()
        })?,
    };
    open_existing_folder(&dir, |dir| state.open_folder(dir)).map_err(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_is_to_the_help_address_about_this_version_and_os() {
        assert_eq!(HELP_ADDRESS, "help@chirhocode.com");
        assert_eq!(
            problem_report_mailto("2.40.0", "linux"),
            "mailto:help@chirhocode.com\
             ?subject=Gospel%20Getter%202.40.0%20on%20Linux\
             &body=What%20happened%3A%0D%0AWhat%20you%20expected%3A%0D%0A\
             If%20it%20helps%2C%20attach%20the%20newest%20file%20from%20About%20%E2%86%92%20\
             Open%20log%20folder."
        );
        assert!(
            problem_report_mailto("2.40.0", "windows")
                .contains("?subject=Gospel%20Getter%202.40.0%20on%20Windows&body=")
        );
    }

    /// RFC 6068: never form encoding's `+`, and nothing in the subject or
    /// body that a mail program could read as the next header.
    #[test]
    fn the_report_is_percent_encoded_as_rfc_6068_has_it() {
        assert_eq!(
            mailto_encode("a b+c\r\n&=?#%"),
            "a%20b%2Bc%0D%0A%26%3D%3F%23%25"
        );
        assert_eq!(mailto_encode("2.40.0-rc_1~"), "2.40.0-rc_1~");
        let mailto = problem_report_mailto("1.2.3", "linux");
        let query = mailto.split_once('?').map(|(_, q)| q).unwrap_or_default();
        assert!(!query.contains('+') && !query.contains(' '), "{mailto}");
        assert_eq!(query.matches('&').count(), 1, "{mailto}");
    }

    #[test]
    fn the_body_has_three_lines_for_the_reader() {
        assert_eq!(BODY_LINES.len(), 3);
        assert_eq!(
            BODY_LINES[2],
            "If it helps, attach the newest file from About → Open log folder."
        );
    }

    /// A scratch folder, removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!(
                "gospel_getter_report_{}_{:x}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos())
            ));
            std::fs::create_dir_all(&dir).expect("make a scratch folder");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_log_folder_opens_only_if_it_is_there() {
        let dir = Scratch::new();
        let mut opened = Vec::new();
        assert_eq!(
            open_existing_folder(dir.path(), |d| {
                opened.push(d.to_path_buf());
                Ok(())
            }),
            Ok(())
        );
        assert_eq!(opened, [dir.path().to_path_buf()]);

        let missing = dir.path().join("logs");
        assert_eq!(
            open_existing_folder(&missing, |_| unreachable!("nothing to open")),
            Err(messages::NO_LOG_FOLDER)
        );
        let file = dir.path().join("gospel-getter.log");
        std::fs::write(&file, "").expect("write");
        assert_eq!(
            open_existing_folder(&file, |_| unreachable!("not a folder")),
            Err(messages::NO_LOG_FOLDER)
        );
        assert_eq!(
            open_existing_folder(dir.path(), |_| Err(std::io::Error::other(
                "no file manager"
            ))),
            Err(messages::LOG_FOLDER_FAILED)
        );
    }
}
