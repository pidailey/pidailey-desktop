//! Read-only native updater preflight. This build has no installer backend.
//! Do not turn a metadata pin into authority to download or install an update.
//! The trust policy is compiled into the application, not read from a mutable
//! user file, webview, environment variable, or network response.
use serde::Deserialize;
use std::sync::OnceLock;

const POLICY: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../native-updates/trust.json"));
const MAX_POLICY_BYTES: usize = 16 * 1024;

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Pin {
    Digest(String),
    Null(()),
}

impl Pin {
    fn valid(&self) -> bool {
        matches!(self, Self::Digest(s) if s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
    }
    fn absent(&self) -> bool { matches!(self, Self::Null(())) }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    schema: u8,
    enabled: bool,
    manifest_public_key_sha256: Pin,
    authenticode_certificate_sha256: Pin,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Trust {
    Disabled,
    PinsDeclared,
    Invalid,
}

fn preflight(policy: &str) -> Trust {
    if policy.len() > MAX_POLICY_BYTES { return Trust::Invalid; }
    let Ok(p) = serde_json::from_str::<Policy>(policy) else { return Trust::Invalid; };
    if p.schema != 1 { return Trust::Invalid; }
    let both = p.manifest_public_key_sha256.valid() && p.authenticode_certificate_sha256.valid();
    let neither = p.manifest_public_key_sha256.absent() && p.authenticode_certificate_sha256.absent();
    match (p.enabled, both, neither) {
        (false, true, _) | (false, _, true) => Trust::Disabled,
        (true, true, _) => Trust::PinsDeclared,
        _ => Trust::Invalid,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Distribution {
    WindowsPackaged,
    WindowsUnpackaged,
    WindowsUnknown,
    Other,
}

#[cfg(windows)]
fn distribution() -> Distribution {
    // GetCurrentPackageFullName first reports the UTF-16 buffer length on a
    // package-identity process. Never read or display the package name, and
    // do not mistake package identity for verified Microsoft Store provenance.
    // https://learn.microsoft.com/windows/win32/api/appmodel/nf-appmodel-getcurrentpackagefullname
    const ERROR_INSUFFICIENT_BUFFER: i32 = 122;
    const APPMODEL_ERROR_NO_PACKAGE: i32 = 15700;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentPackageFullName(length: *mut u32, name: *mut u16) -> i32;
    }
    let mut length = 0u32;
    // SAFETY: Windows explicitly permits a null name with zero buffer length.
    // The only writable pointer is a live initialized u32, used synchronously.
    let result = unsafe { GetCurrentPackageFullName(&mut length, std::ptr::null_mut()) };
    match result {
        ERROR_INSUFFICIENT_BUFFER if length > 1 => Distribution::WindowsPackaged,
        APPMODEL_ERROR_NO_PACKAGE => Distribution::WindowsUnpackaged,
        _ => Distribution::WindowsUnknown,
    }
}
#[cfg(not(windows))]
fn distribution() -> Distribution { Distribution::Other }

fn status_text(trust: Trust, distribution: Distribution) -> String {
    let channel = match distribution {
        Distribution::WindowsPackaged =>
            "Windows package identity detected. Updates are managed by its distribution channel, not by this app. Package identity alone does not prove Store origin.",
        Distribution::WindowsUnpackaged =>
            "Unpackaged Windows application. This build cannot install native updates.",
        Distribution::WindowsUnknown =>
            "Windows package identity could not be verified. In-app update installation is unavailable.",
        Distribution::Other =>
            "This build cannot install native updates on this platform. Use your approved distribution channel.",
    };
    let trust = match trust {
        Trust::Disabled => "Standalone signed-update trust: disabled.",
        Trust::PinsDeclared => "Standalone signed-update pins declared, but the installation backend is unavailable. No installer is trusted by this preflight.",
        Trust::Invalid => "Standalone signed-update policy invalid or incomplete. Update installation blocked.",
    };
    format!("Native app updates: managed outside this app.\n{channel}\n{trust}\nWebsite refreshes are independent; they do not replace the installed app.\n\nRecovery: keep a previously verified installer from your approved distribution channel and save your work before updating. No automatic download, downgrade, repair or rollback is performed by this build.")
}

pub(super) fn summary() -> String {
    static SUMMARY: OnceLock<String> = OnceLock::new();
    SUMMARY.get_or_init(|| status_text(preflight(POLICY), distribution())).clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_preview_trust_is_disabled() {
        assert_eq!(preflight(POLICY), Trust::Disabled);
        assert!(summary().contains("managed outside this app"));
    }
    #[test]
    fn disabled_and_pinned_schemas_are_distinct() {
        let d = "a".repeat(64);
        let p = |enabled| format!(r#"{{"schema":1,"enabled":{enabled},"manifest_public_key_sha256":"{d}","authenticode_certificate_sha256":"{d}"}}"#);
        assert_eq!(preflight(&p(false)), Trust::Disabled);
        assert_eq!(preflight(&p(true)), Trust::PinsDeclared);
    }
    #[test]
    fn rejects_malformed_or_incomplete_policy() {
        let fixtures = [
            r#"{}"#,
            r#"{"schema":1,"enabled":false,"manifest_public_key_sha256":null}"#,
            r#"{"schema":1,"enabled":true,"manifest_public_key_sha256":null,"authenticode_certificate_sha256":null}"#,
            r#"{"schema":1,"enabled":false,"manifest_public_key_sha256":null,"authenticode_certificate_sha256":"a"}"#,
            r#"{"schema":true,"enabled":false,"manifest_public_key_sha256":null,"authenticode_certificate_sha256":null}"#,
            r#"{"schema":2,"enabled":false,"manifest_public_key_sha256":null,"authenticode_certificate_sha256":null}"#,
            r#"{"schema":1,"enabled":false,"enabled":true,"manifest_public_key_sha256":null,"authenticode_certificate_sha256":null}"#,
            r#"{"schema":1,"enabled":false,"manifest_public_key_sha256":null,"authenticode_certificate_sha256":null,"url":"https://untrusted.invalid/"}"#,
        ];
        for f in fixtures { assert_eq!(preflight(f), Trust::Invalid, "{f}"); }
        assert_eq!(preflight(&" ".repeat(MAX_POLICY_BYTES + 1)), Trust::Invalid);
        assert_eq!(preflight(&format!(r#"{{"schema":1,"enabled":true,"manifest_public_key_sha256":"{}","authenticode_certificate_sha256":"{}"}}"#, "A".repeat(64), "a".repeat(64))), Trust::Invalid);
    }
    #[test]
    fn no_trust_or_channel_claims_installation_or_store_origin() {
        for trust in [Trust::Disabled, Trust::PinsDeclared, Trust::Invalid] {
            for channel in [Distribution::WindowsPackaged, Distribution::WindowsUnpackaged, Distribution::WindowsUnknown, Distribution::Other] {
                let s = status_text(trust, channel);
                assert!(s.contains("managed outside this app"));
                assert!(s.contains("No automatic download, downgrade, repair or rollback"));
                assert!(!s.contains("ready to install"));
                if channel == Distribution::WindowsPackaged {
                    assert!(s.contains("does not prove Store origin"));
                }
            }
        }
    }
}
