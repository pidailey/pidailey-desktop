use tauri::Url;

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

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn exact_bundled_splash_only(){
        for url in ["tauri://localhost/splash.html","http://tauri.localhost/splash.html","https://tauri.localhost/splash.html"] {assert!(startup_url(&Url::parse(url).unwrap()));}
        for url in ["https://workflow.pidailey.workers.dev/","http://tauri.localhost/splash.html?x=1","tauri://localhost/splash.html#x","https://tauri.localhost.evil.test/splash.html","http://tauri.localhost:80/splash.html?x=1","tauri://localhost/workflow-local.html"] {assert!(!startup_url(&Url::parse(url).unwrap()));}
    }
}
