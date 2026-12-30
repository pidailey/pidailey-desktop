//! Scoped, in-memory download activity for the one trusted remote webview.
//! The pinned Tauri API exposes Requested/Finished only, not gesture flags,
//! byte progress, an active cancel handle, or reliable saved paths on macOS.
//! A native one-shot approval is therefore required before allowing a request.
//! Never persist or expose URLs, paths, browser credentials or file contents.
use crate::shell_policy::Service;
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};
use tauri::{webview::DownloadEvent, Url};

const APPROVAL_TTL: Duration = Duration::from_secs(90);
const UNKNOWN_AFTER: Duration = Duration::from_secs(30 * 60);
const REJECTED_LIMIT: usize = 64;

#[derive(Debug, Clone, Copy)]
struct Approval { service: Service, expires: Instant }
struct Active { digest: [u8; 32], started: Instant, ambiguous: bool, ambiguous_reported: bool }

#[derive(Default)]
pub(crate) struct Downloads {
    approval: Option<Approval>,
    active: Option<Active>,
    rejected: Vec<[u8; 32]>,
    rejected_overflow: bool,
    completed: u32,
    failed: u32,
    blocked: u32,
    unconfirmed: u32,
}

fn approved_url(service: Service, url: &Url) -> bool {
    match url.scheme() {
        "https" => Service::from_url(url) == Some(service),
        "blob" => url.as_str()
            .strip_prefix("blob:")
            .and_then(|s| Url::parse(s).ok())
            .is_some_and(|inner| Service::from_url(&inner) == Some(service)),
        _ => false,
    }
}

fn fingerprint(url: &Url) -> [u8; 32] {
    // Ephemeral equality key, never a log or user-visible identifier.
    Sha256::digest(url.as_str().as_bytes()).into()
}

impl Downloads {
    fn clear_expired_approval(&mut self, now: Instant) {
        if self.approval.is_some_and(|approval| now >= approval.expires) {
            self.approval = None;
        }
    }

    /// Call only from an explicit trusted native menu/panel action. The
    /// service comes from the actual main webview's canonical page URL.
    pub(crate) fn arm(&mut self, service: Service, now: Instant) -> bool {
        self.clear_expired_approval(now);
        if self.active.is_some() || self.rejected_overflow { return false; }
        self.approval = Some(Approval { service, expires: now + APPROVAL_TTL });
        true
    }

    /// Cancels only the unused permission; never claims to stop transfer.
    pub(crate) fn cancel_approval(&mut self) {
        self.approval = None;
    }

    fn record_rejected(&mut self, url: &Url, digest: [u8; 32]) {
        self.blocked = self.blocked.saturating_add(1);
        // Unapprovable URLs cannot later be confused with an accepted request.
        if !approved_url(Service::Workflow, url) && !approved_url(Service::Console, url) {
            return;
        }
        if self.rejected.len() < REJECTED_LIMIT {
            self.rejected.push(digest);
        } else {
            // An untracked denial could later report a delayed completion.
            // Never accept another transfer whose result might be misattributed.
            self.rejected_overflow = true;
            self.approval = None;
        }
    }

    fn requested(&mut self, service: Option<Service>, foreground: bool, url: &Url, now: Instant) -> bool {
        self.clear_expired_approval(now);
        let digest = fingerprint(url);
        if let Some(active) = self.active.as_mut() {
            // A rejected duplicate URI might also produce a Finished callback
            // on some engines. Without event IDs we cannot attribute its result.
            if active.digest == digest { active.ambiguous = true; }
            self.approval = None;
            self.record_rejected(url, digest);
            return false;
        }
        let approval = self.approval.take();
        if self.rejected_overflow || self.rejected.contains(&digest) || !foreground || !service.is_some_and(|current| {
            approval.is_some_and(|grant| current == grant.service && approved_url(current, url))
        }) {
            self.record_rejected(url, digest);
            return false;
        }
        self.active = Some(Active { digest, started: now, ambiguous: false, ambiguous_reported: false });
        true
    }

    fn finished(&mut self, url: &Url, success: bool) {
        let digest = fingerprint(url);
        if !self.active.as_ref().is_some_and(|active| active.digest == digest) {
            // Only an explicit unsuccessful completion can resolve a prior
            // denial. If the engine never reports it, only this URI is held.
            if !success {
                if let Some(index) = self.rejected.iter().position(|item| *item == digest) {
                    self.rejected.swap_remove(index);
                }
            }
            return;
        }
        if let Some(active) = self.active.as_mut() {
            if active.ambiguous {
                // The finish may belong to a denied duplicate, not the real
                // transfer. Keep the slot occupied, report once, fail closed.
                if !active.ambiguous_reported {
                    self.unconfirmed = self.unconfirmed.saturating_add(1);
                    active.ambiguous_reported = true;
                }
                return;
            }
        }
        self.active = None;
        if success {
            self.completed = self.completed.saturating_add(1);
        } else {
            self.failed = self.failed.saturating_add(1);
        }
    }

    pub(crate) fn handle(&mut self, event: DownloadEvent<'_>, service: Option<Service>, foreground: bool) -> bool {
        match event {
            DownloadEvent::Requested { url, destination: _ } => {
                self.requested(service, foreground, &url, Instant::now())
            }
            DownloadEvent::Finished { url, path: _, success } => {
                self.finished(&url, success);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn summary(&mut self, now: Instant) -> String {
        self.clear_expired_approval(now);
        let approval = if self.approval.is_some() {
            "Allowed: one download from the current site. Click its download control within 90 seconds."
        } else {
            "No pending approval. Choose Allow next website download before using the site's download control."
        };
        let transfer = match self.active.as_ref() {
            Some(active) if active.ambiguous => "A duplicate request made the transfer result unconfirmed. New in-app downloads are disabled until app exit.",
            Some(active) if now.saturating_duration_since(active.started) >= UNKNOWN_AFTER =>
                "Transfer status is unconfirmed; the engine has not reported completion. No new in-app transfer is allowed until completion or app exit.",
            Some(_) => "One transfer is active. Byte progress and cancel-after-start are not exposed by the WebView.",
            None => "No active in-app transfer.",
        };
        let pending = if self.rejected_overflow {
            "Too many unmatched rejected requests. New in-app downloads are disabled until app exit."
        } else if self.rejected.is_empty() {
            "No unresolved rejected requests."
        } else {
            "Some rejected requests have not reported cancellation. Retrying those same links may require restarting the app; other approved links remain available."
        };
        format!(
            "{approval}\n{transfer}\n{pending}\nThis session: {} complete, {} unsuccessful, {} blocked requests, {} unconfirmed results.",
            self.completed, self.failed, self.blocked, self.unconfirmed
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn u(raw: &str) -> Url { Url::parse(raw).unwrap() }
    fn workflow_url() -> Url { u("https://workflow.pidailey.workers.dev/artifact?opaque=private") }

    #[test]
    fn denied_without_single_native_approval_and_foreground() {
        let now = Instant::now();
        let mut tracker = Downloads::default();
        let url = workflow_url();
        assert!(!tracker.requested(Some(Service::Workflow), true, &url, now));
        tracker.finished(&url, false);
        assert!(tracker.arm(Service::Workflow, now));
        assert!(!tracker.requested(Some(Service::Workflow), false, &url, now));
        tracker.finished(&url, false);
        assert!(!tracker.requested(Some(Service::Workflow), true, &url, now));
        tracker.finished(&url, false);
        assert!(tracker.arm(Service::Workflow, now));
        assert!(tracker.requested(Some(Service::Workflow), true, &url, now));
        assert!(!tracker.arm(Service::Workflow, now));
        assert!(!tracker.requested(Some(Service::Workflow), true, &u("https://workflow.pidailey.workers.dev/other"), now));
        tracker.finished(&url, true);
        assert_eq!(tracker.completed, 1);
        assert_eq!(tracker.blocked, 4);
        assert!(!tracker.summary(now).contains("opaque"));
        assert!(!tracker.requested(Some(Service::Workflow), true, &url, now));
    }

    #[test]
    fn approval_expires_cancels_and_cannot_cross_origin_or_native_scheme() {
        let now = Instant::now();
        let mut tracker = Downloads::default();
        let url = workflow_url();
        assert!(tracker.arm(Service::Workflow, now));
        assert!(!tracker.requested(Some(Service::Workflow), true, &url, now + APPROVAL_TTL));
        assert!(tracker.arm(Service::Workflow, now));
        tracker.cancel_approval();
        assert!(!tracker.requested(Some(Service::Workflow), true, &url, now));
        for (site, raw) in [
            (Service::Console, "https://console.pidailey.workers.dev/file"),
            (Service::Workflow, "https://console.pidailey.workers.dev/file"),
            (Service::Workflow, "https://workflow.pidailey.workers.dev.evil.test/file"),
            (Service::Workflow, "https://user@workflow.pidailey.workers.dev/file"),
            (Service::Workflow, "https://workflow.pidailey.workers.dev:444/file"),
            (Service::Workflow, "blob:https://evil.test/id"),
            (Service::Workflow, "file:///tmp/content"),
            (Service::Workflow, "data:text/plain,hi"),
        ] {
            assert!(tracker.arm(Service::Workflow, now));
            assert!(!tracker.requested(Some(site), true, &u(raw), now), "{raw}");
        }
        assert!(tracker.arm(Service::Workflow, now));
        let blob = u("blob:https://workflow.pidailey.workers.dev/123");
        assert!(tracker.requested(Some(Service::Workflow), true, &blob, now));
        tracker.finished(&blob, false);
        assert_eq!(tracker.failed, 1);
    }

    #[test]
    fn same_url_duplicates_never_create_a_false_success() {
        let now = Instant::now();
        let mut tracker = Downloads::default();
        let url = workflow_url();
        assert!(tracker.arm(Service::Workflow, now));
        assert!(tracker.requested(Some(Service::Workflow), true, &url, now));
        tracker.finished(&u("https://evil.test/file"), true);
        assert!(tracker.active.is_some());
        assert!(tracker.summary(now + UNKNOWN_AFTER).contains("unconfirmed"));
        assert!(!tracker.arm(Service::Workflow, now + UNKNOWN_AFTER));
        assert!(!tracker.requested(Some(Service::Workflow), true, &url, now));
        tracker.finished(&url, true);
        assert_eq!(tracker.unconfirmed, 1);
        assert_eq!(tracker.completed, 0);
        assert!(tracker.active.is_some());
        assert!(!tracker.arm(Service::Workflow, now));
        tracker.finished(&url, true);
        assert_eq!(tracker.unconfirmed, 1);
    }
    #[test]
    fn delayed_denied_completion_cannot_complete_a_later_same_url_transfer() {
        let now = Instant::now();
        let mut tracker = Downloads::default();
        let url = workflow_url();
        assert!(!tracker.requested(Some(Service::Workflow), true, &url, now));
        assert!(tracker.arm(Service::Workflow, now));
        assert!(!tracker.requested(Some(Service::Workflow), true, &url, now));
        assert!(tracker.active.is_none());
        tracker.finished(&url, false);
        assert_eq!(tracker.failed, 0);
        assert_eq!(tracker.completed, 0);
        tracker.finished(&url, true); // not a cancellation
        assert_eq!(tracker.rejected.len(), 1);
        tracker.finished(&url, false);
        assert!(tracker.rejected.is_empty());
        assert!(tracker.arm(Service::Workflow, now));
        assert!(tracker.requested(Some(Service::Workflow), true, &url, now));
        tracker.finished(&url, true);
        assert_eq!(tracker.completed, 1);
    }

    #[test]
    fn unresolved_denial_does_not_block_unrelated_approved_transfer() {
        let now = Instant::now();
        let mut tracker = Downloads::default();
        let denied = workflow_url();
        let accepted = u("https://workflow.pidailey.workers.dev/other");
        assert!(!tracker.requested(Some(Service::Workflow), true, &denied, now));
        assert!(tracker.arm(Service::Workflow, now));
        assert!(tracker.requested(Some(Service::Workflow), true, &accepted, now));
        tracker.finished(&denied, false);
        assert!(tracker.active.is_some());
        assert_eq!(tracker.failed, 0);
        tracker.finished(&accepted, true);
        assert_eq!(tracker.completed, 1);
    }

    #[test]
    fn rejected_tracking_bounded_and_never_releases_overflow() {
        let now = Instant::now();
        let mut tracker = Downloads::default();
        for _ in 0..=REJECTED_LIMIT {
            assert!(!tracker.requested(Some(Service::Workflow), true, &u("data:text/plain,hi"), now));
        }
        assert!(!tracker.rejected_overflow);
        assert!(tracker.rejected.is_empty());
        let url = workflow_url();
        for _ in 0..=REJECTED_LIMIT {
            assert!(!tracker.requested(Some(Service::Workflow), true, &url, now));
        }
        assert_eq!(tracker.rejected.len(), REJECTED_LIMIT);
        assert!(tracker.rejected_overflow);
        assert!(!tracker.arm(Service::Workflow, now));
        assert!(tracker.summary(now).contains("Too many unmatched"));
        for _ in 0..REJECTED_LIMIT {
            tracker.finished(&url, false);
        }
        assert!(tracker.rejected.is_empty());
        assert!(!tracker.arm(Service::Workflow, now));
    }

}
