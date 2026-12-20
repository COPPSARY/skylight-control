use std::time::{Duration, Instant};
use tauri::{async_runtime::Mutex, AppHandle, State};
use tauri_plugin_updater::{Update, UpdaterExt};

// The panel webview is destroyed when hidden. Keep the result in the tray process.
#[derive(Default)]
pub struct Updates(Mutex<Option<(Instant, Result<Option<Update>, String>)>>);

#[tauri::command]
pub async fn check_update(app: AppHandle, updates: State<'_, Updates>) -> Result<Option<String>, String> {
    let mut cache = updates.0.lock().await;
    if let Some((time, result)) = cache.as_ref() {
        let ttl = if result.is_ok() { 6 * 3600 } else { 15 * 60 };
        if time.elapsed() < Duration::from_secs(ttl) {
            return result.clone().map(|u| u.map(|u| u.version));
        }
    }
    let updater = app.updater_builder().timeout(Duration::from_secs(60))
        .build().map_err(|e| e.to_string())?;
    let result = updater.check().await.map_err(|e| e.to_string());
    let version = result.clone().map(|u| u.map(|u| u.version));
    *cache = Some((Instant::now(), result));
    version
}

#[tauri::command]
pub async fn install_update(version: String, updates: State<'_, Updates>) -> Result<(), String> {
    let cache = updates.0.try_lock().map_err(|_| "Update already in progress.")?;
    let Some((_, Ok(Some(update)))) = cache.as_ref() else {
        return Err("Check for updates again.".into());
    };
    // Only install the exact release offered by the app. Never accept URLs from the webview.
    if update.version != version || update.download_url.scheme() != "https"
        || update.download_url.host_str() != Some("github.com")
        || !update.download_url.path().starts_with("/nithkidd/Armourless/releases/download/") {
        return Err("Unexpected update source or version.".into());
    }
    update.download_and_install(|_, _| {}, || {}).await
        .map_err(|_| "Update failed. Check your connection and try again.".into())
}
