// SPDX-License-Identifier: AGPL-3.0-or-later
//! Insertion du texte dans l'application active.
//!
//! Mode `paste` : sauvegarde du presse-papiers (texte seulement), écriture du texte,
//! simulation de Cmd+V / Ctrl+V, puis restauration en arrière-plan après [`RESTORE_DELAY`]
//! (assez tard pour un collage manuel si le collage simulé n'est pas arrivé).
//! Mode `clipboard` : copie seule.
//!
//! macOS : enigo interroge le clavier courant via Text Input Sources (TIS) pour
//! `Key::Unicode`, API qui exige le thread principal sur les macOS récents :
//! la frappe est donc exécutée via `run_on_main_thread`.
//! Linux Wayland : enigo (x11rb) n'atteint pas les fenêtres natives. Ordre ([`paste_plan`]) :
//! portail RemoteDesktop (`portal.rs`) → `ydotool` (si `ydotoold` répond) → `wtype` (refusé
//! par KWin, accepté par les compositeurs wlroots) → à défaut « copié seulement » + notification.
//! Presse-papiers Wayland : arboard avec `wayland-data-control` (wlr / ext-data-control, KWin
//! et wlroots), repli X11 via XWayland sinon (GNOME) ; le contenu est servi par un thread de
//! fond tant que Murmure tourne.
//!
//! Ces fonctions sont bloquantes : à appeler depuis `spawn_blocking`.

use crate::settings::{PasteMode, WaylandPasteBackend};
use arboard::Clipboard;
use parking_lot::Mutex;
use std::time::Duration;
use tauri::AppHandle;

/// Délai avant restauration du presse-papiers. Le portail Wayland répond « ok » même quand
/// l'application ne reçoit rien : on laisse le texte dicté le temps d'un Ctrl+V manuel.
const RESTORE_DELAY: Duration = Duration::from_secs(2);
/// Petit délai entre l'écriture du presse-papiers et la frappe (gestionnaires de presse-papiers).
const SETTLE_DELAY: Duration = Duration::from_millis(40);
/// Mot de validation : délai entre le collage et Entrée, le temps que l'application insère le texte.
const SUBMIT_DELAY: Duration = Duration::from_millis(150);
/// Pause automatique avant le collage quand la pastille vient d'être masquée sous Wayland :
/// le temps que le compositeur rende le focus à l'application.
const AUTO_PASTE_DELAY: Duration = Duration::from_millis(300);
/// Plafond du délai réglable.
const MAX_PASTE_DELAY_MS: u32 = 3000;

/// Presse-papiers gardé vivant : sous Linux (X11), le contenu appartient au
/// processus tant que l'objet `Clipboard` existe.
static CLIPBOARD: Mutex<Option<Clipboard>> = Mutex::new(None);

/// Dernier texte dicté et inséré (menu « Copier la dernière dictée »).
static LAST_TEXT: Mutex<Option<String>> = Mutex::new(None);

/// Mémorise le dernier texte dicté.
pub fn remember_last(text: &str) {
    if !text.is_empty() {
        *LAST_TEXT.lock() = Some(text.to_owned());
    }
}

/// Copie la dernière dictée dans le presse-papiers. `Ok(false)` : aucune dictée depuis le lancement.
pub fn copy_last() -> Result<bool, String> {
    let Some(text) = LAST_TEXT.lock().clone() else {
        return Ok(false);
    };
    copy_to_clipboard(&text)?;
    Ok(true)
}

/// Résultat de l'insertion.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Collé dans l'application active.
    Pasted,
    /// Copié seulement (mode `clipboard`).
    Copied,
    /// Collage impossible : le texte est dans le presse-papiers. Message à afficher.
    CopiedOnly(String),
}

fn with_clipboard<T>(
    f: impl FnOnce(&mut Clipboard) -> Result<T, arboard::Error>,
) -> Result<T, String> {
    let mut guard = CLIPBOARD.lock();
    if guard.is_none() {
        *guard = Some(Clipboard::new().map_err(|e| format!("Presse-papiers inaccessible : {e}"))?);
    }
    let Some(cb) = guard.as_mut() else {
        return Err("Presse-papiers inaccessible".into());
    };
    f(cb).map_err(|e| format!("Presse-papiers : {e}"))
}

/// Copie du texte dans le presse-papiers.
pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    with_clipboard(|cb| cb.set_text(text.to_owned()))
}

fn read_clipboard_text() -> Option<String> {
    with_clipboard(|cb| cb.get_text()).ok()
}

/// Touches simulées.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keys {
    /// Cmd+V (macOS) ou Ctrl+V.
    Paste,
    /// Entrée (mot de validation).
    Enter,
}

/// Insère `text` selon le mode demandé. `submit` : appuie sur Entrée après le collage (mot de
/// validation) ; sans effet en mode copie seule ou si le collage a échoué. Un texte vide avec
/// `submit` envoie seulement Entrée.
pub fn deliver(
    app: &AppHandle,
    text: &str,
    mode: PasteMode,
    restore: bool,
    submit: bool,
) -> Result<Outcome, String> {
    match mode {
        PasteMode::Clipboard => {
            if !text.is_empty() {
                copy_to_clipboard(text)?;
            }
            Ok(Outcome::Copied)
        }
        PasteMode::Paste if text.is_empty() => {
            if submit {
                send_keys(app, Keys::Enter).map_err(|e| format!("Validation impossible : {e}"))?;
            }
            Ok(Outcome::Pasted)
        }
        PasteMode::Paste => paste(app, text, restore, submit),
    }
}

/// Pause avant le collage. Réglage explicite, sinon automatique : 300 ms quand la pastille
/// vient d'être masquée sous Wayland (le focus doit revenir à l'application), rien ailleurs.
pub fn paste_delay(setting_ms: Option<u32>, overlay_was_shown: bool, wayland: bool) -> Duration {
    match setting_ms {
        Some(ms) => Duration::from_millis(u64::from(ms.min(MAX_PASTE_DELAY_MS))),
        None if overlay_was_shown && wayland => AUTO_PASTE_DELAY,
        None => Duration::ZERO,
    }
}

/// Outil de collage Wayland choisi dans les réglages.
fn wayland_paste_backend(app: &AppHandle) -> WaylandPasteBackend {
    use tauri::Manager;
    app.try_state::<crate::state::AppState>()
        .map(|s| s.settings().wayland_paste_backend)
        .unwrap_or_default()
}

/// Réglage de collage Wayland courant.
#[cfg(target_os = "linux")]
fn wayland_paste_keys(app: &AppHandle) -> crate::settings::WaylandPasteKeys {
    use tauri::Manager;
    app.try_state::<crate::state::AppState>()
        .map(|s| s.settings().wayland_paste_keys)
        .unwrap_or_default()
}

fn paste(app: &AppHandle, text: &str, restore: bool, submit: bool) -> Result<Outcome, String> {
    // Saisie directe (Wayland, portail) : ni presse-papiers ni raccourci de collage.
    #[cfg(target_os = "linux")]
    if is_wayland()
        && wayland_paste_keys(app) == crate::settings::WaylandPasteKeys::TypeText
        && matches!(
            wayland_paste_backend(app),
            WaylandPasteBackend::Auto | WaylandPasteBackend::Portal
        )
        && crate::portal::keyboard_ready(app)
    {
        match crate::portal::type_blocking(app, text) {
            Ok(()) => {
                if submit {
                    std::thread::sleep(SUBMIT_DELAY);
                    if let Err(e) = send_keys(app, Keys::Enter) {
                        log::warn!("mot de validation : Entrée non envoyée ({e})");
                    }
                }
                return Ok(Outcome::Pasted);
            }
            Err(e) => log::warn!("saisie directe impossible ({e}) : repli sur le collage"),
        }
    }
    let previous = if restore { read_clipboard_text() } else { None };
    copy_to_clipboard(text)?;
    std::thread::sleep(SETTLE_DELAY);

    if let Err(msg) = send_keys(app, Keys::Paste) {
        log::warn!("collage automatique impossible : {msg}");
        // On laisse le texte dans le presse-papiers (pas de restauration).
        return Ok(Outcome::CopiedOnly(msg));
    }
    if submit {
        std::thread::sleep(SUBMIT_DELAY);
        if let Err(e) = send_keys(app, Keys::Enter) {
            log::warn!("mot de validation : Entrée non envoyée ({e})");
        }
    }

    if let Some(prev) = previous {
        // En arrière-plan : la dictée suivante n'attend pas la restauration.
        let text = text.to_owned();
        let spawned = std::thread::Builder::new()
            .name("murmure-clipboard-restore".into())
            .spawn(move || {
                std::thread::sleep(RESTORE_DELAY);
                // Ne restaure que si personne n'a modifié le presse-papiers entre-temps.
                if read_clipboard_text().as_deref() == Some(text.as_str())
                    && let Err(e) = copy_to_clipboard(&prev)
                {
                    log::warn!("restauration du presse-papiers : {e}");
                }
            });
        if let Err(e) = spawned {
            log::warn!("restauration du presse-papiers : {e}");
        }
    }
    Ok(Outcome::Pasted)
}

/// Session Wayland ?
pub fn is_wayland() -> bool {
    crate::wayland::is_wayland_session()
}

/// Méthode de simulation de Ctrl+V.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteMethod {
    /// enigo (X11, macOS, Windows).
    Enigo,
    /// Portail `org.freedesktop.portal.RemoteDesktop` (Wayland).
    Portal,
    /// `ydotool` + démon `ydotoold` (uinput).
    Ydotool,
    /// `wtype` (protocole virtual-keyboard, compositeurs wlroots).
    Wtype,
}

/// Ce qui est disponible sur la machine au moment du collage.
#[derive(Clone, Copy, Debug, Default)]
pub struct PasteEnv {
    pub wayland: bool,
    pub portal_ready: bool,
    pub ydotoold: bool,
    pub wtype: bool,
}

/// Méthodes à essayer, dans l'ordre. Vide → copie seule. Un outil forcé dans les réglages est
/// le seul essayé s'il est disponible ; sinon, ordre automatique.
pub fn paste_plan(env: PasteEnv, backend: WaylandPasteBackend) -> Vec<PasteMethod> {
    if !env.wayland {
        return vec![PasteMethod::Enigo];
    }
    let forced = match backend {
        WaylandPasteBackend::Auto => None,
        WaylandPasteBackend::Portal => env.portal_ready.then_some(PasteMethod::Portal),
        WaylandPasteBackend::Ydotool => env.ydotoold.then_some(PasteMethod::Ydotool),
        WaylandPasteBackend::Wtype => env.wtype.then_some(PasteMethod::Wtype),
    };
    if let Some(method) = forced {
        return vec![method];
    }
    let mut plan = Vec::with_capacity(3);
    if env.portal_ready {
        plan.push(PasteMethod::Portal);
    }
    if env.ydotoold {
        plan.push(PasteMethod::Ydotool);
    }
    if env.wtype {
        plan.push(PasteMethod::Wtype);
    }
    plan
}

/// Message quand le texte n'a pu qu'être copié sous Wayland.
pub const WAYLAND_COPIED_MSG: &str = "Texte copié — collez avec Ctrl+V. Pour coller automatiquement, \
     autorisez Murmure dans Réglages › Raccourci.";

fn send_keys(app: &AppHandle, keys: Keys) -> Result<(), String> {
    if is_wayland() {
        return keys_wayland(app, keys);
    }
    #[cfg(target_os = "macos")]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let _ = tx.send(enigo_keys(keys));
        })
        .map_err(|e| format!("Thread principal indisponible : {e}"))?;
        rx.recv_timeout(Duration::from_secs(3))
            .map_err(|_| "Délai dépassé pendant la simulation du clavier".to_string())?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        enigo_keys(keys)
    }
}

fn enigo_keys(keys: Keys) -> Result<(), String> {
    use enigo::{Direction, Enigo, Key, Keyboard, Settings};

    let mut enigo = Enigo::new(&Settings::default()).map_err(|e| match e {
        enigo::NewConError::NoPermission => {
            "Autorisez Murmure dans Réglages Système › Confidentialité et sécurité › Accessibilité \
             pour coller automatiquement — le texte est dans le presse-papiers."
                .to_string()
        }
        other => format!(
            "Simulation clavier indisponible ({other}) — le texte est dans le presse-papiers."
        ),
    })?;

    if keys == Keys::Enter {
        return enigo
            .key(Key::Return, Direction::Click)
            .map_err(|e| format!("Simulation de la touche Entrée impossible : {e}"));
    }

    #[cfg(target_os = "macos")]
    let modifier = Key::Meta;
    #[cfg(not(target_os = "macos"))]
    let modifier = Key::Control;

    let err = |e: enigo::InputError| format!("Simulation du collage impossible : {e}");
    enigo.key(modifier, Direction::Press).map_err(err)?;
    let click = enigo.key(Key::Unicode('v'), Direction::Click).map_err(err);
    // Toujours relâcher le modificateur, même si le clic a échoué.
    let release = enigo.key(modifier, Direction::Release).map_err(err);
    click.and(release)
}

/// Exécutable présent dans le PATH ?
fn in_path(bin: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|dir| {
            let p = dir.join(bin);
            p.is_file()
        })
    })
}

/// État de `ydotool` sur la machine (affiché dans les réglages).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum YdotoolProbe {
    /// Commande `ydotool` absente du PATH.
    NotInstalled,
    /// Aucun socket de `ydotoold` trouvé : démon arrêté, ou socket ailleurs.
    NoDaemon,
    /// Socket trouvé mais accès refusé (démon lancé en root sans `--socket-own`).
    Denied(std::path::PathBuf),
    /// Prêt : socket joignable.
    Ready(std::path::PathBuf),
}

impl YdotoolProbe {
    /// Code court pour l'interface : "ready" | "not_installed" | "no_daemon" | "denied".
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotInstalled => "not_installed",
            Self::NoDaemon => "no_daemon",
            Self::Denied(_) => "denied",
            Self::Ready(_) => "ready",
        }
    }

    pub fn socket(&self) -> Option<&std::path::Path> {
        match self {
            Self::Denied(p) | Self::Ready(p) => Some(p),
            _ => None,
        }
    }
}

/// Emplacements possibles du socket de `ydotoold`, dans l'ordre : `YDOTOOL_SOCKET`,
/// `$XDG_RUNTIME_DIR/.ydotool_socket`, `/run/ydotoold/socket` (service système), `/tmp/.ydotool_socket`.
/// Murmure lancé depuis le menu du bureau n'hérite pas forcément de `YDOTOOL_SOCKET` : les
/// emplacements usuels sont donc toujours essayés.
pub fn ydotool_socket_candidates(
    env_socket: Option<&std::ffi::OsStr>,
    runtime_dir: Option<&std::ffi::OsStr>,
) -> Vec<std::path::PathBuf> {
    let mut v: Vec<std::path::PathBuf> = Vec::new();
    if let Some(p) = env_socket.filter(|p| !p.is_empty()) {
        v.push(p.into());
    }
    if let Some(d) = runtime_dir.filter(|d| !d.is_empty()) {
        v.push(std::path::Path::new(d).join(".ydotool_socket"));
    }
    v.push("/run/ydotoold/socket".into());
    v.push("/tmp/.ydotool_socket".into());
    v.dedup();
    v
}

#[cfg(unix)]
pub fn ydotool_probe() -> YdotoolProbe {
    if !in_path("ydotool") {
        return YdotoolProbe::NotInstalled;
    }
    let candidates = ydotool_socket_candidates(
        std::env::var_os("YDOTOOL_SOCKET").as_deref(),
        std::env::var_os("XDG_RUNTIME_DIR").as_deref(),
    );
    let mut denied = None;
    for path in candidates {
        if !path.exists() {
            continue;
        }
        let Ok(sock) = std::os::unix::net::UnixDatagram::unbound() else {
            continue;
        };
        match sock.connect(&path) {
            Ok(()) => return YdotoolProbe::Ready(path),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                denied.get_or_insert(path);
            }
            Err(_) => {}
        }
    }
    denied.map_or(YdotoolProbe::NoDaemon, YdotoolProbe::Denied)
}

#[cfg(not(unix))]
pub fn ydotool_probe() -> YdotoolProbe {
    YdotoolProbe::NotInstalled
}

/// Socket de `ydotoold` joignable ? Sans démon, `ydotool` échoue ou ne fait rien.
fn ydotoold_reachable() -> bool {
    matches!(ydotool_probe(), YdotoolProbe::Ready(_))
}

/// Met à jour les outils de collage détectés dans l'état Wayland affiché par les réglages.
pub fn refresh_paste_tools(s: &mut crate::wayland::WaylandStatus) {
    let probe = ydotool_probe();
    s.paste_fallback = wayland_fallback_tool().map(str::to_string);
    s.ydotool = probe.code().to_string();
    s.ydotool_socket = probe.socket().map(|p| p.display().to_string());
}

/// Outil de secours détecté (affiché dans les réglages).
pub fn wayland_fallback_tool() -> Option<&'static str> {
    if ydotoold_reachable() {
        Some("ydotool")
    } else if in_path("wtype") {
        Some("wtype")
    } else {
        None
    }
}

fn run_tool(bin: &str, args: &[&str]) -> Result<(), String> {
    let mut cmd = std::process::Command::new(bin);
    // ydotool : on lui donne le socket trouvé, même s'il n'est pas dans l'environnement de Murmure.
    if bin == "ydotool"
        && let YdotoolProbe::Ready(socket) = ydotool_probe()
    {
        cmd.env("YDOTOOL_SOCKET", socket);
    }
    match cmd
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
    {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("{bin} a échoué ({status})")),
        Err(e) => Err(format!("{bin} indisponible : {e}")),
    }
}

/// Arguments de l'outil de secours pour ces touches (codes evdev pour `ydotool`).
pub fn tool_args(method: PasteMethod, keys: Keys) -> &'static [&'static str] {
    match (method, keys) {
        // KEY_LEFTCTRL = 29, KEY_V = 47.
        (PasteMethod::Ydotool, Keys::Paste) => &["key", "29:1", "47:1", "47:0", "29:0"],
        // KEY_ENTER = 28.
        (PasteMethod::Ydotool, Keys::Enter) => &["key", "28:1", "28:0"],
        (PasteMethod::Wtype, Keys::Paste) => &["-M", "ctrl", "v", "-m", "ctrl"],
        (PasteMethod::Wtype, Keys::Enter) => &["-k", "Return"],
        _ => &[],
    }
}

/// Touches sous Wayland selon [`paste_plan`].
fn keys_wayland(app: &AppHandle, keys: Keys) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    let portal_ready = crate::portal::keyboard_ready(app);
    #[cfg(not(target_os = "linux"))]
    let portal_ready = {
        let _ = app;
        false
    };
    let env = PasteEnv {
        wayland: true,
        portal_ready,
        ydotoold: ydotoold_reachable(),
        wtype: in_path("wtype"),
    };
    let backend = wayland_paste_backend(app);
    let plan = paste_plan(env, backend);
    if backend != WaylandPasteBackend::Auto && plan.len() != 1 {
        log::warn!(
            "outil de collage {backend:?} indisponible (ydotool : {}) : ordre automatique",
            ydotool_probe().code()
        );
    }
    for method in plan {
        let res = match method {
            #[cfg(target_os = "linux")]
            PasteMethod::Portal => match keys {
                Keys::Paste => crate::portal::paste_blocking(app, wayland_paste_keys(app)),
                Keys::Enter => crate::portal::enter_blocking(app),
            },
            PasteMethod::Ydotool => run_tool("ydotool", tool_args(method, keys)),
            PasteMethod::Wtype => run_tool("wtype", tool_args(method, keys)),
            _ => continue,
        };
        match res {
            Ok(()) => {
                log::info!("{keys:?} sous Wayland via {method:?}");
                return Ok(());
            }
            Err(e) => log::warn!("{keys:?} sous Wayland via {method:?} : {e}"),
        }
    }
    if keys == Keys::Enter {
        return Err("aucune méthode de simulation du clavier disponible".into());
    }
    #[cfg(target_os = "linux")]
    crate::portal::notify(app, "Texte copié", "Collez-le avec Ctrl+V.");
    Err(WAYLAND_COPIED_MSG.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use PasteMethod::*;

    fn env(wayland: bool, portal_ready: bool, ydotoold: bool, wtype: bool) -> PasteEnv {
        PasteEnv {
            wayland,
            portal_ready,
            ydotoold,
            wtype,
        }
    }

    #[test]
    fn delai_avant_collage() {
        // Automatique : seulement quand la pastille vient d'être masquée sous Wayland.
        assert_eq!(paste_delay(None, true, true), AUTO_PASTE_DELAY);
        assert_eq!(paste_delay(None, false, true), Duration::ZERO);
        assert_eq!(paste_delay(None, true, false), Duration::ZERO);
        // Réglage explicite : appliqué partout, plafonné.
        assert_eq!(paste_delay(Some(0), true, true), Duration::ZERO);
        assert_eq!(
            paste_delay(Some(1000), false, false),
            Duration::from_millis(1000)
        );
        assert_eq!(
            paste_delay(Some(60_000), false, true),
            Duration::from_millis(3000)
        );
    }

    fn paste_plan_auto(e: PasteEnv) -> Vec<PasteMethod> {
        paste_plan(e, WaylandPasteBackend::Auto)
    }

    #[test]
    fn outil_force() {
        let all = env(true, true, true, true);
        assert_eq!(paste_plan(all, WaylandPasteBackend::Ydotool), [Ydotool]);
        assert_eq!(paste_plan(all, WaylandPasteBackend::Wtype), [Wtype]);
        assert_eq!(paste_plan(all, WaylandPasteBackend::Portal), [Portal]);
        // Outil forcé absent : ordre automatique.
        assert_eq!(
            paste_plan(env(true, true, false, true), WaylandPasteBackend::Ydotool),
            [Portal, Wtype]
        );
        // Hors Wayland : enigo, quel que soit le réglage.
        assert_eq!(
            paste_plan(env(false, true, true, true), WaylandPasteBackend::Ydotool),
            [Enigo]
        );
    }

    #[test]
    fn emplacements_du_socket_ydotool() {
        use std::ffi::OsStr;
        use std::path::PathBuf;
        let v = ydotool_socket_candidates(
            Some(OsStr::new("/srv/ydo.sock")),
            Some(OsStr::new("/run/user/1000")),
        );
        assert_eq!(
            v,
            [
                PathBuf::from("/srv/ydo.sock"),
                PathBuf::from("/run/user/1000/.ydotool_socket"),
                PathBuf::from("/run/ydotoold/socket"),
                PathBuf::from("/tmp/.ydotool_socket"),
            ]
        );
        let v = ydotool_socket_candidates(None, None);
        assert_eq!(
            v,
            [
                PathBuf::from("/run/ydotoold/socket"),
                PathBuf::from("/tmp/.ydotool_socket")
            ]
        );
    }

    #[test]
    fn x11_et_autres_plateformes_utilisent_enigo() {
        assert_eq!(paste_plan_auto(env(false, false, false, false)), [Enigo]);
        // Hors Wayland, les outils Wayland sont ignorés même s'ils sont installés.
        assert_eq!(paste_plan_auto(env(false, true, true, true)), [Enigo]);
    }

    #[test]
    fn wayland_ordre_de_repli() {
        assert_eq!(
            paste_plan_auto(env(true, true, true, true)),
            [Portal, Ydotool, Wtype]
        );
        assert_eq!(paste_plan_auto(env(true, true, false, false)), [Portal]);
        assert_eq!(
            paste_plan_auto(env(true, false, true, true)),
            [Ydotool, Wtype]
        );
        assert_eq!(paste_plan_auto(env(true, false, false, true)), [Wtype]);
        assert_eq!(
            paste_plan_auto(env(true, true, false, true)),
            [Portal, Wtype]
        );
    }

    #[test]
    fn touches_des_outils_de_secours() {
        assert_eq!(
            tool_args(Ydotool, Keys::Paste),
            ["key", "29:1", "47:1", "47:0", "29:0"]
        );
        assert_eq!(tool_args(Ydotool, Keys::Enter), ["key", "28:1", "28:0"]);
        assert_eq!(tool_args(Wtype, Keys::Enter), ["-k", "Return"]);
        assert!(tool_args(Enigo, Keys::Enter).is_empty());
    }

    #[test]
    fn wayland_sans_outil_copie_seulement() {
        assert!(paste_plan_auto(env(true, false, false, false)).is_empty());
        assert!(!paste_plan_auto(env(true, false, false, false)).contains(&Enigo));
    }
}
