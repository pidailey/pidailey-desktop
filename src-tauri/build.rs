fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "local_workspace_state", "native_login", "native_logout",
            "local_create_run", "local_delete_run", "native_server_runs", "native_cli",
            "native_mcp_start", "native_mcp_status", "native_mcp_decide", "native_mcp_cancel",
        ])
    )).expect("failed to configure scoped native workspace commands");
}
