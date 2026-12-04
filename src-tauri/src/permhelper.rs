/// permhelper.rs — the "drag LocalFlow into the list" helper (macOS setup).
///
/// When someone clicks Grant Accessibility, System Settings opens on the Accessibility
/// list. LocalFlow isn't always in that list yet, and finding the "+" button and the
/// app in Finder is fiddly. So a small floating card shows up next to System Settings
/// with the LocalFlow icon: drag it into the list and it's added (then turn it on).
/// The card follows the Settings window for a few seconds while it opens, and closes
/// itself once the permission is granted.
use serde::Serialize;
use tauri::Manager;

const W: f64 = 380.0;
const H: f64 = 162.0;

#[derive(Serialize)]
pub struct HelperInfo {
    /// What gets dragged: the LocalFlow.app bundle (or the dev binary).
    app_path: String,
    /// A PNG of the app icon, shown under the cursor while dragging.
    icon_path: String,
}

#[tauri::command]
pub fn perm_helper_info() -> Result<HelperInfo, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let app_path = exe
        .ancestors()
        .find(|p| p.extension().map_or(false, |e| e == "app"))
        .map(|p| p.to_path_buf())
        .unwrap_or(exe);
    let icon = std::env::temp_dir().join("localflow-drag-icon.png");
    if !icon.exists() {
        std::fs::write(&icon, include_bytes!("../icons/64x64.png")).map_err(|e| e.to_string())?;
    }
    Ok(HelperInfo {
        app_path: app_path.to_string_lossy().into_owned(),
        icon_path: icon.to_string_lossy().into_owned(),
    })
}

/// Show the card (pane: "accessibility" or "microphone"; only the name in it changes).
#[tauri::command]
pub fn show_perm_helper(app: tauri::AppHandle, pane: String) -> Result<(), String> {
    let win = match app.get_webview_window("permhelper") {
        Some(w) => w,
        None => tauri::WebviewWindowBuilder::new(
            &app,
            "permhelper",
            tauri::WebviewUrl::App(format!("/permhelper?pane={pane}").into()),
        )
        .title("")
        .inner_size(W, H)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?,
    };
    let _ = win.set_visible_on_all_workspaces(true);
    // Start centred low on the screen, then move next to System Settings once it's up.
    if let Ok(Some(m)) = win.primary_monitor() {
        let s = m.size().to_logical::<f64>(m.scale_factor());
        let _ = win.set_position(tauri::LogicalPosition::new((s.width - W) / 2.0, s.height - H - 90.0));
    }
    let _ = win.show();
    std::thread::spawn(move || {
        // Settings takes a moment to open and may still be animating; follow it briefly.
        for _ in 0..24 {
            std::thread::sleep(std::time::Duration::from_millis(250));
            if !win.is_visible().unwrap_or(false) {
                return;
            }
            if let Some((pos, side)) = spot_next_to_settings(&win) {
                let _ = win.set_position(pos);
                let _ = tauri::Emitter::emit(&win, "permhelper-side", side);
            }
        }
    });
    Ok(())
}

#[tauri::command]
pub fn hide_perm_helper(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("permhelper") {
        let _ = w.close();
    }
}

/// Where the card goes, and which way its arrow points: to the right of System
/// Settings if there's room ("left"), else under it ("up"), else over its bottom edge.
fn spot_next_to_settings(win: &tauri::WebviewWindow) -> Option<(tauri::LogicalPosition<f64>, &'static str)> {
    let (x, y, w, h) = settings_frame()?;
    let screen = win
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| m.size().to_logical::<f64>(m.scale_factor()))
        .unwrap_or(tauri::LogicalSize::new(1440.0, 900.0));
    // The list sits right of the ~215 pt sidebar; its bottom part is where new apps land.
    let right = x + w + 12.0;
    if right + W <= screen.width - 8.0 {
        let py = (y + h - H - 70.0).max(y);
        return Some((tauri::LogicalPosition::new(right, py), "left"));
    }
    const SIDEBAR: f64 = 215.0;
    let px = x + SIDEBAR + ((w - SIDEBAR).max(W) - W) / 2.0;
    let below = y + h + 10.0;
    if below + H <= screen.height - 8.0 {
        return Some((tauri::LogicalPosition::new(px, below), "up"));
    }
    Some((tauri::LogicalPosition::new(px, y + h - H - 18.0), "up"))
}

/// The on-screen frame of the System Settings window (points, top-left origin).
#[cfg(target_os = "macos")]
fn settings_frame() -> Option<(f64, f64, f64, f64)> {
    use core_foundation::base::{CFType, TCFType};
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::number::CFNumber;
    use core_foundation::string::CFString;
    use core_graphics::display::CGDisplay;
    use core_graphics::geometry::CGRect;
    use core_graphics::window::{kCGWindowListExcludeDesktopElements, kCGWindowListOptionOnScreenOnly};

    let list = CGDisplay::window_list_info(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, None)?;
    for item in list.iter() {
        let dict: CFDictionary<CFString, CFType> =
            unsafe { CFDictionary::wrap_under_get_rule(*item as core_foundation::dictionary::CFDictionaryRef) };
        let owner = dict
            .find(CFString::from_static_string("kCGWindowOwnerName"))
            .and_then(|v| v.downcast::<CFString>())
            .map(|s| s.to_string());
        if !matches!(owner.as_deref(), Some("System Settings") | Some("System Preferences")) {
            continue;
        }
        let layer = dict
            .find(CFString::from_static_string("kCGWindowLayer"))
            .and_then(|v| v.downcast::<CFNumber>())
            .and_then(|n| n.to_i64())
            .unwrap_or(0);
        if layer != 0 {
            continue;
        }
        let bounds = dict
            .find(CFString::from_static_string("kCGWindowBounds"))
            .and_then(|v| v.downcast::<CFDictionary>())?;
        let r = CGRect::from_dict_representation(&bounds)?;
        if r.size.width < 300.0 || r.size.height < 200.0 {
            continue;
        }
        return Some((r.origin.x, r.origin.y, r.size.width, r.size.height));
    }
    None
}

#[cfg(not(target_os = "macos"))]
fn settings_frame() -> Option<(f64, f64, f64, f64)> {
    None
}
