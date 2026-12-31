//! Explicit local desktop actions only. No arbitrary command, URL or path
//! arguments are accepted. Invocations are restricted to native menu actions
//! and the exact on-demand bundled desktop panel allowlist.
use tauri::{AppHandle, Manager};

mod native_update;

pub(crate) fn update_status_text() -> String { native_update::summary() }

const RELEASES: &str = "https://github.com/pidailey/pidailey-desktop/releases";
const FEEDBACK_DRAFT: &str = "https://github.com/pidailey/pidailey-desktop/issues/new";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DeskAction {
    ReleaseNotes,
    FeedbackDraft,
    OpenDownloadsFolder,
}

pub(crate) fn run(app: &AppHandle, action: DeskAction) -> bool {
    match action {
        DeskAction::ReleaseNotes => open::that_detached(RELEASES).is_ok(),
        // Open an ordinary public issue composer. The app never submits an
        // issue, appends private diagnostics, or transfers its web session.
        DeskAction::FeedbackDraft => open::that_detached(FEEDBACK_DRAFT).is_ok(),
        // Only the OS resolver's Downloads directory, not a path from the
        // webpage or from a filename returned by DownloadEvent.
        DeskAction::OpenDownloadsFolder => app.path().download_dir().ok()
            .is_some_and(|path| path.is_dir() && open::that_detached(path).is_ok()),
    }
}

pub(crate) fn about_text() -> String {
    format!(
        "Pidailey Desktop\nVersion {} · {} {}\nCopyright © Subhajit Maji\nTypeface: Google Sans, SIL Open Font License 1.1\n\nRelease notes and feedback open the public desktop repository in your default browser. Nothing is submitted automatically. Review your feedback before posting.\n\n{}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        update_status_text()
    )
}

pub(crate) fn palette_text() -> &'static str {
    "Choose a fixed desktop action. No command line, arbitrary URLs, scripts or paths are accepted."
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn about_and_links_are_fixed_and_privacy_safe() {
        assert_eq!(RELEASES, "https://github.com/pidailey/pidailey-desktop/releases");
        assert_eq!(FEEDBACK_DRAFT, "https://github.com/pidailey/pidailey-desktop/issues/new");
        let text = about_text();
        assert!(text.contains(env!("CARGO_PKG_VERSION")));
        assert!(text.contains("Subhajit Maji"));
        assert!(text.contains("Nothing is submitted automatically"));
        assert!(!text.contains("http"));
    }
}
