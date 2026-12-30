use tauri::Url;

const WORKFLOW: &str = "https://workflow.pidailey.workers.dev/";
const CONSOLE: &str = "https://console.pidailey.workers.dev/";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Service {
    Workflow,
    Console,
}

impl Service {
    pub fn url(self) -> Url {
        Url::parse(match self {
            Self::Workflow => WORKFLOW,
            Self::Console => CONSOLE,
        })
        .expect("fixed Pidailey origin is valid")
    }

    pub fn from_url(url: &Url) -> Option<Self> {
        if !safe_https(url) {
            return None;
        }
        match url.host_str()? {
            "workflow.pidailey.workers.dev" => Some(Self::Workflow),
            "console.pidailey.workers.dev" => Some(Self::Console),
            _ => None,
        }
    }
}

// Allow only the packaged loading page in the independent splash window.
pub fn startup_url(url: &Url) -> bool {
    url.path() == "/splash.html"
        && url.query().is_none()
        && url.fragment().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && ((url.scheme() == "tauri" && url.host_str() == Some("localhost"))
            || (matches!(url.scheme(), "http" | "https") && url.host_str() == Some("tauri.localhost")))
}

fn safe_https(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str().is_some()
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
}

fn auth_key(key: &str) -> bool {
    matches!(key.to_ascii_lowercase().as_str(),
        "access_token" | "refresh_token" | "id_token" | "token" | "code"
        | "code_verifier" | "code_challenge" | "client_id" | "client_secret"
        | "redirect_uri" | "response_type" | "authorization" | "session_uri"
        | "session_token" | "oauth_token" | "oauth_verifier" | "state")
}

fn is_authorization_navigation(url: &Url) -> bool {
    let Some(host) = url.host_str() else { return false };
    let path = url.path().to_ascii_lowercase();
    // Current managed OAuth links have an opaque credential-like handle in
    // the path (/link/ln_... or /link/lk_...), no query at all. Their callback
    // is bound to the exact original webview's authenticated session.
    host == "connect.composio.dev"
        || host == "accounts.google.com"
        || path.contains("/oauth")
        || path.contains("/auth/callback")
        || path.contains("/social-link/callback")
        || url.query_pairs().any(|(key, _)| auth_key(&key))
        || url.fragment().is_some_and(|fragment| {
            // Interpret form-encoded fragments as well as plain fragments.
            // Do not export an encoded OAuth key by misclassifying it as a link.
            let mut fragment_url = url.clone();
            fragment_url.set_query(Some(fragment));
            fragment_url.query_pairs().any(|(key, _)| auth_key(&key))
        })
}

/// Only trusted Pidailey HTTPS origins may be top-level webview destinations.
/// This separate function handles rejected navigation and target=_blank:
/// browsers may see a user-requested safe HTTPS URL, never native schemes,
/// credential links or a stale webview-bound OAuth callback.
pub fn external_destination(url: &Url, service: Service, popup: bool) -> Option<Url> {
    if !safe_https(url) {
        return None;
    }
    if is_authorization_navigation(url) {
        return Some(service.url());
    }
    // Current website external anchors intentionally use target=_blank.
    // A generic top-level redirect (or a reported iframe navigation) is
    // not proof of a user click. Refuse it quietly rather than launching an
    // external browser or leaving the app's contracted HTTPS origins.
    if popup { Some(url.clone()) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(url: &str) -> Url { Url::parse(url).unwrap() }

    #[test]
    fn restricts_native_origins_exactly() {
        assert_eq!(Service::from_url(&parse(WORKFLOW)), Some(Service::Workflow));
        assert_eq!(Service::from_url(&parse(CONSOLE)), Some(Service::Console));
        assert_eq!(Service::from_url(&parse("https://workflow.pidailey.workers.dev:443/path?q=1")), Some(Service::Workflow));
        for url in [
            "https://workflow.pidailey.workers.dev.spoof.example/",
            "https://workflow.pidailey.workers.dev@example.org/",
            "https://user@console.pidailey.workers.dev/",
            "https://console.pidailey.workers.dev:444/",
            "https://console.pidailey.workers.dev./",
            "http://workflow.pidailey.workers.dev/",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,hi",
            "tauri://localhost",
            "blob:https://workflow.pidailey.workers.dev/object",
        ] { assert_eq!(Service::from_url(&parse(url)), None, "{url}"); }
    }

    #[test]
    fn browser_routes_normal_https_but_does_not_export_auth_attempt() {
        let safe = parse("https://dash.cloudflare.com/?project=example");
        assert_eq!(external_destination(&safe, Service::Workflow, true), Some(safe));
        let drive = parse("https://drive.google.com/file/d/example/view");
        assert_eq!(external_destination(&drive, Service::Workflow, true), Some(drive));
        for url in [
            "https://connect.composio.dev/link/ln_synthetic",
            "https://connect.composio.dev/link/lk_synthetic",
            "https://accounts.google.com/o/oauth2/v2/auth",
            "https://workflow.pidailey.workers.dev/api/social-link/callback?session_uri=synthetic",
            "https://example.org/authorize?code_challenge=synthetic",
            "https://example.org/redirect?%73tate=synthetic",
            "https://example.org/redirect#access_token=synthetic",
            "https://example.org/redirect#%61ccess_token=synthetic",
        ] {
            for popup in [false, true] {
                assert_eq!(external_destination(&parse(url), Service::Workflow, popup), Some(Service::Workflow.url()));
            }
        }
        assert_eq!(external_destination(&parse("https://connect.composio.dev/link/ln_synthetic"), Service::Console, false), Some(Service::Console.url()));
    }

    #[test]
    fn avoids_external_native_schemes_credentials_nonstandard_ports_and_preview_popups() {
        for url in ["file:///etc/passwd", "mailto:a@example.org", "intent://launch", "pidailey://workflow", "pidailey://console", "javascript:alert(1)", "https://user:synthetic@example.org/", "https://example.org:8443/", "http://example.org/"] {
            assert_eq!(external_destination(&parse(url), Service::Console, true), None);
        }
        let preview = parse("https://drive.google.com/file/d/example/preview");
        assert_eq!(external_destination(&preview, Service::Workflow, false), None);
        assert_eq!(external_destination(&preview, Service::Workflow, true), Some(preview));
        assert_eq!(external_destination(&parse("https://example.org/programmatic-redirect"), Service::Workflow, false), None);
    }
}


#[cfg(test)]
mod startup_url_tests {
    use super::*;
    #[test] fn packaged_splash_only() {
        for value in ["tauri://localhost/splash.html", "http://tauri.localhost/splash.html", "https://tauri.localhost/splash.html"] {
            assert!(startup_url(&Url::parse(value).unwrap()));
        }
        for value in ["https://workflow.pidailey.workers.dev/splash.html", "https://tauri.localhost.evil.test/splash.html", "http://tauri.localhost/splash.html?code=abc", "tauri://localhost/index.html", "tauri://localhost/splash.html#secret", "http://user@tauri.localhost/splash.html", "http://tauri.localhost:8080/splash.html"] {
            assert!(!startup_url(&Url::parse(value).unwrap()));
        }
    }
}
