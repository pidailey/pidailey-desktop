//! Native-only local SDK terminal (Linux preview). No webview input, credential
//! transfer, server token, general HTTP proxy, shell, or filesystem socket.
//! The provider must be wired to fresh authoritative native account checks and
//! creator/account-scoped local reads. Other platforms fail closed.
use std::io;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VerifiedSdkIdentity {
    pub account_id: String,
    pub access: String,
    pub revision: u64,
    pub generation: u64,
    pub status: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct LocalRunSummary {
    pub run_id: String,
    pub graph: String,
    pub title: String,
    pub state: String,
    pub revision: u64,
    pub execution_mode: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct LocalStageSummary {
    pub id: String,
    pub agent: String,
    pub state: String,
    pub attempt: u32,
}
#[derive(Debug, Clone, Serialize)]
pub struct LocalRunStatus {
    pub run: LocalRunSummary,
    pub stages: Vec<LocalStageSummary>,
}

/// Native trusted adapter only. Implementations MUST check the currently
/// verified authenticated desktop session and return only its own local runs.
/// No account data supplied by the CLI is accepted as authority. A response
/// is released only if fresh checks bracketing the read still match.
pub trait LocalSdkProvider: Send + 'static {
    fn fresh_identity(&mut self) -> io::Result<VerifiedSdkIdentity>;
    fn local_runs(&mut self, current: &VerifiedSdkIdentity) -> io::Result<Vec<LocalRunSummary>>;
    fn local_status(&mut self, current: &VerifiedSdkIdentity, run_id: &str) -> io::Result<Option<LocalRunStatus>>;
}

fn valid_id(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
fn safe_label(value: &str, max: usize) -> bool {
    !value.is_empty() && value.chars().count() <= max && value.chars().all(|c| !c.is_control() && !matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
}
fn valid_identity(value: &VerifiedSdkIdentity) -> bool {
    valid_id(&value.account_id, 128) && value.status == "approved" && matches!(value.access.as_str(), "full" | "read_only") && (1..=9_007_199_254_740_991).contains(&value.revision) && (1..=9_007_199_254_740_991).contains(&value.generation)
}
fn valid_run(value: &LocalRunSummary) -> bool {
    valid_id(&value.run_id, 100) && value.execution_mode == "local" && safe_label(&value.graph, 200) && safe_label(&value.title, 200) && safe_label(&value.state, 200) && (1..=9_007_199_254_740_991).contains(&value.revision)
}
fn valid_rows(value: &[LocalRunSummary]) -> bool {
    let mut ids = std::collections::HashSet::new();
    value.len() <= 100 && value.iter().all(|row| valid_run(row) && ids.insert(row.run_id.as_str()))
}
fn valid_status(value: &LocalRunStatus, expected: &str) -> bool {
    let mut ids = std::collections::HashSet::new();
    valid_run(&value.run) && value.run.run_id == expected && value.stages.len() <= 128 && value.stages.iter().all(|row| {
        safe_label(&row.id, 100) && safe_label(&row.agent, 100) && safe_label(&row.state, 100) && row.attempt <= i32::MAX as u32 && ids.insert(row.id.as_str())
    })
}
fn denied() -> io::Error { io::Error::new(io::ErrorKind::PermissionDenied, "Local SDK session unavailable or expired") }
fn unavailable() -> io::Error { io::Error::new(io::ErrorKind::Unsupported, "Secure local SDK launch unavailable on this device") }

/// Side-effect-free prerequisite check. Does not start a process, inspect
/// an account, or claim that the installed SDK supports the IPC handshake.
#[cfg(target_os = "linux")]
pub fn local_sdk_launch_available(sdk: &std::path::Path) -> bool {
    linux::available(sdk)
}
#[cfg(not(target_os = "linux"))]
pub fn local_sdk_launch_available(_sdk: &std::path::Path) -> bool { false }

/// Bundled receiver prerequisites: no separately installed SDK is required.
/// The exact receiver bytes are compiled into the app; there is no script path
/// argument and no interpreter choice from the webview or SDK invocation.
#[cfg(target_os = "linux")]
pub fn bundled_local_sdk_launch_available() -> bool { linux::bundled_available() }
#[cfg(not(target_os = "linux"))]
pub fn bundled_local_sdk_launch_available() -> bool { false }

#[cfg(target_os = "linux")]
pub fn open_bundled_local_sdk_terminal<P: LocalSdkProvider>(provider: P) -> io::Result<()> { linux::open_bundled(provider) }
#[cfg(not(target_os = "linux"))]
pub fn open_bundled_local_sdk_terminal<P: LocalSdkProvider>(_provider: P) -> io::Result<()> { Err(unavailable()) }

/// Call only from the trusted native control after explicit user action.
/// `sdk` must be the previously resolved installed Pidailey SDK executable,
/// never a path or argument supplied by a webview. Call from a worker thread:
/// the result waits for the real SDK child's one-use handshake (45s grant, 60s total).
#[cfg(target_os = "linux")]
pub fn open_local_sdk_terminal<P: LocalSdkProvider>(sdk: &std::path::Path, provider: P) -> io::Result<()> {
    linux::open(sdk, provider)
}
#[cfg(not(target_os = "linux"))]
pub fn open_local_sdk_terminal<P: LocalSdkProvider>(_sdk: &std::path::Path, _provider: P) -> io::Result<()> {
    Err(unavailable())
}

#[cfg(target_os = "windows")]
#[path = "sdk_handoff_windows.rs"]
mod windows_handoff;

/// Windows direct bundled Python path, resolved and manifest-verified by
/// trusted native app code; never a webview/CLI-selected executable.
#[cfg(target_os = "windows")]
pub fn windows_local_sdk_launch_available(verified_python: &std::path::Path) -> bool {
    windows_handoff::available(verified_python)
}
#[cfg(not(target_os = "windows"))]
pub fn windows_local_sdk_launch_available(_verified_python: &std::path::Path) -> bool { false }
#[cfg(target_os = "windows")]
pub fn open_windows_local_sdk_terminal<P: LocalSdkProvider>(verified_python: &std::path::Path, provider: P) -> io::Result<()> {
    windows_handoff::open(verified_python, provider)
}
#[cfg(not(target_os = "windows"))]
pub fn open_windows_local_sdk_terminal<P: LocalSdkProvider>(_verified_python: &std::path::Path, _provider: P) -> io::Result<()> { Err(unavailable()) }

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::{
        env, fs::{self, File, OpenOptions}, io::{BufRead, BufReader, Seek, SeekFrom, Write},
        os::fd::{AsRawFd, FromRawFd}, os::unix::{fs::{MetadataExt, OpenOptionsExt}, net::UnixStream, process::CommandExt},
        path::{Path, PathBuf}, process::{Child, Command, Stdio}, sync::mpsc, time::{Duration, Instant},
    };
    use std::ffi::{c_char, c_int, c_uint, c_ulong, CStr};
    use serde_json::{json, Value};
    const SOCKET_FD: i32 = 10;
    const PTY_MASTER_FD: i32 = 11;
    const RECEIVER_FD: i32 = 12;
    const RECEIVER: &[u8] = include_bytes!("sdk_handoff_receiver.py");
    const MFD_CLOEXEC: c_uint = 1;
    const MFD_ALLOW_SEALING: c_uint = 2;
    const F_DUPFD_CLOEXEC: c_int = 1030;
    const F_ADD_SEALS: c_int = 1033;
    const F_GET_SEALS: c_int = 1034;
    // F_SEAL_SEAL | F_SEAL_SHRINK | F_SEAL_GROW | F_SEAL_WRITE
    const ALL_SEALS: c_int = 15;
    const MAX_REQUEST: usize = 2048;
    const MAX_RESPONSE: usize = 64 * 1024;
    const GRANT_TTL: Duration = Duration::from_secs(45);
    const SESSION_TTL: Duration = Duration::from_secs(900);
    const O_RDWR: c_int = 2;
    const O_NOCTTY: c_int = 0o400;
    const O_CLOEXEC: c_int = 0o2000000;
    const O_NOFOLLOW: c_int = 0o400000;
    const F_SETFD: c_int = 2;
    const TIOCSCTTY: c_ulong = 0x540e;
    extern "C" {
        fn posix_openpt(flags: c_int) -> c_int;
        fn grantpt(fd: c_int) -> c_int;
        fn unlockpt(fd: c_int) -> c_int;
        fn ptsname_r(fd: c_int, buffer: *mut c_char, size: usize) -> c_int;
        fn dup2(old: c_int, new: c_int) -> c_int;
        fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
        fn setsid() -> c_int;
        fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
        fn geteuid() -> c_uint;
        fn getuid() -> c_uint;
        fn memfd_create(name: *const c_char, flags: c_uint) -> c_int;
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Request {
        v: u8,
        seq: u32,
        op: String,
        pid: Option<u32>,
        run_id: Option<String>,
    }
    impl Request {
        fn check(&self, seq: u32, pid: u32) -> bool {
            if self.v != 1 || self.seq != seq { return false }
            if seq == 0 { return self.op == "hello" && self.pid == Some(pid) && self.run_id.is_none() }
            if self.pid.is_some() { return false }
            match self.op.as_str() {
                "identity" | "list" | "quit" => self.run_id.is_none(),
                "status" => self.run_id.as_deref().is_some_and(|id| valid_id(id, 100)),
                _ => false,
            }
        }
    }

    // Only the direct native child obtains this fd on exec. The child's
    // Python receiver checks Linux SO_PEERCRED + parent PID/effective UID.
    // Never create a named listening socket or use environment secrets.
    fn inherit_fd(source: i32, target: i32) -> io::Result<()> {
        if unsafe { dup2(source, target) } < 0 || unsafe { fcntl(target, F_SETFD, 0 as c_int) } < 0 {
            return Err(io::Error::last_os_error())
        }
        Ok(())
    }

    fn duplicate_high(source: i32) -> io::Result<File> {
        // Distinct CLOEXEC sources above all fixed target descriptor numbers;
        // no dup2 ordering alias if the allocator initially used fd10/12.
        let fd = unsafe { fcntl(source, F_DUPFD_CLOEXEC, 32 as c_int) };
        if fd < 0 { return Err(unavailable()) }
        Ok(unsafe { File::from_raw_fd(fd) })
    }
    fn sealed_receiver(bytes:&[u8]) -> io::Result<File> {
        if bytes.is_empty() || bytes.len() > 32 * 1024 { return Err(unavailable()) }
        let fd = unsafe { memfd_create(b"pidailey-sdk-receiver\0".as_ptr().cast(), MFD_CLOEXEC | MFD_ALLOW_SEALING) };
        if fd < 0 { return Err(unavailable()) }
        let mut file = unsafe { File::from_raw_fd(fd) };
        file.write_all(bytes)?;
        file.seek(SeekFrom::Start(0))?;
        if unsafe { fcntl(fd, F_ADD_SEALS, ALL_SEALS) } != 0 || unsafe { fcntl(fd, F_GET_SEALS) } != ALL_SEALS { return Err(unavailable()) }
        Ok(file)
    }
    enum Launch { Installed(PathBuf), Bundled(PathBuf), BundledWrite(PathBuf) }
    fn pty() -> io::Result<(File, File, String)> {
        let fd = unsafe { posix_openpt(O_RDWR | O_NOCTTY | O_CLOEXEC) };
        if fd < 0 { return Err(unavailable()) }
        let master = unsafe { File::from_raw_fd(fd) };
        if unsafe { grantpt(fd) } != 0 || unsafe { unlockpt(fd) } != 0 { return Err(unavailable()) }
        let mut name = [0 as c_char; 128];
        if unsafe { ptsname_r(fd, name.as_mut_ptr(), name.len()) } != 0 { return Err(unavailable()) }
        let name = unsafe { CStr::from_ptr(name.as_ptr()) }.to_str().map_err(|_| unavailable())?.to_owned();
        if !name.strip_prefix("/dev/pts/").is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())) { return Err(unavailable()) }
        let slave = OpenOptions::new().read(true).write(true).custom_flags(O_NOCTTY | O_CLOEXEC | O_NOFOLLOW).open(&name).map_err(|_| unavailable())?;
        Ok((master, slave, name))
    }

    fn verified_exe(path: &Path, system: bool) -> io::Result<PathBuf> {
        if !path.is_absolute() { return Err(unavailable()) }
        let canon = path.canonicalize().map_err(|_| unavailable())?;
        let metadata = fs::metadata(&canon).map_err(|_| unavailable())?;
        let uid = unsafe { geteuid() };
        if !metadata.is_file() || metadata.mode() & 0o111 == 0 || metadata.mode() & 0o022 != 0 || (system && metadata.uid() != 0) || (!system && metadata.uid() != 0 && metadata.uid() != uid) {
            return Err(unavailable())
        }
        Ok(canon)
    }
    fn base_env(cmd: &mut Command, sdk: Option<&Path>) {
        cmd.env_clear();
        // No arbitrary interpreter paths, PYTHONPATH, loader injection, SDK
        // monitoring configuration or inherited authentication material.
        let mut paths = Vec::new();
        if let Some(parent) = sdk.and_then(Path::parent) { paths.push(parent.to_path_buf()) }
        paths.extend([PathBuf::from("/usr/bin"), PathBuf::from("/bin")]);
        if let Ok(path) = env::join_paths(paths) { cmd.env("PATH", path); }
        for key in ["HOME", "LANG", "LC_ALL", "LC_CTYPE"] {
            if let Some(value) = env::var_os(key) { cmd.env(key, value); }
        }
        if let Some(home) = env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute() && p.is_dir()) { cmd.current_dir(home); }
    }
    // xterm's documented -S mode presents an already-created PTY, without
    // using xterm to launch the SDK or to transport the private IPC channel.
    // This deliberately supports only verified system xterm, not arbitrary
    // terminal daemons that may discard inherited fds or reparent children.
    fn launch_window(xterm: &Path, master: &File, name: &str) -> io::Result<Child> {
        launch_window_title(xterm,master,name,"Pidailey Local SDK")
    }
    fn launch_window_title(xterm: &Path, master: &File, name: &str, title:&'static str) -> io::Result<Child> {
        let mut cmd = Command::new(xterm);
        base_env(&mut cmd, None);
        for key in ["DISPLAY", "XAUTHORITY", "XDG_RUNTIME_DIR"] {
            if let Some(value) = env::var_os(key) { cmd.env(key, value); }
        }
        cmd.arg(format!("-S{name}/{PTY_MASTER_FD}"))
            .args(["-T", title, "+l", "-ut", "-xrm", "*allowSendEvents: false"])
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let fd = master.as_raw_fd();
        // Only async-signal-safe libc calls before exec.
        unsafe { cmd.pre_exec(move || inherit_fd(fd, PTY_MASTER_FD)); }
        cmd.spawn().map_err(|_| unavailable())
    }
    fn launch_sdk(launch: &Launch, slave: File, socket: &UnixStream) -> io::Result<Child> {
        let high_socket = duplicate_high(socket.as_raw_fd())?;
        let mut receiver = None;
        let mut cmd = match launch {
            Launch::Installed(sdk) => {
                let mut cmd = Command::new(sdk);
                base_env(&mut cmd, Some(sdk));
                cmd
            }
            Launch::Bundled(python)|Launch::BundledWrite(python) => {
                let bytes=if matches!(launch,Launch::BundledWrite(_)){include_bytes!("sdk_handoff_write_receiver.py").as_slice()}else{RECEIVER};
                let file = sealed_receiver(bytes)?;
                receiver = Some(duplicate_high(file.as_raw_fd())?);
                let mut cmd = Command::new(python);
                base_env(&mut cmd, None);
                // The script location is fixed to an immutable anonymous fd;
                // no PATH interpreter search, imports from user paths, script
                // option from UI, credentials in argv, or on-disk file.
                cmd.args(["-I", "-B", "/proc/self/fd/12"]);
                cmd
            }
        };
        cmd.env("TERM", "xterm-256color").arg(if matches!(launch,Launch::BundledWrite(_)){"--desktop-write-handoff-v2"}else{"--desktop-handoff"})
            .stdin(Stdio::from(slave.try_clone()?)).stdout(Stdio::from(slave.try_clone()?)).stderr(Stdio::from(slave));
        let fd = high_socket.as_raw_fd();
        let receiver_fd = receiver.as_ref().map(AsRawFd::as_raw_fd);
        unsafe { cmd.pre_exec(move || {
            if setsid() < 0 || ioctl(0, TIOCSCTTY, 0 as c_int) < 0 { return Err(io::Error::last_os_error()) }
            inherit_fd(fd, SOCKET_FD)?;
            if let Some(source) = receiver_fd { inherit_fd(source, RECEIVER_FD)?; }
            Ok(())
        }); }
        let result = cmd.spawn().map_err(|_| unavailable());
        drop(receiver);
        drop(high_socket);
        result
    }

    fn frame(reader: &mut BufReader<UnixStream>, deadline: Instant) -> io::Result<Request> {
        let mut out = Vec::new();
        loop {
            let remaining = deadline.checked_duration_since(Instant::now()).ok_or_else(denied)?;
            if remaining.is_zero() { return Err(denied()) }
            reader.get_ref().set_read_timeout(Some(remaining))?;
            let buf = reader.fill_buf()?;
            if buf.is_empty() { return Err(denied()) }
            let end = buf.iter().position(|b| *b == b'\n');
            let count = end.map_or(buf.len(), |idx| idx + 1);
            if out.len() + count > MAX_REQUEST { return Err(denied()) }
            out.extend_from_slice(&buf[..count]);
            reader.consume(count);
            if end.is_some() { break }
        }
        serde_json::from_slice(&out).map_err(|_| denied())
    }
    fn reply(stream: &mut UnixStream, seq: u32, data: Value) -> io::Result<()> {
        let mut payload = serde_json::to_vec(&json!({"v":1,"seq":seq,"ok":true,"data":data})).map_err(|_| denied())?;
        payload.push(b'\n');
        if payload.len() > MAX_RESPONSE { return Err(denied()) }
        stream.set_write_timeout(Some(Duration::from_secs(10)))?;
        stream.write_all(&payload)
    }
    fn fresh<P: LocalSdkProvider>(provider: &mut P, expected: &VerifiedSdkIdentity) -> io::Result<()> {
        let found = provider.fresh_identity().map_err(|_| denied())?;
        if !valid_identity(&found) || &found != expected { return Err(denied()) }
        Ok(())
    }
    fn identity_value(identity: &VerifiedSdkIdentity, deadline: Instant) -> io::Result<Value> {
        let remaining = deadline.checked_duration_since(Instant::now()).ok_or_else(denied)?.as_secs().min(900);
        if remaining == 0 { return Err(denied()) }
        Ok(json!({"identity":identity,"scope":"local_read","expires_in":remaining}))
    }
    fn serve<P: LocalSdkProvider>(mut stream: UnixStream, pid: u32, grant_deadline: Instant, initial: VerifiedSdkIdentity, provider: &mut P, ready: &mpsc::SyncSender<io::Result<()>>) -> io::Result<()> {
        let mut reader = BufReader::new(stream.try_clone()?);
        let hello = frame(&mut reader, grant_deadline)?;
        if !hello.check(0, pid) { return Err(denied()) }
        // Consume the one-use launch grant by moving strictly past seq=0.
        // The channel is never reusable and no external redemption path exists.
        fresh(provider, &initial)?;
        if Instant::now() >= grant_deadline { return Err(denied()) }
        let deadline = Instant::now() + SESSION_TTL;
        reply(&mut stream, 0, identity_value(&initial, deadline)?)?;
        ready.send(Ok(())).map_err(|_| denied())?;
        let mut seq = 1u32;
        loop {
            let req = frame(&mut reader, deadline)?;
            if !req.check(seq, pid) { return Err(denied()) }
            // All actual reads retain the original account/access/revision;
            // fresh authority and exact projection are required each time.
            if req.op == "quit" { reply(&mut stream, seq, Value::Null)?; return Ok(()) }
            fresh(provider, &initial)?;
            let data = match req.op.as_str() {
                "identity" => identity_value(&initial, deadline)?,
                "list" => {
                    let rows = provider.local_runs(&initial).map_err(|_| denied())?;
                    if !valid_rows(&rows) { return Err(denied()) }
                    serde_json::to_value(rows).map_err(|_| denied())?
                }
                "status" => {
                    let id = req.run_id.as_deref().ok_or_else(denied)?;
                    let status = provider.local_status(&initial, id).map_err(|_| denied())?;
                    if status.as_ref().is_some_and(|row| !valid_status(row, id)) { return Err(denied()) }
                    serde_json::to_value(status).map_err(|_| denied())?
                }
                _ => return Err(denied()),
            };
            fresh(provider, &initial)?;
            if Instant::now() >= deadline { return Err(denied()) }
            reply(&mut stream, seq, data)?;
            seq = seq.checked_add(1).ok_or_else(denied)?;
        }
    }
    fn reap(mut process: Child) {
        // Give a successful Quit time to complete, but do not retain an
        // unresponsive or expired process/PTY indefinitely.
        for _ in 0..5 {
            if process.try_wait().ok().flatten().is_some() { return }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = process.kill();
        let _ = process.wait();
    }

    fn worker<P: LocalSdkProvider>(launch: Launch, xterm: PathBuf, mut provider: P, launch_deadline: Instant, ready: &mpsc::SyncSender<io::Result<()>>) -> io::Result<()> {
        let initial = provider.fresh_identity().map_err(|_| denied())?;
        if !valid_identity(&initial) || Instant::now() >= launch_deadline { return Err(denied()) }
        let (master, slave, name) = pty()?;
        let mut window = launch_window(&xterm, &master, &name)?;
        drop(master);
        let socket_result = UnixStream::pair();
        let (parent, child) = match socket_result {
            Ok(pair) => pair,
            Err(_) => { reap(window); return Err(unavailable()) }
        };
        let grant_deadline = (Instant::now() + GRANT_TTL).min(launch_deadline);
        let launched = match window.try_wait() { Ok(None) => launch_sdk(&launch, slave, &child), _ => Err(unavailable()) };
        drop(child);
        let child = match launched {
            Ok(child) => child,
            Err(e) => { reap(window); return Err(e) }
        };
        let result = serve(parent, child.id(), grant_deadline, initial, &mut provider, ready);
        reap(child);
        reap(window);
        result
    }
    fn presentation_available() -> bool {
        (unsafe { getuid() }) == (unsafe { geteuid() })
            && env::var_os("DISPLAY").is_some_and(|v| !v.is_empty())
            && verified_exe(Path::new("/usr/bin/xterm"), true).is_ok()
    }
    pub(super) fn available(sdk: &Path) -> bool { presentation_available() && verified_exe(sdk, false).is_ok() }
    pub(super) fn bundled_available() -> bool {
        presentation_available() && verified_exe(Path::new("/usr/bin/python3"), true).is_ok()
            && Path::new("/proc/self/fd").is_dir()
    }
    pub(super) fn open<P: LocalSdkProvider>(sdk: &Path, provider: P) -> io::Result<()> {
        if !available(sdk) { return Err(unavailable()) }
        open_with(Launch::Installed(verified_exe(sdk, false)?), provider)
    }
    pub(super) fn open_bundled<P: LocalSdkProvider>(provider: P) -> io::Result<()> {
        if !bundled_available() { return Err(unavailable()) }
        open_with(Launch::Bundled(verified_exe(Path::new("/usr/bin/python3"), true)?), provider)
    }
    fn open_with<P: LocalSdkProvider>(launch: Launch, provider: P) -> io::Result<()> {
        let xterm = verified_exe(Path::new("/usr/bin/xterm"), true)?;
        let (tx, rx) = mpsc::sync_channel(1);
        let launch_deadline = Instant::now() + Duration::from_secs(60);
        std::thread::Builder::new().name("pidailey-local-sdk".into()).spawn(move || {
            let result = worker(launch, xterm, provider, launch_deadline, &tx);
            if result.is_err() { let _ = tx.try_send(Err(denied())); }
        }).map_err(|_| unavailable())?;
        // Provider must enforce its own bounded native auth timeout. This
        // waits only for a real handshake, never a speculative success.
        rx.recv_timeout(Duration::from_secs(60)).unwrap_or_else(|_| Err(unavailable()))
    }

    pub(super) fn open_write<P:crate::sdk_handoff_write::LocalWriteProvider>(grant:crate::sdk_handoff_write::ConfirmedWriteGrant,provider:P)->io::Result<()>{
        write_path::open(grant,provider)
    }
    mod write_path {
        use super::*;
        include!("sdk_handoff_write_transport.rs");
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        fn parse(text: &str) -> serde_json::Result<Request> { serde_json::from_str(text) }

        struct FixtureProvider { generation: std::sync::Arc<std::sync::atomic::AtomicU64>, reads: std::sync::Arc<std::sync::atomic::AtomicU64> }
        impl LocalSdkProvider for FixtureProvider {
            fn fresh_identity(&mut self) -> io::Result<VerifiedSdkIdentity> {
                Ok(VerifiedSdkIdentity { account_id: "fixture-account".into(), access: "read_only".into(), revision: 7,
                    generation: self.generation.load(std::sync::atomic::Ordering::SeqCst), status: "approved".into() })
            }
            fn local_runs(&mut self, _: &VerifiedSdkIdentity) -> io::Result<Vec<LocalRunSummary>> {
                self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(vec![LocalRunSummary {run_id:"fixture-run".into(),graph:"video".into(),title:"Fixture".into(),state:"pending".into(),revision:1,execution_mode:"local".into()}])
            }
            fn local_status(&mut self, _: &VerifiedSdkIdentity, _: &str) -> io::Result<Option<LocalRunStatus>> { Ok(None) }
        }
        #[test]
        fn broker_rechecks_generation_and_never_dispatches_stale_read() {
            use std::sync::{Arc,atomic::{AtomicU64,Ordering}};
            let generation=Arc::new(AtomicU64::new(3));
            let reads=Arc::new(AtomicU64::new(0));
            let mut provider=FixtureProvider{generation:generation.clone(),reads:reads.clone()};
            let identity=provider.fresh_identity().unwrap();
            let (server,mut client)=UnixStream::pair().unwrap();
            client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let (tx,rx)=mpsc::sync_channel(1);
            let worker=std::thread::spawn(move || serve(server,42,Instant::now()+Duration::from_secs(3),identity,&mut provider,&tx));
            let mut reader=BufReader::new(client.try_clone().unwrap());
            client.write_all(b"{\"v\":1,\"seq\":0,\"op\":\"hello\",\"pid\":42}\n").unwrap();
            let mut line=String::new(); reader.read_line(&mut line).unwrap();
            assert!(rx.recv_timeout(Duration::from_secs(2)).unwrap().is_ok());
            assert_eq!(serde_json::from_str::<Value>(&line).unwrap().pointer("/data/identity/generation").and_then(Value::as_u64),Some(3));
            client.write_all(b"{\"v\":1,\"seq\":1,\"op\":\"list\"}\n").unwrap();
            line.clear(); reader.read_line(&mut line).unwrap();
            assert_eq!(serde_json::from_str::<Value>(&line).unwrap().pointer("/data/0/run_id").and_then(Value::as_str),Some("fixture-run"));
            assert_eq!(reads.load(Ordering::SeqCst),1);
            generation.store(4,Ordering::SeqCst);
            client.write_all(b"{\"v\":1,\"seq\":2,\"op\":\"list\"}\n").unwrap();
            line.clear(); assert_eq!(reader.read_line(&mut line).unwrap(),0);
            assert_eq!(reads.load(Ordering::SeqCst),1);
            assert!(worker.join().unwrap().is_err());
        }
        #[test]
        fn fixed_protocol_rejects_extra_scope_replay_and_actor_override() {
            assert!(parse(r#"{"v":1,"seq":0,"op":"hello","pid":7}"#).unwrap().check(0,7));
            assert!(!parse(r#"{"v":1,"seq":0,"op":"hello","pid":8}"#).unwrap().check(0,7));
            assert!(!parse(r#"{"v":1,"seq":0,"op":"hello","pid":7}"#).unwrap().check(1,7));
            assert!(parse(r#"{"v":1,"seq":1,"op":"status","run_id":"safe-run"}"#).unwrap().check(1,7));
            assert!(!parse(r#"{"v":1,"seq":1,"op":"status","run_id":"../bad"}"#).unwrap().check(1,7));
            assert!(!parse(r#"{"v":1,"seq":1,"op":"delete"}"#).unwrap().check(1,7));
            assert!(parse(r#"{"v":1,"seq":1,"op":"list","account":"foreign"}"#).is_err());
            assert!(parse(r#"{"v":1,"seq":1,"op":"list","op":"identity"}"#).is_err());
        }
    }
}


/// Future native human consent only. No public IPC entry point or installed
/// SDK fallback; verified bundled receiver, Linux OS direct-child path only.
#[cfg(target_os="linux")]
pub(crate) fn open_local_write_terminal<P:crate::sdk_handoff_write::LocalWriteProvider>(
    grant:crate::sdk_handoff_write::ConfirmedWriteGrant,provider:P)->io::Result<()>{
    linux::open_write(grant,provider)
}


/// Inactive future Windows transport. No Windows availability flag or UI
/// caller until native consent and writable target handshake are proved.
#[cfg(target_os="windows")]
#[allow(dead_code)]
pub(crate) fn open_windows_local_write_terminal<P:crate::sdk_handoff_write::LocalWriteProvider>(
    verified_python:&std::path::Path,grant:crate::sdk_handoff_write::ConfirmedWriteGrant,provider:P)->io::Result<()>{
    windows_handoff::open_write(verified_python,grant,provider)
}
