// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pastille flottante (fenêtre `overlay` déclarée dans `tauri.conf.json`).
//!
//! Règle d'or : elle ne doit **jamais** prendre le focus de l'application active,
//! sinon le collage partirait au mauvais endroit. D'où :
//! - `focusable(false)` (macOS : `canBecomeKeyWindow` renvoie NO),
//! - `set_ignore_cursor_events(true)` (les clics traversent),
//! - sur macOS, affichage par `orderFrontRegardless` (n'active pas l'app, ne rend pas
//!   la fenêtre « key »), niveau au-dessus des apps plein écran et comportement
//!   `CanJoinAllSpaces | FullScreenAuxiliary | Stationary | IgnoresCycle`.
//!
//! Sous Linux Wayland, le compositeur ignore « non focalisable » (KWin active la fenêtre à son
//! affichage) : la pastille vole le focus et le collage part dans la pastille au lieu de KMail.
//! Elle y est donc masquée par défaut ([`OverlayMode::Auto`]) ; les erreurs passent alors par une
//! notification du bureau, qui ne prend pas le focus.

use tauri::{AppHandle, Manager, PhysicalPosition, WebviewWindow};

use crate::settings::OverlayMode;

pub const LABEL: &str = "overlay";
/// Distance au bas de la zone de travail (points logiques).
const BOTTOM_MARGIN: f64 = 72.0;

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

/// Configuration initiale (au setup).
pub fn init(app: &AppHandle) {
    let Some(w) = window(app) else {
        log::warn!("fenêtre overlay introuvable");
        return;
    };
    let log_err = |what: &str, r: tauri::Result<()>| {
        if let Err(e) = r {
            log::warn!("overlay : {what} : {e}");
        }
    };
    log_err("set_focusable", w.set_focusable(false));
    // Linux : la fenêtre, déclarée invisible, n'est pas encore réalisée (pas de GdkWindow) et tao
    // panique (`window().unwrap()`) : on l'applique à chaque affichage, dans `show`.
    #[cfg(not(target_os = "linux"))]
    log_err("set_ignore_cursor_events", w.set_ignore_cursor_events(true));
    log_err("set_always_on_top", w.set_always_on_top(true));
    log_err(
        "set_visible_on_all_workspaces",
        w.set_visible_on_all_workspaces(true),
    );
    log_err("set_skip_taskbar", w.set_skip_taskbar(true));

    #[cfg(target_os = "macos")]
    {
        let w2 = w.clone();
        log_err(
            "configuration macOS",
            w.run_on_main_thread(move || macos::configure(&w2)),
        );
    }
}

/// Positionne la pastille en bas au centre de l'écran qui contient le curseur.
fn position(app: &AppHandle, w: &WebviewWindow) {
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else { return };
    let Ok(size) = w.outer_size() else { return };
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let x = area.position.x + (area.size.width as i32 - size.width as i32) / 2;
    let y = area.position.y + area.size.height as i32
        - size.height as i32
        - (BOTTOM_MARGIN * scale).round() as i32;
    if let Err(e) = w.set_position(PhysicalPosition::new(x, y)) {
        log::warn!("overlay : positionnement : {e}");
    }
}

/// La pastille s'affiche-t-elle avec ce réglage ? `Auto` : partout sauf sous Linux Wayland.
pub fn enabled_for(mode: OverlayMode, linux_wayland: bool) -> bool {
    match mode {
        OverlayMode::Show => true,
        OverlayMode::Hide => false,
        OverlayMode::Auto => !linux_wayland,
    }
}

fn linux_wayland() -> bool {
    cfg!(target_os = "linux") && crate::wayland::is_wayland_session()
}

/// Réglage courant.
pub fn enabled(app: &AppHandle) -> bool {
    let mode = app
        .try_state::<crate::state::AppState>()
        .map(|s| s.settings().overlay_mode)
        .unwrap_or_default();
    enabled_for(mode, linux_wayland())
}

pub fn show(app: &AppHandle) {
    // Fenêtre dictaphone ouverte : elle affiche déjà l'état (enregistrement, erreurs).
    if crate::dictaphone::is_active(app) || !enabled(app) {
        return;
    }
    let Some(w) = window(app) else { return };
    position(app, &w);
    #[cfg(target_os = "macos")]
    {
        let w2 = w.clone();
        if let Err(e) = w.run_on_main_thread(move || macos::order_front(&w2)) {
            log::warn!("overlay : affichage : {e}");
        }
    }
    #[cfg(not(target_os = "macos"))]
    if let Err(e) = w.show() {
        log::warn!("overlay : affichage : {e}");
    }
    #[cfg(target_os = "linux")]
    if let Err(e) = w.set_ignore_cursor_events(true) {
        log::warn!("overlay : set_ignore_cursor_events : {e}");
    }
}

/// Masque la pastille juste avant le collage, pour rendre le focus à l'application.
/// Renvoie `true` si elle était affichée (le collage doit alors attendre le retour du focus).
pub fn hide_for_paste(app: &AppHandle) -> bool {
    let Some(w) = window(app) else { return false };
    let shown = w.is_visible().unwrap_or(false);
    if shown {
        hide(app);
    }
    shown
}

/// Pastille masquée (Linux) : l'erreur passe par une notification du bureau (`notify-send`),
/// qui ne prend pas le focus. Sans `notify-send`, seule l'icône de la barre système change.
pub fn notify_error(app: &AppHandle, message: &str) {
    if crate::dictaphone::is_active(app) || enabled(app) {
        return;
    }
    #[cfg(target_os = "linux")]
    {
        let spawned = std::process::Command::new("notify-send")
            .args([
                "--app-name=Murmure",
                "--icon=murmure",
                "--expire-time=4000",
                "Murmure",
                message,
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        match spawned {
            // Récolte le processus en arrière-plan (pas de zombie).
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
            }
            Err(e) => log::debug!("notification : notify-send indisponible ({e})"),
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = message;
}

pub fn hide(app: &AppHandle) {
    if let Some(w) = window(app)
        && let Err(e) = w.hide()
    {
        log::warn!("overlay : masquage : {e}");
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use tauri::WebviewWindow;

    // NSWindowCollectionBehavior
    const CAN_JOIN_ALL_SPACES: usize = 1 << 0;
    const STATIONARY: usize = 1 << 4;
    const IGNORES_CYCLE: usize = 1 << 6;
    const FULL_SCREEN_AUXILIARY: usize = 1 << 8;
    /// NSPopUpMenuWindowLevel (101) : au-dessus des fenêtres plein écran et du Dock.
    const POPUP_MENU_LEVEL: isize = 101;

    fn ns_window(w: &WebviewWindow) -> Option<*mut AnyObject> {
        w.ns_window()
            .ok()
            .map(|p| p.cast::<AnyObject>())
            .filter(|p| !p.is_null())
    }

    /// À appeler sur le thread principal.
    pub fn configure(w: &WebviewWindow) {
        let Some(ns) = ns_window(w) else { return };
        // SAFETY: pointeur NSWindow valide fourni par Tauri, appel sur le thread principal.
        unsafe {
            let _: () = msg_send![ns, setLevel: POPUP_MENU_LEVEL];
            let behavior = CAN_JOIN_ALL_SPACES | STATIONARY | IGNORES_CYCLE | FULL_SCREEN_AUXILIARY;
            let _: () = msg_send![ns, setCollectionBehavior: behavior];
            let _: () = msg_send![ns, setHidesOnDeactivate: false];
            let _: () = msg_send![ns, setIgnoresMouseEvents: true];
        }
    }

    /// Affiche sans activer l'application ni rendre la fenêtre « key ».
    pub fn order_front(w: &WebviewWindow) {
        let Some(ns) = ns_window(w) else { return };
        // Le niveau peut être réinitialisé par Tauri (always_on_top) : on le réapplique.
        configure(w);
        // SAFETY: idem.
        unsafe {
            let _: () = msg_send![ns, orderFrontRegardless];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pastille_masquee_sous_wayland_en_automatique() {
        assert!(enabled_for(OverlayMode::Auto, false));
        assert!(!enabled_for(OverlayMode::Auto, true));
        assert!(enabled_for(OverlayMode::Show, true));
        assert!(!enabled_for(OverlayMode::Hide, false));
    }
}
