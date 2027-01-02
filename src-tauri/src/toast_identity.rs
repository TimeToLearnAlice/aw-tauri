//! Who a notification comes from, on Windows and macOS.
//!
//! macOS: `set_macos_sender`. Windows, for builds that have no installer shortcut:
//!
//! Windows drops a toast silently unless its sender has an AppUserModelID. The
//! installer's Start Menu shortcut carries `net.activitywatch.tauri`; the
//! portable zip creates no shortcut, so nothing registers it
//! (ActivityWatch/activitywatch#1649). A registry entry under
//! `HKCU\Software\Classes\AppUserModelId\<id>` gives the toast a name without one.

/// Matches `identifier` in tauri.conf.json and the installer shortcut's AppUserModelID.
#[cfg_attr(not(windows), allow(dead_code))]
const APP_USER_MODEL_ID: &str = "net.activitywatch.tauri";
#[cfg_attr(not(windows), allow(dead_code))]
const DISPLAY_NAME: &str = "ActivityWatch";

#[cfg_attr(not(windows), allow(dead_code))]
fn registry_path() -> String {
    format!(r"Software\Classes\AppUserModelId\{APP_USER_MODEL_ID}")
}

/// Send notifications as the app we run from, before the notification plugin sets
/// `identifier` from tauri.conf.json: the sender can only be set once, and no installed
/// Mac app has that id (ActivityWatch.app is `net.activitywatch.ActivityWatch`). macOS
/// then files our notifications under Terminal.
///
/// It also keeps notify-rust from resolving a sender itself, by an AppleScript lookup for
/// an app named "use_default" that can spin at full CPU and freeze the tray.
#[cfg(target_os = "macos")]
pub fn set_macos_sender() {
    let id = std::env::current_exe()
        .and_then(|exe| exe.canonicalize())
        .ok()
        .and_then(|exe| macos_bundle_identifier(containing_app(&exe)?))
        .unwrap_or_else(|| APP_USER_MODEL_ID.to_string());
    if let Err(e) = notify_rust::set_application(&id) {
        log::warn!("Failed to set notification sender to {id}: {e}");
    }
}

#[cfg(any(target_os = "macos", test))]
fn containing_app(exe: &std::path::Path) -> Option<&std::path::Path> {
    exe.ancestors()
        .filter(|dir| dir.extension().is_some_and(|ext| ext == "app"))
        .last()
}

#[cfg(target_os = "macos")]
fn macos_bundle_identifier(app: &std::path::Path) -> Option<String> {
    let output = std::process::Command::new("/usr/bin/defaults")
        .arg("read")
        .arg(app.join("Contents/Info"))
        .arg("CFBundleIdentifier")
        .output()
        .ok()?;
    let id = String::from_utf8(output.stdout).ok()?.trim().to_string();
    (output.status.success() && !id.is_empty()).then_some(id)
}

/// Registers the toast identity unless a `DisplayName` is already set, so a
/// value from the installer or from the user is never overwritten.
#[cfg(windows)]
pub fn ensure_registered() {
    use log::{info, warn};
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let path = registry_path();
    if let Ok(key) = hkcu.open_subkey(&path) {
        if key.get_value::<String, _>("DisplayName").is_ok() {
            return;
        }
    }
    match hkcu.create_subkey(&path) {
        Ok((key, _)) => match key.set_value("DisplayName", &DISPLAY_NAME) {
            Ok(()) => info!("Registered toast identity {APP_USER_MODEL_ID}"),
            Err(e) => warn!("Failed to set the toast display name: {e}"),
        },
        Err(e) => warn!("Failed to register the toast identity: {e}"),
    }
}

#[cfg(not(windows))]
pub fn ensure_registered() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_app_it_runs_from() {
        let app = |exe: &str| containing_app(std::path::Path::new(exe)).map(|app| app.to_owned());
        assert_eq!(
            app("/Applications/ActivityWatch.app/Contents/MacOS/aw-tauri"),
            Some("/Applications/ActivityWatch.app".into())
        );
        assert_eq!(app("/Users/me/aw-tauri/target/release/aw-tauri"), None);
    }

    /// The installer shortcut's AppUserModelID is the `identifier` in
    /// tauri.conf.json, so the portable registration must use the same value.
    #[test]
    fn identity_matches_tauri_conf_identifier() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["identifier"].as_str(), Some(APP_USER_MODEL_ID));
    }

    #[test]
    fn registry_path_is_under_the_identity() {
        // Literal key, confirmed by hand on a portable install; deliberately not
        // rebuilt from the constants.
        assert_eq!(
            registry_path(),
            r"Software\Classes\AppUserModelId\net.activitywatch.tauri"
        );
    }
}
