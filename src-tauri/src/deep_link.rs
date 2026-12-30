//! Fixed native-only deep link dispatch. No raw URL, arguments or working
//! directory are forwarded to any WebView, stored, logged or broadcast.
use crate::{desktop_actions, shell_policy::Service};
use std::{ffi::OsStr, sync::{Arc, Mutex}};

fn fixed(raw:&str)->Option<Service>{
    // The external OS entry point is narrower than the internal destination
    // parser: exactly the two advertised forms, not variants with a slash.
    if !matches!(raw,"pidailey://workflow"|"pidailey://console"){return None}
    desktop_actions::parse_deep_link(raw).map(|d|d.service())
}

/// Exact OS argument vector including executable. Ignore the executable
/// value completely; never inspect argv[0] as a route or use cwd.
pub fn argv<A:AsRef<OsStr>>(args:&[A])->Option<Service>{
    if args.len()!=2{return None}
    fixed(args[1].as_ref().to_str()?)
}
/// Tauri macOS RunEvent::Opened already parses the native URL. Accept a
/// single canonical fixed destination; no guarantee of the original spelling
/// before OS/URL normalization is inferred.
#[cfg(any(target_os="macos",test))]
pub fn opened(urls:&[tauri::Url])->Option<Service>{
    if urls.len()!=1{return None}
    fixed(urls[0].as_str())
}

#[derive(Default)]
struct State { ready:bool, pending:Option<Service> }

/// Holds at most one enum until native main setup is complete. No raw data.
/// Last request before readiness wins; poisoned lock fails closed.
#[derive(Clone,Default)]
pub struct Inbox(Arc<Mutex<State>>);
impl Inbox {
    pub fn offer(&self,destination:Service)->Option<Service>{
        let Ok(mut state)=self.0.lock()else{return None};
        if state.ready{Some(destination)}else{state.pending=Some(destination);None}
    }
    /// Called once from the native main thread after main, tray, window
    /// policy and connection state are installed.
    pub fn ready(&self)->Option<Service>{
        let Ok(mut state)=self.0.lock()else{return None};
        if state.ready{return None}
        state.ready=true;state.pending.take()
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn exact_single_arg_only(){
        assert_eq!(argv(&["exe","pidailey://workflow"]),Some(Service::Workflow));
        assert_eq!(argv(&["exe","pidailey://console"]),Some(Service::Console));
        for args in [
            vec!["exe"],vec!["pidailey://workflow"],vec!["exe","--autostart"],
            vec!["exe","pidailey://workflow/"],vec!["exe","pidailey://console/"],
            vec!["exe","pidailey://workflow?run=x"],vec!["exe","pidailey://console#x"],
            vec!["exe","pidailey://%77orkflow"],vec!["exe","pidailey://workflow.evil.invalid"],
            vec!["exe","pidailey://user@workflow"],vec!["exe","pidailey://workflow:443"],
            vec!["exe","pidailey://workflow","pidailey://console"],
            vec!["exe","pidailey://workflow","--autostart"],vec!["exe","https://workflow.pidailey.workers.dev/"],
            vec!["exe","pidailey://WORKFLOW"],vec!["exe"," pidailey://workflow"],
            vec!["exe","pidailey://workflow/../../console"],vec!["exe","pidailey://workflow\n"]
        ] {assert_eq!(argv(&args),None)}
    }
    #[test]
    fn only_one_canonical_opened_url(){
        let u=|s:&str|tauri::Url::parse(s).unwrap();
        assert_eq!(opened(&[u("pidailey://workflow")]),Some(Service::Workflow));
        assert_eq!(opened(&[u("pidailey://console")]),Some(Service::Console));
        assert_eq!(opened(&[]),None);
        assert_eq!(opened(&[u("pidailey://workflow"),u("pidailey://console")]),None);
        for url in ["pidailey://workflow/","pidailey://workflow?","pidailey://workflow#","pidailey://workflow/path",
                    "pidailey://user@workflow","pidailey://workflow:42","file:///tmp/example",
                    "https://workflow.pidailey.workers.dev/"]{
            assert_eq!(opened(&[u(url)]),None);
        }
    }
    #[test]
    fn inbox_before_ready_holds_only_latest(){
        let q=Inbox::default();
        assert_eq!(q.offer(Service::Workflow),None);
        assert_eq!(q.offer(Service::Console),None);
        assert_eq!(q.ready(),Some(Service::Console));
        assert_eq!(q.ready(),None);
        assert_eq!(q.offer(Service::Workflow),Some(Service::Workflow));
    }
    #[cfg(unix)]
    #[test]
    fn non_unicode_args_never_route(){
        use std::os::unix::ffi::OsStrExt;
        let malformed=OsStr::from_bytes(b"pidailey://workflow\xff");
        assert_eq!(argv(&[OsStr::new("exe"),malformed]),None);
    }
}
