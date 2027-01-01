#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod local_workspace_window;
mod local_workspace_bridge;
mod desktop_auth;
mod server_lifecycle;
mod desktop_session_vault;
mod sdk_handoff;
#[cfg(any(target_os="linux",target_os="windows"))]
mod sdk_handoff_write;
mod desktop_mcp_broker;
mod desktop_mcp_external;
mod desktop_mcp_socket_recovery;
#[cfg(target_os="windows")]
mod desktop_mcp_windows;
mod local_mcp_pair;
mod desktop_mcp_agent_broker;
mod local_agent_grant;
mod local_agent_pair;
mod local_agent_worker;
mod local_runtime_process;
#[cfg(target_os="windows")]
mod local_runtime_windows;
mod desk_actions;
mod desktop_autostart;
mod desktop_panel;
mod desktop_preferences;
mod terminal;
#[cfg(target_os = "windows")]
mod windows_chrome;
#[cfg(test)]
mod local_workspace_fixtures;
#[cfg(test)]
mod native_read_contract_fixture;
#[cfg(test)]
mod notifications;
#[cfg(test)]
mod notification_vault;
#[cfg(test)]
mod sdk_manager;
mod shell_policy;
mod startup;

use std::sync::Arc;
use tauri::Manager;

fn main() {
    // There is one desktop profile. A normal startup (including an existing
    // shortcut) always opens local assets; no argument can select a web site.
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(move |app, args, _cwd| {
            // Keep the old local-only flag compatible. Unknown arguments and
            // obsolete website links cannot open anything or change authority.
            if args.len() == 1 || startup::local_workspace_preview(&args) {
                let handle = app.clone();
                let dispatch = handle.clone();
                let _ = handle.run_on_main_thread(move || {
                    if dispatch.get_webview_window(local_workspace_window::LABEL).is_some()
                        && !dispatch.try_state::<Arc<startup::Startup>>().is_some_and(|gate| gate.pending()) {
                        local_workspace_window::show_preview(&dispatch);
                    }
                });
            }
        }))
        .invoke_handler(tauri::generate_handler![
            local_workspace_bridge::local_workspace_state,
            local_workspace_bridge::native_login,
            local_workspace_bridge::native_logout,
            local_workspace_bridge::local_create_run,
            local_workspace_bridge::local_delete_run,
            local_workspace_bridge::local_review_details,
            local_workspace_bridge::local_approve_gate,
            local_workspace_bridge::local_review_stage,
            local_workspace_bridge::local_retry_rejected,
            local_workspace_bridge::native_server_runs,
            local_workspace_bridge::native_server_framework_runs,
            local_workspace_bridge::native_server_lifecycle_prepare,
            local_workspace_bridge::native_server_lifecycle_confirm,
            local_workspace_bridge::native_server_lifecycle_cancel,
            local_workspace_bridge::native_cli,
            local_workspace_bridge::native_session_resume,
            local_workspace_bridge::native_session_remember,
            local_workspace_bridge::native_session_forget,
            local_workspace_bridge::native_cli_write_request,
            local_workspace_bridge::native_settings,
            local_mcp_pair::native_mcp_start,
            local_mcp_pair::native_mcp_status,
            local_mcp_pair::native_mcp_decide,
            local_mcp_pair::native_mcp_cancel,
            local_agent_pair::native_agent_mcp_prepare,
            local_agent_pair::native_agent_mcp_confirm,
            local_agent_pair::native_agent_mcp_status,
            local_agent_pair::native_agent_mcp_decide,
            local_agent_pair::native_agent_mcp_cancel,
        ])
        .setup(|app| {
            app.manage(local_workspace_bridge::Bridge::new(app.path().app_local_data_dir().ok()));
            local_workspace_window::setup_preview(app).map_err(Into::into)
        })
        .build(tauri::generate_context!());
    let app = match app {
        Ok(app) => app,
        Err(_) => {
            eprintln!("Pidailey could not start its bundled workspace.");
            std::process::exit(1);
        }
    };
    app.run(|_handle, _event| {
        #[cfg(target_os="macos")]
        if let tauri::RunEvent::Reopen { has_visible_windows: false, .. } = &_event {
            local_workspace_window::show_preview(_handle);
        }
    });
}
