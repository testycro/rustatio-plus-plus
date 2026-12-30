use rustatio_core::{PeerSharing, ProxySettings};
use serde::Serialize;
use std::sync::atomic::Ordering;
use tauri::{Manager, State};

const RPM_LIKE: [&str; 9] =
    ["fedora", "rhel", "centos", "rocky", "almalinux", "suse", "opensuse", "sles", "mageia"];
const DEB_LIKE: [&str; 8] =
    ["debian", "ubuntu", "linuxmint", "pop", "elementary", "kali", "raspbian", "zorin"];

fn matches_family<'a>(mut tokens: impl Iterator<Item = &'a str>, family: &[&str]) -> bool {
    tokens.any(|token| family.contains(&token))
}

#[tauri::command]
pub fn detect_linux_package_type() -> String {
    #[cfg(target_os = "linux")]
    {
        use os_release::OsRelease;

        let Ok(os_release) = OsRelease::new() else {
            return "unknown".to_string();
        };

        let id = os_release.id.trim().to_lowercase();
        let id_like = os_release.id_like.trim().to_lowercase();
        let tokens = id.split_whitespace().chain(id_like.split_whitespace());

        if matches_family(tokens.clone(), &RPM_LIKE) {
            return "rpm".to_string();
        }

        if matches_family(tokens, &DEB_LIKE) {
            return "deb".to_string();
        }

        "unknown".to_string()
    }

    #[cfg(not(target_os = "linux"))]
    {
        "unknown".to_string()
    }
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub fn close_to_tray(app: tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<crate::state::AppState>();
    state.close_prompt_open.store(false, Ordering::Relaxed);

    let Some(window) = app.get_webview_window("main") else {
        return Err("Main window not found".to_string());
    };

    if let Err(e) = window.hide() {
        return Err(e.to_string());
    }

    Ok(())
}

/// Saves the state before an update is installed: on Windows the installer ends the app at
/// once, without the save done when the app exits. Instances that were running start again
/// after the update.
#[tauri::command]
pub async fn save_state_before_update(
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    state.save_state().await
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub fn quit_app(app: tauri::AppHandle) {
    let state = app.state::<crate::state::AppState>();
    state.should_exit.store(true, Ordering::Relaxed);
    state.close_prompt_open.store(false, Ordering::Relaxed);

    hide_and_exit(&app);
}

/// Closes the application. The window is hidden first: the exit still tells the trackers that
/// the torrents stop, which may take some seconds.
pub fn hide_and_exit(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    app.exit(0);
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub fn cancel_close_prompt(app: tauri::AppHandle) {
    let state = app.state::<crate::state::AppState>();
    state.close_prompt_open.store(false, Ordering::Relaxed);
}

#[derive(Serialize)]
pub struct DesktopNetworkStatus {
    #[serde(rename = "peer_listener_port")]
    port: Option<u16>,
    #[serde(rename = "peer_listener_active")]
    active: bool,
    #[serde(rename = "peer_listener_error")]
    error: Option<String>,
    #[serde(rename = "proxy_enabled")]
    proxy_enabled: bool,
    #[serde(rename = "proxy_url")]
    proxy_url: Option<String>,
}

#[tauri::command]
pub async fn get_network_status(
    state: State<'_, crate::state::AppState>,
) -> Result<DesktopNetworkStatus, String> {
    let status = state.peer_listener_status().await;
    let proxy = state.proxy_settings().await;
    Ok(DesktopNetworkStatus {
        port: status.bound_port,
        active: status.bound_port.is_some(),
        error: status.last_error,
        proxy_enabled: proxy.is_configured(),
        proxy_url: proxy.is_configured().then(|| rustatio_core::proxy::redact_url(&proxy.url)),
    })
}

#[derive(Serialize)]
pub struct ProxyTestResponse {
    ip: String,
}

#[tauri::command]
pub async fn get_proxy_settings(
    state: State<'_, crate::state::AppState>,
) -> Result<ProxySettings, String> {
    Ok(state.proxy_settings().await)
}

#[tauri::command]
pub async fn set_proxy_settings(
    settings: ProxySettings,
    state: State<'_, crate::state::AppState>,
) -> Result<(), String> {
    state.set_proxy_settings(settings).await
}

/// The public address the trackers see, looked up by the app through its proxy: the window of
/// the app runs in another process, which ignores the proxy and per-app VPN rules.
#[tauri::command]
pub async fn get_public_ip_info(
    state: State<'_, crate::state::AppState>,
) -> Result<rustatio_core::proxy::PublicIpInfo, String> {
    let proxy = state.proxy_settings().await;
    rustatio_core::proxy::fetch_public_ip_info(proxy.is_configured().then_some(&proxy)).await
}

#[tauri::command]
pub async fn test_proxy(settings: ProxySettings) -> Result<ProxyTestResponse, String> {
    let proxy = settings.is_configured().then_some(&settings);
    let ip = rustatio_core::proxy::fetch_public_ip(proxy).await?;
    Ok(ProxyTestResponse { ip })
}

#[tauri::command]
pub async fn get_peer_sharing(
    state: State<'_, crate::state::AppState>,
) -> Result<PeerSharing, String> {
    Ok(state.peer_sharing().await)
}

#[tauri::command]
pub async fn set_peer_sharing(
    sharing: PeerSharing,
    state: State<'_, crate::state::AppState>,
) -> Result<(), String> {
    state.set_peer_sharing(sharing).await
}
