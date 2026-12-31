# Bundled-only cold preview

Quit an already running Pidailey instance first (single-instance behavior
remains unchanged). Launch the installed binary with exactly
`--local-workspace-preview`. The preview never constructs the ordinary
remote Workflow/Console window, remote monitor, notifications, tray, or
download actions. The bundled Pidailey logo splash is retired on the
actual bundled workspace load or bounded startup watchdog. Login remains
explicit; no session is silently restored. Network requests initiated
later by explicit native authentication or approved server workspace
actions are unchanged. The fixed profile cannot turn a deep link into a
remote window. Closing the local window or selecting Quit exits; a
failed local startup exits with an error and no remote fallback. Regular
launch remains unchanged. The earlier exact hosted signed-out Windows and Linux startup checks passed; this switch is not stable release activation or physical-device verification.
