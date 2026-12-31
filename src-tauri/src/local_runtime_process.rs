//! Direct, bounded invocation of a fixed bundled local runtime. No shell,
//! network URL, caller-selected command/path, or credential is accepted.
use serde_json::Value;
use tauri::AppHandle;

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::{
        fs::{self, DirBuilder}, io::{Read, Write},
        os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt},
        path::{Component, Path, PathBuf}, process::{Command, Stdio},
        thread, time::{Duration, Instant},
    };
    use tauri::{Manager, path::BaseDirectory};
    use sha2::{Digest,Sha256};
    use std::collections::BTreeSet;

    const MAX_INPUT: usize = 64 * 1024;
    const MAX_OUTPUT: u64 = 2 * 1024 * 1024;
    const DEADLINE: Duration = Duration::from_secs(12);
    const ERROR: &str = "The private local runtime is unavailable.";

    fn account_id(value: &str) -> bool {
        value.len() == 22 && value.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    }
    pub(super) fn ensure_private_base(path: &Path, create: bool, require_private:bool) -> Result<bool, &'static str> {
        // Never follow a symlink or create anything during a read. Restrict
        // missing-component creation to the current user's non-writable-by-
        // others directories. Same-UID malicious software is outside this
        // operating-system isolation boundary.
        if !path.is_absolute() || path.components().any(|c| !matches!(c, Component::RootDir|Component::Normal(_))) {
            return Err(ERROR);
        }
        let uid = fs::metadata("/proc/self").map_err(|_| ERROR)?.uid();
        let mut current = PathBuf::from("/");
        for component in path.components().skip(1) {
            let Component::Normal(name)=component else{return Err(ERROR);};
            current.push(name);
            match fs::symlink_metadata(&current) {
                Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() && (meta.uid()==0||meta.uid()==uid) && meta.permissions().mode() & 0o022==0 => {}
                Err(e) if e.kind()==std::io::ErrorKind::NotFound && !create => return Ok(false),
                Err(e) if e.kind()==std::io::ErrorKind::NotFound && create => {
                    let parent=fs::symlink_metadata(current.parent().ok_or(ERROR)?).map_err(|_|ERROR)?;
                    if !parent.is_dir() || parent.file_type().is_symlink() || parent.uid()!=uid
                        || parent.permissions().mode() & 0o022 !=0 {return Err(ERROR);}
                    DirBuilder::new().mode(0o700).create(&current).map_err(|_|ERROR)?;
                    let meta=fs::symlink_metadata(&current).map_err(|_|ERROR)?;
                    if !meta.is_dir() || meta.file_type().is_symlink() || meta.uid()!=uid
                        || meta.permissions().mode() & 0o077 !=0 {return Err(ERROR);}
                }
                _=>return Err(ERROR),
            }
        }
        let meta=fs::symlink_metadata(path).map_err(|_| ERROR)?;
        if meta.uid()!=uid || meta.permissions().mode() & (if require_private {0o077}else{0o022}) != 0
            || fs::canonicalize(path).map_err(|_| ERROR)? != path {return Err(ERROR);}
        Ok(true)
    }

    fn interpreter() -> Result<PathBuf, &'static str> {
        let system = Path::new("/usr/bin/python3").canonicalize().map_err(|_| ERROR)?;
        let meta = fs::metadata(&system).map_err(|_| ERROR)?;
        if system.parent() != Some(Path::new("/usr/bin")) || !meta.is_file()
            || meta.uid() != 0 || meta.permissions().mode() & 0o022 != 0
            || meta.permissions().mode() & 0o111 == 0 {
            return Err(ERROR);
        }
        Ok(system)
    }

    fn verify_bundle(root: &Path) -> Result<(), &'static str> {
        const MANIFEST: &str=include_str!("../local-runtime/RUNTIME-SHA256SUMS");
        let mut expected=BTreeSet::new();
        for line in MANIFEST.lines() {
            let (hash,name)=line.split_once("  ").ok_or(ERROR)?;
            let relative=Path::new(name);
            if hash.len()!=64 || !hash.bytes().all(|b|b.is_ascii_hexdigit())
                || relative.is_absolute() || relative.components().any(|c|!matches!(c,Component::Normal(_)))
                || !expected.insert(name.to_owned()){return Err(ERROR);}
            let file=root.join(relative);
            let metadata=fs::symlink_metadata(&file).map_err(|_|ERROR)?;
            if !metadata.is_file()||metadata.file_type().is_symlink()||metadata.len()>1024*1024
                || file.canonicalize().map_err(|_|ERROR)?!=file {return Err(ERROR);}
            let mut bytes=Vec::new();
            fs::File::open(&file).map_err(|_|ERROR)?.take(metadata.len().saturating_add(1)).read_to_end(&mut bytes).map_err(|_|ERROR)?;
            if bytes.len() as u64 != metadata.len(){return Err(ERROR);}
            if format!("{:x}",Sha256::digest(bytes))!=hash{return Err(ERROR);}
        }
        let manifest_file=root.join("RUNTIME-SHA256SUMS");
        let metadata=fs::symlink_metadata(&manifest_file).map_err(|_|ERROR)?;
        if !metadata.is_file()||metadata.file_type().is_symlink()||metadata.len()!=MANIFEST.len() as u64
            ||manifest_file.canonicalize().map_err(|_|ERROR)?!=manifest_file {return Err(ERROR);}
        let mut bytes=Vec::new();
        fs::File::open(&manifest_file).map_err(|_|ERROR)?.take(metadata.len()+1).read_to_end(&mut bytes).map_err(|_|ERROR)?;
        if bytes.as_slice()!=MANIFEST.as_bytes(){return Err(ERROR);}
        expected.insert("RUNTIME-SHA256SUMS".into());
        fn walk(root:&Path,dir:&Path,depth:usize,files:&mut BTreeSet<String>)->Result<(), &'static str>{
            if depth>3{return Err(ERROR);}
            for entry in fs::read_dir(dir).map_err(|_|ERROR)? {
                let entry=entry.map_err(|_|ERROR)?;let file=entry.path();
                let kind=entry.file_type().map_err(|_|ERROR)?;
                if kind.is_symlink(){return Err(ERROR);}
                if kind.is_dir() {
                    // These are the only expected resource directories.
                    let name=file.strip_prefix(root).map_err(|_|ERROR)?.to_str().ok_or(ERROR)?;
                    if !matches!(name,"pidailey_mcp"|"pidailey_mcp/definitions"){return Err(ERROR);}
                    walk(root,&file,depth+1,files)?;
                } else if kind.is_file() {
                    let name=file.strip_prefix(root).map_err(|_|ERROR)?.to_str().ok_or(ERROR)?;
                    if !files.insert(name.to_owned()){return Err(ERROR);}
                } else {return Err(ERROR);}
            }
            Ok(())
        }
        let mut found=BTreeSet::new();
        walk(root,root,0,&mut found)?;
        if found!=expected{return Err(ERROR);}
        Ok(())
    }

    pub(super) fn paths(app: &AppHandle, account: &str, create:bool) -> Result<(PathBuf, PathBuf, PathBuf), &'static str> {
        if !account_id(account) { return Err(ERROR); }
        let base = app.path().app_data_dir().map_err(|_| ERROR)?.join("local-workspaces");
        let _ = ensure_private_base(&base, create,true)?;
        let workspace = base.join(account);
        let entry = app.path().resolve("local-runtime/runtime_entry.py", BaseDirectory::Resource).map_err(|_| ERROR)?;
        let resource = entry.parent().ok_or(ERROR)?.canonicalize().map_err(|_| ERROR)?;
        if !entry.is_file() || entry.canonicalize().map_err(|_| ERROR)? != resource.join("runtime_entry.py") {
            return Err(ERROR);
        }
        verify_bundle(&resource)?;
        Ok((interpreter()?, resource, workspace))
    }

    pub(super) fn call(app: &AppHandle, principal: &Value, operation: &str, args: Value) -> Result<Value, &'static str> {
        if !matches!(operation, "initialize" | "list_definitions" | "list_runs" | "status" | "create" | "delete") {
            return Err(ERROR);
        }
        let account = principal.get("account_id").and_then(Value::as_str).ok_or(ERROR)?;
        let (python, resource, workspace) = paths(app, account, matches!(operation,"create"|"initialize"))?;
        // A fresh account can see an empty workspace without initializing it.
        // Only an explicit Create run request may initialize a new private
        // workspace. Existing malformed/legacy paths are never repaired.
        match fs::symlink_metadata(&workspace) {
            Err(e) if e.kind()==std::io::ErrorKind::NotFound && operation=="list_runs" =>
                return Ok(serde_json::json!({"scope":"local_only","mode":"local","runs":[]})),
            Err(e) if e.kind()==std::io::ErrorKind::NotFound && operation=="create" => {
                if principal.get("access").and_then(Value::as_str) != Some("full") { return Err(ERROR); }
                let _ = call(app, principal, "initialize", serde_json::json!({}))?;
            }
            Err(e) if e.kind()==std::io::ErrorKind::NotFound && operation=="initialize" => {}
            Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
            _=>return Err(ERROR),
        }
        let input = serde_json::to_vec(&serde_json::json!({
            "schema": 1, "workspace": workspace, "principal": principal,
            "operation": operation, "args": args,
        })).map_err(|_| ERROR)?;
        if input.len() > MAX_INPUT { return Err(ERROR); }
        let mut child = Command::new(python)
            .arg("-I").arg("-B").arg(resource.join("runtime_entry.py"))
            .current_dir(&resource).env_clear()
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
            .spawn().map_err(|_| ERROR)?;
        let mut stdin = child.stdin.take().ok_or(ERROR)?;
        let stdout = child.stdout.take().ok_or(ERROR)?;
        let writer = thread::spawn(move || stdin.write_all(&input));
        let reader = thread::spawn(move || {
            let mut data = Vec::new();
            stdout.take(MAX_OUTPUT + 1).read_to_end(&mut data).map(|_| data)
        });
        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(exit)) => break Some(exit),
                Ok(None) if start.elapsed() < DEADLINE => thread::sleep(Duration::from_millis(20)),
                _ => { let _ = child.kill(); let _ = child.wait(); break None; }
            }
        };
        let written = writer.join().ok().and_then(Result::ok).is_some();
        let bytes = reader.join().ok().and_then(Result::ok).ok_or(ERROR)?;
        if !written || !status.is_some_and(|s| s.success()) || bytes.len() as u64 > MAX_OUTPUT {
            return Err(ERROR);
        }
        let envelope: Value = serde_json::from_slice(&bytes).map_err(|_| ERROR)?;
        if envelope.get("schema").and_then(Value::as_u64) != Some(1)
            || envelope.get("ok").and_then(Value::as_bool) != Some(true) {
            return Err(ERROR);
        }
        envelope.get("result").cloned().ok_or(ERROR)
    }
}

pub fn supported() -> bool { cfg!(any(target_os = "linux",target_os="windows")) }
pub fn call(app: &AppHandle, principal: &Value, operation: &str, args: Value) -> Result<Value, &'static str> {
    #[cfg(target_os = "linux")]
    { linux::call(app, principal, operation, args) }
    #[cfg(target_os="windows")]
    {crate::local_runtime_windows::call(app,principal,operation,args)}
    #[cfg(not(any(target_os="linux",target_os="windows")))]
    { let _ = (app, principal, operation, args); Err("Local runtime integration requires verified OS support.") }
}

#[cfg(target_os="linux")]
pub fn prepare_mcp_app_data(app:&AppHandle)->Result<std::path::PathBuf,&'static str>{
    use tauri::Manager;
    let path=app.path().app_data_dir().map_err(|_|"Local MCP data directory unavailable.")?;
    if !linux::ensure_private_base(&path,true,false)? {return Err("Local MCP data directory unavailable.");}
    Ok(path)
}
