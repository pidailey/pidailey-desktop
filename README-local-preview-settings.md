# Standalone bundled preview settings

In the cold `--local-workspace-preview` profile, the native **Pidailey →
Settings** menu (Ctrl/Command+Shift+S) opens a separate bundled window. About
is available from the same menu. The ordinary remote preview's native
settings remain unchanged.

The local profile reuses the established OLED Google Sans stylesheet,
keyboard/contrast/reduced-motion design, local navigation reducer and
nonsecret appearance preference. Its exact label and bundled page are
separate from the local Workspace IPC capability. The only action routes
accepted in this profile are three fixed section choices and two reversible
appearance choices. Remote website, terminal, startup registration,
download, notification pairing and update actions are denied independently
of which links appear in the markup. Native menu actions are independent of
account authentication and grant no Workflow/agent access.

Hardware acceleration remains automatic/system-managed by the platform;
actual GPU activity has not been measured. OS registration is shown
read-only because the existing registration would launch the ordinary
network-enabled profile. Background website monitoring and remote
notification pairing are not started. About reports current version,
platform, copyright and the compiled native updater trust preflight
without network access; no update is installed. No extra Tauri permission,
credential, renderer bridge or automatic operation is added.
