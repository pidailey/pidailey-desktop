fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "local_workspace_state", "native_login", "native_logout",
            "local_create_run", "local_delete_run", "local_review_details", "local_approve_gate", "local_review_stage", "local_retry_rejected", "native_server_runs", "native_server_framework_runs", "native_server_lifecycle_prepare", "native_server_lifecycle_confirm", "native_server_lifecycle_cancel", "native_cli",
            "native_session_resume", "native_session_remember", "native_session_forget", "native_cli_write_request", "native_settings",
            "native_mcp_start", "native_mcp_status", "native_mcp_decide", "native_mcp_cancel",
            "native_agent_mcp_prepare", "native_agent_mcp_confirm", "native_agent_mcp_status", "native_agent_mcp_decide", "native_agent_mcp_cancel",
        ])
    )).expect("failed to configure scoped native workspace commands");
}
