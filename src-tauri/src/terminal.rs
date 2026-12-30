//! Native, user-initiated launcher for the separately installed Pidailey SDK.
//! The webview supplies neither paths nor arguments.
use std::{env, io, path::{Path, PathBuf}};
#[cfg(target_os = "windows")]
const SDK: &[&str] = &["pidailey.exe", "pidailey-workflow.exe"];
#[cfg(not(target_os = "windows"))]
const SDK: &[&str] = &["pidailey", "pidailey-workflow"];
fn resolve_program(names: &[&str], dirs: impl IntoIterator<Item = PathBuf>, mut usable: impl FnMut(&Path) -> bool) -> Option<PathBuf> {
    let dirs: Vec<_> = dirs.into_iter().filter(|p| p.is_absolute()).collect();
    names.iter().find_map(|name| dirs.iter().find_map(|dir| {
        let path = dir.join(name);
        usable(&path).then_some(path)
    }))
}
fn executable(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else { return false };
    if !metadata.is_file() { return false }
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; metadata.permissions().mode() & 0o111 != 0 }
    #[cfg(not(unix))] { true }
}
pub fn installed_sdk_path() -> Option<PathBuf> { find_program(SDK) }
fn find_program(names: &[&str]) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    resolve_program(names, env::split_paths(&path), executable)
}
#[cfg(any(target_os = "windows", target_os = "linux"))]
fn local_sdk() -> io::Result<PathBuf> {
    find_program(SDK).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound,
        "Pidailey SDK was not found on PATH. Install the SDK separately or add its executable directory to PATH, then restart the desktop app."))
}
#[cfg(target_os = "windows")]
pub fn open_sdk_terminal() -> io::Result<()> {
    windows_console::launch(&local_sdk()?)
}
#[cfg(target_os = "windows")]
mod windows_console {
    use std::{ffi::c_void, io, mem, os::windows::ffi::OsStrExt, path::Path, ptr};
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    type Handle = *mut c_void;
    #[repr(C)]
    struct StartupInfoW {
        cb: u32, reserved: *mut u16, desktop: *mut u16, title: *mut u16,
        x: u32, y: u32, x_size: u32, y_size: u32, x_chars: u32, y_chars: u32,
        fill_attribute: u32, flags: u32, show_window: u16, reserved2_size: u16,
        reserved2: *mut u8, stdin: Handle, stdout: Handle, stderr: Handle,
    }
    #[repr(C)]
    struct ProcessInformation { process: Handle, thread: Handle, process_id: u32, thread_id: u32 }
    #[link(name = "kernel32")]
    extern "system" {
        #[link_name = "CreateProcessW"]
        fn create_process(app: *const u16, command: *mut u16, process_security: *mut c_void,
            thread_security: *mut c_void, inherit_handles: i32, creation_flags: u32,
            environment: *mut c_void, current_directory: *const u16,
            startup_info: *mut StartupInfoW, process_info: *mut ProcessInformation) -> i32;
        #[link_name = "CloseHandle"] fn close_handle(handle: Handle) -> i32;
    }
    pub(super) fn launch(path: &Path) -> io::Result<()> {
        let mut app: Vec<u16> = path.as_os_str().encode_wide().collect();
        if !path.is_absolute() || app.contains(&0) || app.contains(&34) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Invalid SDK path"));
        }
        let mut command = Vec::with_capacity(app.len() + 3);
        command.push(34);
        command.extend_from_slice(&app);
        command.extend_from_slice(&[34, 0]);
        app.push(0);
        let home = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from)
            .filter(|p| p.is_absolute() && p.is_dir()).and_then(|p| {
                let mut wide: Vec<u16> = p.as_os_str().encode_wide().collect();
                if wide.contains(&0) { return None }
                wide.push(0); Some(wide)
            });
        let cwd = home.as_ref().map_or(ptr::null(), |v| v.as_ptr());
        let mut startup: StartupInfoW = unsafe { mem::zeroed() };
        startup.cb = mem::size_of::<StartupInfoW>() as u32;
        let mut info: ProcessInformation = unsafe { mem::zeroed() };
        let ok = unsafe { create_process(app.as_ptr(), command.as_mut_ptr(), ptr::null_mut(),
            ptr::null_mut(), 0, CREATE_NEW_CONSOLE, ptr::null_mut(), cwd, &mut startup, &mut info) };
        if ok == 0 { return Err(io::Error::last_os_error()) }
        unsafe { let _ = close_handle(info.thread); let _ = close_handle(info.process); }
        Ok(())
    }
    #[cfg(test)] mod tests {
        use super::*;
        #[test] fn win32_abi_sizes_match_documented_layout() {
            if mem::size_of::<usize>() == 8 {
                assert_eq!(mem::size_of::<StartupInfoW>(), 104);
                assert_eq!(mem::size_of::<ProcessInformation>(), 24);
            } else {
                assert_eq!(mem::size_of::<StartupInfoW>(), 68);
                assert_eq!(mem::size_of::<ProcessInformation>(), 16);
            }
        }
    }
}
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn spawn_native(mut command: std::process::Command) -> io::Result<()> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let _ = std::thread::Builder::new().name("pidailey-terminal".into()).spawn(move || {
        match command.spawn() {
            Ok(mut child) => { let _ = tx.send(Ok(())); let _ = child.wait(); }
            Err(error) => { let _ = tx.send(Err(error)); }
        }
    })?;
    rx.recv().unwrap_or_else(|_| Err(io::Error::new(io::ErrorKind::Other, "Could not start the terminal process")))
}
#[cfg(target_os = "macos")]
const TERMINAL_SCRIPT: &str = r#"on run argv
    set sdkCommand to quoted form of (item 1 of argv)
    tell application "Terminal"
        activate
        do script sdkCommand
    end tell
end run"#;
#[cfg(target_os = "macos")]
pub fn open_sdk_terminal() -> io::Result<()> {
    let sdk = find_program(SDK).unwrap_or_else(|| PathBuf::from("pidailey"));
    let mut cmd = std::process::Command::new("/usr/bin/osascript");
    cmd.arg("-e").arg(TERMINAL_SCRIPT).arg(sdk)
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    spawn_native(cmd)
}
#[cfg(target_os = "linux")]
const TERMINALS: &[(&str, &[&str])] = &[
    ("gnome-terminal", &["--"]), ("konsole", &["-e"]),
    ("xfce4-terminal", &["--execute"]), ("xterm", &["-e"]),
    ("kitty", &[]), ("alacritty", &["-e"]),
];
#[cfg(target_os = "linux")]
pub fn open_sdk_terminal() -> io::Result<()> {
    let sdk = local_sdk()?;
    let mut failure = None;
    for &(name, args) in TERMINALS {
        if let Some(terminal) = find_program(&[name]) {
            let mut command = std::process::Command::new(terminal);
            command.args(args).arg(&sdk);
            if let Some(home) = env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute() && p.is_dir()) {
                command.current_dir(home);
            }
            match spawn_native(command) { Ok(()) => return Ok(()), Err(error) => failure = Some(error) }
        }
    }
    Err(failure.unwrap_or_else(|| io::Error::new(io::ErrorKind::NotFound, "No supported native terminal was found on PATH")))
}
#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub fn open_sdk_terminal() -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "Native SDK terminal is not supported on this platform"))
}
#[cfg(test)] mod tests {
    use super::*;
    fn root() -> PathBuf {
        #[cfg(windows)] { PathBuf::from(r"C:\example") }
        #[cfg(not(windows))] { PathBuf::from("/example") }
    }
    #[test] fn only_absolute_path_components_are_considered() {
        let dirs = [PathBuf::from(""), PathBuf::from("."), PathBuf::from("relative"), root()];
        let mut inspected = Vec::new();
        let result = resolve_program(&["pidailey"], dirs, |p| { inspected.push(p.to_owned()); true });
        assert_eq!(result, Some(root().join("pidailey")));
        assert_eq!(inspected, [root().join("pidailey")]);
    }
    #[test] fn canonical_command_precedes_legacy_alias() {
        let first = root().join("first");
        let second = root().join("second & % space");
        let alias = first.join("pidailey-workflow");
        let canonical = second.join("pidailey");
        let result = resolve_program(&["pidailey", "pidailey-workflow"], [first, second], |p| p == alias.as_path() || p == canonical.as_path());
        assert_eq!(result, Some(canonical));
    }
    #[test] fn missing_sdk_never_resolves_working_directory() {
        let result = resolve_program(&["pidailey"], [PathBuf::from(".")], |_| panic!("working directory must not be inspected"));
        assert_eq!(result, None);
    }
}
