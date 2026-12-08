use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Position, Size, Url, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

pub const ROOMDROP_LABEL: &str = "roomdrop";
const ROOMDROP_URL: &str = "https://send.961230.xyz";
const ROOMDROP_HOST: &str = "send.961230.xyz";
const ROOMDROP_DEFAULT_WIDTH: f64 = 400.0;
const ROOMDROP_MIN_WIDTH: f64 = 340.0;
const ROOMDROP_MIN_HEIGHT: f64 = 480.0;
const ROOMDROP_GAP: f64 = 8.0;

#[cfg(target_os = "macos")]
fn attach_child_window(main: &WebviewWindow, child: &WebviewWindow) {
    use objc2_app_kit::{NSWindow, NSWindowOrderingMode};

    let (Ok(parent_ptr), Ok(child_ptr)) = (main.ns_window(), child.ns_window()) else {
        return;
    };
    if parent_ptr.is_null() || child_ptr.is_null() {
        return;
    }
    // SAFETY: Tauri guarantees ns_window() returns valid NSWindow pointers on macOS,
    // and callers invoke this on the main thread.
    unsafe {
        let parent = &*(parent_ptr as *const NSWindow);
        let child_win = &*(child_ptr as *const NSWindow);
        child_win.setMovable(false);
        child_win.setMovableByWindowBackground(false);
        parent.addChildWindow_ordered(child_win, NSWindowOrderingMode::Above);
    }
}

#[cfg(target_os = "macos")]
fn detach_child_window(main: &WebviewWindow, child: &WebviewWindow) {
    use objc2_app_kit::NSWindow;

    let (Ok(parent_ptr), Ok(child_ptr)) = (main.ns_window(), child.ns_window()) else {
        return;
    };
    if parent_ptr.is_null() || child_ptr.is_null() {
        return;
    }
    // SAFETY: Valid NSWindow pointers from Tauri on the main thread.
    unsafe {
        let parent = &*(parent_ptr as *const NSWindow);
        let child_win = &*(child_ptr as *const NSWindow);
        parent.removeChildWindow(child_win);
    }
}

#[cfg(not(target_os = "macos"))]
fn attach_child_window(_main: &WebviewWindow, _child: &WebviewWindow) {}

#[cfg(not(target_os = "macos"))]
fn detach_child_window(_main: &WebviewWindow, _child: &WebviewWindow) {}

fn dock_geometry(
    main: &WebviewWindow,
    child: Option<&WebviewWindow>,
) -> Option<(f64, f64, f64, f64)> {
    let scale = main.scale_factor().unwrap_or(1.0);
    let outer_pos = main.outer_position().ok()?;
    let outer_size = main.outer_size().ok()?;

    let main_x = f64::from(outer_pos.x) / scale;
    let main_y = f64::from(outer_pos.y) / scale;
    let main_outer_w = f64::from(outer_size.width) / scale;
    let main_outer_h = f64::from(outer_size.height) / scale;

    // Subtract the companion window's native titlebar chrome so top and bottom align with main.
    let (existing_w, titlebar_h) = match child {
        Some(win) => {
            let c_scale = win.scale_factor().unwrap_or(scale);
            let inner = win.inner_size().ok();
            let outer = win.outer_size().ok();
            let w = inner.map(|s| f64::from(s.width) / c_scale);
            let chrome = match (outer, inner) {
                (Some(o), Some(i)) => (f64::from(o.height) - f64::from(i.height)).max(0.0) / c_scale,
                _ => 28.0,
            };
            (w, chrome)
        }
        None => (None, if cfg!(target_os = "macos") { 28.0 } else { 32.0 }),
    };

    let target_w = existing_w
        .unwrap_or(ROOMDROP_DEFAULT_WIDTH)
        .max(ROOMDROP_MIN_WIDTH);
    let target_h = (main_outer_h - titlebar_h).max(ROOMDROP_MIN_HEIGHT);

    let mut x = main_x + main_outer_w + ROOMDROP_GAP;
    let y = main_y;

    if let Ok(Some(monitor)) = main.current_monitor() {
        let m_scale = monitor.scale_factor();
        let m_pos = monitor.position();
        let m_size = monitor.size();
        let mon_left = f64::from(m_pos.x) / m_scale;
        let mon_right = mon_left + f64::from(m_size.width) / m_scale;

        if x + target_w > mon_right {
            let left_candidate = main_x - target_w - ROOMDROP_GAP;
            if left_candidate >= mon_left {
                x = left_candidate;
            } else {
                x = (mon_right - target_w - 8.0).max(mon_left);
            }
        }
    }

    Some((x, y, target_w, target_h))
}

fn align_companion(main: &WebviewWindow, child: &WebviewWindow, resize: bool) {
    if let Some((x, y, w, h)) = dock_geometry(main, Some(child)) {
        if resize {
            let _ = child.set_size(Size::Logical(LogicalSize::new(w, h)));
        }
        let _ = child.set_position(Position::Logical(LogicalPosition::new(x, y)));
    }
}

pub fn on_main_moved(app: &AppHandle) {
    // On macOS, NSWindow.addChildWindow moves the companion atomically in WindowServer with 0 lag.
    #[cfg(not(target_os = "macos"))]
    {
        if let (Some(main), Some(child)) = (
            app.get_webview_window("main"),
            app.get_webview_window(ROOMDROP_LABEL),
        ) {
            if child.is_visible().unwrap_or(false) {
                align_companion(&main, &child, false);
            }
        }
    }
    #[cfg(target_os = "macos")]
    let _ = app;
}

pub fn on_main_resized(app: &AppHandle) {
    if let (Some(main), Some(child)) = (
        app.get_webview_window("main"),
        app.get_webview_window(ROOMDROP_LABEL),
    ) {
        if child.is_visible().unwrap_or(false) {
            align_companion(&main, &child, true);
        }
    }
}

pub fn destroy_roomdrop(app: &AppHandle) {
    if let Some(child) = app.get_webview_window(ROOMDROP_LABEL) {
        if let Some(main) = app.get_webview_window("main") {
            detach_child_window(&main, &child);
        }
        let _ = child.destroy();
    }
}

fn attach_companion_events(app: AppHandle, win: &WebviewWindow) {
    let win_handle = win.clone();
    win.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            // Hide instead of destroying so room session & P2P connection stay alive.
            api.prevent_close();
            if let Some(main) = app.get_webview_window("main") {
                detach_child_window(&main, &win_handle);
            }
            let _ = win_handle.hide();
            let _ = app.emit_to("main", "roomdrop-visibility", false);
        }
        #[cfg(not(target_os = "macos"))]
        WindowEvent::Moved(_) => {
            // Keep companion docked on platforms without NSWindow.setMovable(false).
            if win_handle.is_visible().unwrap_or(false) {
                if let Some(main) = app.get_webview_window("main") {
                    align_companion(&main, &win_handle, false);
                }
            }
        }
        _ => {}
    });
}

#[tauri::command]
pub fn toggle_roomdrop(app: AppHandle) -> Result<bool, String> {
    let main = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口不存在".to_string())?;

    if let Some(win) = app.get_webview_window(ROOMDROP_LABEL) {
        let visible = win.is_visible().unwrap_or(false);
        if visible {
            let main_c = main.clone();
            let win_c = win.clone();
            let _ = app.run_on_main_thread(move || {
                detach_child_window(&main_c, &win_c);
                let _ = win_c.hide();
            });
            let _ = app.emit_to("main", "roomdrop-visibility", false);
            return Ok(false);
        }

        let main_c = main.clone();
        let win_c = win.clone();
        let _ = app.run_on_main_thread(move || {
            align_companion(&main_c, &win_c, true);
            let _ = win_c.show();
            attach_child_window(&main_c, &win_c);
            let _ = win_c.set_focus();
        });
        let _ = app.emit_to("main", "roomdrop-visibility", true);
        return Ok(true);
    }

    let url = Url::parse(ROOMDROP_URL).map_err(|e| format!("无效地址：{e}"))?;
    let (x, y, w, h) =
        dock_geometry(&main, None).unwrap_or((100.0, 100.0, ROOMDROP_DEFAULT_WIDTH, 672.0));

    let win = WebviewWindowBuilder::new(&app, ROOMDROP_LABEL, WebviewUrl::External(url))
        .title("RoomDrop · send.961230.xyz")
        .inner_size(w, h)
        .min_inner_size(ROOMDROP_MIN_WIDTH, ROOMDROP_MIN_HEIGHT)
        .position(x, y)
        .resizable(false)
        .disable_drag_drop_handler()
        .on_navigation(|target| match target.scheme() {
            "https" => target.host_str() == Some(ROOMDROP_HOST),
            "blob" | "about" => true,
            _ => false,
        })
        .build()
        .map_err(|e| format!("创建 RoomDrop 窗口失败：{e}"))?;

    attach_companion_events(app.clone(), &win);

    // Re-align using actual titlebar height and attach natively on the main thread.
    let main_c = main.clone();
    let win_c = win.clone();
    let _ = app.run_on_main_thread(move || {
        align_companion(&main_c, &win_c, true);
        attach_child_window(&main_c, &win_c);
    });

    let _ = app.emit_to("main", "roomdrop-visibility", true);
    Ok(true)
}
