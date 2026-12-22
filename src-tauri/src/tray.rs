//! System tray: left click toggles the popup next to the tray icon, right click shows a menu.
//! The popup hides when it loses focus and the window close button only hides it.
//!
//! Per platform: Windows and macOS report tray clicks with the icon's position, so the popup
//! opens against the taskbar / menu bar edge next to it (macOS: a template icon the system
//! tints). Linux (AppIndicator) reports no clicks at all: every click opens the menu, whose
//! first entry opens the popup at the panel's corner. Wayland ignores window positions.

use crate::infrastructure::platform;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Mutex,
};
use std::time::Duration;
use tauri::{
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WebviewWindow, WindowEvent,
};

const MAIN: &str = "main";
const TRAY_ID: &str = "toolbox";
/// Emitted right before the popup hides, so the UI can close menus and dialogs.
pub const POPUP_HIDDEN: &str = "popup-hidden";
/// How long the popup stays visible after losing focus because of a launch.
const BLUR_HIDE_DELAY: Duration = Duration::from_millis(1500);
/// Window after a launch during which losing focus is expected (the IDE takes it).
const LAUNCH_GRACE: Duration = Duration::from_secs(3);
/// Bumped on every focus change so a stale delayed hide does nothing.
static BLUR_GEN: AtomicU64 = AtomicU64::new(0);
/// "Hide when focus is lost" setting (on by default).
static HIDE_ON_BLUR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Set while a native dialog (file picker) is open: it takes the focus, and hiding the popup
/// would hide the dialog with it, since the popup owns it.
static DIALOG_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_dialog_open(open: bool) {
    DIALOG_OPEN.store(open, Ordering::SeqCst);
}

pub fn set_hide_on_blur(enabled: bool) {
    HIDE_ON_BLUR.store(enabled, Ordering::SeqCst);
}

/// Milliseconds since the epoch until which a blur is treated as caused by a launch.
static GRACE_UNTIL: AtomicU64 = AtomicU64::new(0);
/// Physical bounds of the tray icon from its last event (`None` until one arrives, always on Linux).
static TRAY_RECT: Mutex<Option<Bounds>> = Mutex::new(None);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Called when the Toolbox starts something that takes focus (IDE, Explorer, terminal): the
/// popup then stays up briefly to show the result. Any other focus loss hides it at once.
pub fn hold_open_for_launch() {
    GRACE_UNTIL.store(now_ms() + LAUNCH_GRACE.as_millis() as u64, Ordering::SeqCst);
}

/// Polling interval while the shortcut key is held after a focus loss.
const SHORTCUT_POLL: Duration = Duration::from_millis(50);
/// Time a shell overlay takes to hand the focus back once the shortcut key is released.
const SHORTCUT_SETTLE: Duration = Duration::from_millis(300);

/// Circumstances of a focus loss.
#[derive(Debug, Clone, Copy, Default)]
struct Blur {
    /// The user keeps the popup open ("hide when focus is lost" off), or a native dialog owns it.
    pinned: bool,
    /// A system shortcut is being typed: its overlay (Win+Space) returns the focus afterwards.
    shortcut_key_down: bool,
    /// A launch just started, and the launched program took the focus.
    launching: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlurAction {
    Stay,
    /// Clicking elsewhere hides at once, like any tray flyout.
    Hide,
    /// Kept up long enough to show the launch's result, unless the popup is focused again.
    HideAfterLaunch,
    /// Hidden only if the focus has not come back once the shortcut key is released.
    HideAfterShortcut,
}

impl Blur {
    fn action(self) -> BlurAction {
        if self.pinned {
            BlurAction::Stay
        } else if self.shortcut_key_down {
            BlurAction::HideAfterShortcut
        } else if self.launching {
            BlurAction::HideAfterLaunch
        } else {
            BlurAction::Hide
        }
    }
}

fn hide(w: &WebviewWindow) {
    let _ = w.emit(POPUP_HIDDEN, ());
    let _ = w.hide();
    set_memory_low(w, true);
}

/// Asks WebView2 to trim its memory while the popup is hidden (caches, decoded images,
/// GPU buffers) and to return to normal when it is shown again. A hint: the page keeps
/// running, so events and timers still work.
fn set_memory_low(w: &WebviewWindow, low: bool) {
    #[cfg(windows)]
    let _ = w.with_webview(move |wv| {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        use windows_core::Interface;
        let level = if low { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
        // SAFETY: COM calls on the WebView2 controller handed to us on the UI thread.
        unsafe {
            if let Ok(core) = wv.controller().CoreWebView2() {
                if let Ok(core) = core.cast::<ICoreWebView2_19>() {
                    let _ = core.SetMemoryUsageTargetLevel(level);
                }
            }
        }
    });
    #[cfg(not(windows))]
    let _ = (w, low);
}

/// PNGs of a tray icon for a light and for a dark bar.
struct Artwork {
    light: &'static [u8],
    dark: &'static [u8],
}

/// The selectable icons by key, the default first. Drawn by `pnpm icons`; `src/lib/icons.ts` lists
/// the same keys. `themed` icons have a version for dark bars, `plain` ones suit both. The macOS
/// menu bar gets monochrome templates it tints itself.
macro_rules! icons {
    (themed: $($themed:literal),+; plain: $($plain:literal),+ $(,)?) => {
        #[cfg(target_os = "macos")]
        static ICONS: &[(&str, Artwork)] = &[
            $(($themed, icons!(@art $themed, "-template", "-template"))),+,
            $(($plain, icons!(@art $plain, "-template", "-template"))),+
        ];
        #[cfg(not(target_os = "macos"))]
        static ICONS: &[(&str, Artwork)] = &[
            $(($themed, icons!(@art $themed, "", "-dark"))),+,
            $(($plain, icons!(@art $plain, "", ""))),+
        ];
    };
    (@art $key:literal, $light:literal, $dark:literal) => {
        Artwork {
            light: include_bytes!(concat!("../icons/tray/", $key, $light, ".png")),
            dark: include_bytes!(concat!("../icons/tray/", $key, $dark, ".png")),
        }
    };
}

icons!(
    themed: "lid-cube",
    "box",
    "handle",
    "case",
    "modules",
    "code",
    "launcher",
    "ridge",
    "laptop",
    "iso-ridge",
    "iso-code",
    "iso-nut",
    "iso-drawers",
    "iso-notch",
    "iso-lifted",
    "lid-plain",
    "lid-slot",
    "lid-latch",
    "lid-overhang",
    "lid-panel",
    "lid-split",
    "lid-orange",
    "lid-tower",
    "lid-open",
    "lid-slabs",
    "lid-socket";
    plain: "alt-flat",
    "alt-terminal",
    "alt-four",
    "alt-wrench",
    "alt-monogram",
    "alt-brackets",
    "alt-pixel",
    "alt-glass",
    "classic",
);

pub fn is_icon(key: &str) -> bool {
    ICONS.iter().any(|(k, _)| *k == key)
}

/// The icon with this key, or the default one for a key this version does not know.
fn icon(key: &str, dark_bar: bool) -> tauri::Result<Image<'static>> {
    let art = &ICONS.iter().find(|(k, _)| *k == key).unwrap_or(&ICONS[0]).1;
    Image::from_bytes(if dark_bar { art.dark } else { art.light })
}

/// Key of the icon in the tray, to draw it again when the bar's theme changes.
static CURRENT_ICON: Mutex<String> = Mutex::new(String::new());

/// Shows another icon in the tray. Does nothing on a desktop without one.
pub fn set_icon(app: &AppHandle, key: &str) -> tauri::Result<()> {
    *CURRENT_ICON.lock().expect("tray icon") = key.to_string();
    refresh_icon(app)
}

fn refresh_icon(app: &AppHandle) -> tauri::Result<()> {
    let Some(tray) = app.tray_by_id(TRAY_ID) else { return Ok(()) };
    let key = CURRENT_ICON.lock().expect("tray icon").clone();
    tray.set_icon_templated(Some(icon(&key, platform::tray_bar_is_dark())?))
}

pub fn setup(app: &AppHandle, icon_key: &str) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Toolbox", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &PredefinedMenuItem::separator(app)?, &quit])?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon_templated(icon(icon_key, platform::tray_bar_is_dark())?)
        .tooltip("OpenIDEA Toolbox")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            remember_tray_rect(&event);
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                toggle(tray.app_handle());
            }
        })
        .build(app)?;
    *CURRENT_ICON.lock().expect("tray icon") = icon_key.to_string();
    let handle = app.clone();
    platform::on_tray_bar_theme_change(move || {
        if let Err(e) = refresh_icon(&handle) {
            tracing::warn!(error = %e, "could not redraw the tray icon");
        }
    });

    if let Some(window) = app.get_webview_window(MAIN) {
        #[cfg(target_os = "macos")]
        round_corners(&window);
        // Starts hidden in the tray.
        set_memory_low(&window, true);
        let w = window.clone();
        window.on_window_event(move |event| match event {
            WindowEvent::Focused(false) => {
                let gen = BLUR_GEN.fetch_add(1, Ordering::SeqCst) + 1;
                let blur = Blur {
                    pinned: !HIDE_ON_BLUR.load(Ordering::SeqCst) || DIALOG_OPEN.load(Ordering::SeqCst),
                    shortcut_key_down: platform::system_shortcut_key_down(),
                    launching: now_ms() < GRACE_UNTIL.load(Ordering::SeqCst),
                };
                let still_blurred = move |w: &WebviewWindow| BLUR_GEN.load(Ordering::SeqCst) == gen && !w.is_focused().unwrap_or(false);
                match blur.action() {
                    BlurAction::Stay => {}
                    BlurAction::Hide => hide(&w),
                    BlurAction::HideAfterLaunch => {
                        let w = w.clone();
                        tauri::async_runtime::spawn(async move {
                            tokio::time::sleep(BLUR_HIDE_DELAY).await;
                            if still_blurred(&w) {
                                hide(&w);
                            }
                        });
                    }
                    BlurAction::HideAfterShortcut => {
                        let w = w.clone();
                        tauri::async_runtime::spawn(async move {
                            while platform::system_shortcut_key_down() && BLUR_GEN.load(Ordering::SeqCst) == gen {
                                tokio::time::sleep(SHORTCUT_POLL).await;
                            }
                            tokio::time::sleep(SHORTCUT_SETTLE).await;
                            if still_blurred(&w) {
                                hide(&w);
                            }
                        });
                    }
                }
            }
            WindowEvent::Focused(true) => {
                BLUR_GEN.fetch_add(1, Ordering::SeqCst);
            }
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                hide(&w);
            }
            _ => {}
        });
    }
    Ok(())
}

/// Popover corner radius on macOS (Windows 11 rounds borderless windows itself).
#[cfg(target_os = "macos")]
const MAC_CORNER_RADIUS: f64 = 12.0;

#[cfg(target_os = "macos")]
fn ns_window(w: &WebviewWindow) -> Option<&objc2_app_kit::NSWindow> {
    // SAFETY: Tauri hands out the window's live NSWindow; it outlives this borrow (the popup is
    // never destroyed) and is only touched from the main thread (setup, tray events).
    w.ns_window().ok().map(|p| unsafe { &*(p as *const objc2_app_kit::NSWindow) })
}

/// macOS has no rounded borderless windows: clip the content view's layer and make the window
/// itself clear, so the corners show what is behind it. Public AppKit API only.
#[cfg(target_os = "macos")]
fn round_corners(w: &WebviewWindow) {
    use objc2_app_kit::NSColor;
    let Some(window) = ns_window(w) else { return };
    window.setOpaque(false);
    window.setBackgroundColor(Some(&NSColor::clearColor()));
    if let Some(view) = window.contentView() {
        view.setWantsLayer(true);
        if let Some(layer) = view.layer() {
            layer.setCornerRadius(MAC_CORNER_RADIUS);
            layer.setMasksToBounds(true);
        }
    }
}

/// The shadow of a non-opaque window follows its drawn content: recompute it once visible.
#[cfg(target_os = "macos")]
fn refresh_shadow(w: &WebviewWindow) {
    if let Some(window) = ns_window(w) {
        window.invalidateShadow();
    }
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(MAIN)
}

pub fn show(app: &AppHandle) {
    if let Some(w) = window(app) {
        anchor(&w);
        set_memory_low(&w, false);
        let _ = w.show();
        let _ = w.set_focus();
        #[cfg(target_os = "macos")]
        refresh_shadow(&w);
        // Pick up projects opened in OpenIDEA since the popup was last shown.
        let app = app.clone();
        tauri::async_runtime::spawn(async move { crate::import_recent(&app).await });
    }
}

/// A rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bounds {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Bounds {
    fn center(&self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    fn contains(&self, (x, y): (f64, f64)) -> bool {
        x > self.x && x < self.x + self.width && y > self.y && y < self.y + self.height
    }
}

fn remember_tray_rect(event: &TrayIconEvent) {
    let rect = match event {
        TrayIconEvent::Click { rect, .. }
        | TrayIconEvent::DoubleClick { rect, .. }
        | TrayIconEvent::Enter { rect, .. }
        | TrayIconEvent::Move { rect, .. }
        | TrayIconEvent::Leave { rect, .. } => rect,
        _ => return,
    };
    // Tray events carry physical coordinates; the scale factor is not used for them.
    let p = rect.position.to_physical::<f64>(1.0);
    let s = rect.size.to_physical::<f64>(1.0);
    *TRAY_RECT.lock().expect("tray rect") = Some(Bounds { x: p.x, y: p.y, width: s.width, height: s.height });
}

/// Where the popup goes: against the work-area edge nearest the tray icon, centred on the icon
/// horizontally and kept inside the work area. Without an icon position it takes the corner where
/// the platform's tray usually is: top-right when `prefer_top`, bottom-right otherwise. So does an
/// icon inside the work area: it is in a flyout that closes, not on a panel.
fn place(area: Bounds, tray: Option<Bounds>, size: (f64, f64), margin: f64, prefer_top: bool) -> (f64, f64) {
    let (w, h) = size;
    let (min_x, max_x) = (area.x + margin, (area.x + area.width - w - margin).max(area.x + margin));
    let (min_y, max_y) = (area.y + margin, (area.y + area.height - h - margin).max(area.y + margin));
    match tray.filter(|t| !area.contains(t.center())) {
        Some(t) => {
            let (cx, cy) = t.center();
            let top = cy < area.y + area.height / 2.0;
            ((cx - w / 2.0).clamp(min_x, max_x), if top { min_y } else { max_y })
        }
        None => (max_x, if prefer_top { min_y } else { max_y }),
    }
}

/// Positions the popup next to the tray, on the monitor that holds the icon.
fn anchor(w: &WebviewWindow) {
    let tray = *TRAY_RECT.lock().expect("tray rect");
    let monitor = tray
        .and_then(|t| {
            let (cx, cy) = t.center();
            w.monitor_from_point(cx, cy).ok().flatten()
        })
        .or_else(|| w.primary_monitor().ok().flatten())
        .or_else(|| w.current_monitor().ok().flatten());
    let (Some(monitor), Ok(size)) = (monitor, w.outer_size()) else { return };
    let wa = monitor.work_area();
    let area = Bounds { x: wa.position.x as f64, y: wa.position.y as f64, width: wa.size.width as f64, height: wa.size.height as f64 };
    // macOS: menu bar at the top. Linux: the panel side, judged by where the work area is cut.
    let prefer_top = cfg!(target_os = "macos") || (cfg!(target_os = "linux") && wa.position.y > monitor.position().y);
    let margin = if cfg!(target_os = "macos") { 6.0 } else { 12.0 } * monitor.scale_factor();
    // Windows: in the corner by the clock, like the system's own flyouts. The icon may also sit in
    // the hidden icons flyout, so centring on it would put the popup mid-screen.
    let icon = if cfg!(windows) { None } else { tray };
    let (x, y) = place(area, icon, (size.width as f64, size.height as f64), margin, prefer_top);
    let _ = w.set_position(tauri::PhysicalPosition::new(x.round() as i32, y.round() as i32));
}

fn toggle(app: &AppHandle) {
    if let Some(w) = window(app) {
        if w.is_visible().unwrap_or(false) {
            hide(&w);
        } else {
            show(app);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Bounds = Bounds { x: 0.0, y: 0.0, width: 1920.0, height: 1040.0 };

    #[test]
    fn icon_in_the_hidden_icons_flyout_takes_the_corner() {
        let icon = Bounds { x: 600.0, y: 980.0, width: 32.0, height: 32.0 };
        assert_eq!(place(AREA, Some(icon), (420.0, 680.0), 12.0, false), (1488.0, 348.0));
    }

    #[test]
    fn opens_above_a_bottom_taskbar_icon() {
        let icon = Bounds { x: 1500.0, y: 1045.0, width: 32.0, height: 32.0 };
        assert_eq!(place(AREA, Some(icon), (420.0, 680.0), 12.0, false), (1306.0, 348.0));
    }

    #[test]
    fn opens_below_a_menu_bar_icon_and_stays_on_screen() {
        let area = Bounds { y: 25.0, ..AREA };
        let icon = Bounds { x: 1900.0, y: 0.0, width: 22.0, height: 22.0 };
        // Centred on the icon would overflow the right edge: clamped inside the margin.
        assert_eq!(place(area, Some(icon), (420.0, 680.0), 6.0, true), (1494.0, 31.0));
    }

    #[test]
    fn focus_loss_hides_at_once_unless_something_explains_it() {
        assert_eq!(Blur::default().action(), BlurAction::Hide);
        assert_eq!(Blur { launching: true, ..Blur::default() }.action(), BlurAction::HideAfterLaunch);
        assert_eq!(Blur { pinned: true, shortcut_key_down: true, ..Blur::default() }.action(), BlurAction::Stay);
    }

    #[test]
    fn language_switch_shortcut_waits_for_the_focus_to_come_back() {
        let blur = Blur { shortcut_key_down: true, ..Blur::default() };
        assert_eq!(blur.action(), BlurAction::HideAfterShortcut);
        assert_eq!(Blur { launching: true, ..blur }.action(), BlurAction::HideAfterShortcut);
    }

    #[test]
    fn unknown_icons_fall_back_to_the_default() {
        assert_eq!(ICONS[0].0, crate::application::dto::GeneralSettings::default().icon);
        assert_eq!(icon("gone", true).unwrap().rgba(), icon(ICONS[0].0, true).unwrap().rgba());
        assert!(is_icon("case") && !is_icon("gone"));
    }

    #[test]
    fn every_icon_decodes_at_the_tray_size() {
        let size = if cfg!(target_os = "macos") { 44 } else { 32 };
        for (key, _) in ICONS {
            for dark_bar in [false, true] {
                let image = icon(key, dark_bar).unwrap();
                assert_eq!((image.width(), image.height()), (size, size), "{key}");
            }
        }
    }

    #[test]
    fn the_settings_page_offers_the_same_icons() {
        let ts = include_str!("../../src/lib/icons.ts");
        let groups = &ts[..ts.find("as const").unwrap()];
        let offered: Vec<&str> = groups.split('\'').skip(1).step_by(2).collect();
        assert_eq!(offered, ICONS.iter().map(|(k, _)| *k).collect::<Vec<_>>());
    }

    #[test]
    fn falls_back_to_the_platform_corner() {
        assert_eq!(place(AREA, None, (420.0, 680.0), 12.0, true), (1488.0, 12.0));
        assert_eq!(place(AREA, None, (420.0, 680.0), 12.0, false), (1488.0, 348.0));
    }
}
