//! The help pages on the web the app links to, opened in the system
//! browser: ☰'s Online guide and the set-up instructions beside Aa's AI
//! agents switch.
//!
//! As with the credit links, the page names a page by a fixed key, never by
//! a URL, and only the keys in [`HELP_PAGES`] open anything.

use crate::commands::AppState;
use crate::credit_links::messages;

/// The website's guide (☰ → Online guide). Installed copies keep this
/// address until they update, so when the site moves, this address must
/// keep redirecting to the guide.
pub const GUIDE_PAGE: &str = "https://chirhocode.com/gospel-getter/guide.html";

/// How to set up an AI agent, the README's section the website's own link
/// opens (Aa → AI agents → How to set it up). The page's link shows it as
/// its address (`ui/index.html`, `#ai-setup-link`).
pub const AI_SETUP_PAGE: &str =
    "https://github.com/tossbaws/gospel-getter/blob/main/README.md#use-with-ai-agents";

/// Each help page: the key the page names it by, and the page it opens.
pub const HELP_PAGES: &[(&str, &str)] = &[("guide", GUIDE_PAGE), ("ai-setup", AI_SETUP_PAGE)];

/// The URL for help page `which`, if it's one of [`HELP_PAGES`].
#[must_use]
pub fn help_page_url(which: &str) -> Option<&'static str> {
    HELP_PAGES
        .iter()
        .find(|(key, _)| *key == which)
        .map(|(_, url)| *url)
}

/// Open help page `which` ("guide" or "ai-setup") in the system browser.
/// Any other key is refused.
#[tauri::command]
pub fn open_help_page(state: tauri::State<'_, AppState>, which: String) -> Result<(), String> {
    let Some(url) = help_page_url(&which) else {
        tracing::error!("Refused to open an unknown help page: {which:?}");
        return Err(messages::UNKNOWN_LINK.to_string());
    };
    state.open_in_browser(url).map_err(|e| {
        tracing::error!("Failed to open {url}: {e}");
        messages::OPEN_FAILED.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_help_page_opens_its_fixed_page() {
        assert_eq!(
            help_page_url("guide"),
            Some("https://chirhocode.com/gospel-getter/guide.html")
        );
        assert_eq!(
            help_page_url("ai-setup"),
            Some(
                "https://github.com/tossbaws/gospel-getter/blob/main/README.md#use-with-ai-agents"
            )
        );
        assert_eq!(HELP_PAGES.len(), 2);
    }

    #[test]
    fn anything_else_is_refused() {
        for which in [
            "",
            "Guide",
            "guide ",
            "openbible",
            GUIDE_PAGE,
            "javascript:alert(1)",
        ] {
            assert_eq!(help_page_url(which), None, "{which:?}");
        }
    }

    /// The AI agents' link shows the page it opens as its `href`, so what
    /// it reads as is what it opens.
    #[test]
    fn the_ai_link_shows_the_page_it_opens() {
        let page = include_str!("../../ui/index.html");
        let anchor = format!(r#"<a id="ai-setup-link" href="{AI_SETUP_PAGE}""#);
        assert!(page.contains(&anchor), "{anchor}");
    }
}
