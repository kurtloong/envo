use std::sync::Arc;

use envo_sync::{SyncEngine, VaultLockState};
use tauri::{
    menu::{MenuBuilder, MenuItem, MenuItemBuilder, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Runtime,
};

pub const TRAY_ID: &str = "main-tray";

pub struct TrayController<R: Runtime> {
    status_item: MenuItem<R>,
}

impl<R: Runtime> TrayController<R> {
    pub fn update_status(&self, engine: &SyncEngine) {
        if let Ok(state) = engine.get_app_state() {
            let label = match state.lock_state {
                VaultLockState::Uninitialized => "状态：未配置".to_string(),
                VaultLockState::Locked => "状态：已锁定".to_string(),
                VaultLockState::Revoked => "状态：设备已吊销".to_string(),
                VaultLockState::Unlocked => {
                    if state.conflict_count > 0 {
                        format!("状态：存在 {} 项冲突", state.conflict_count)
                    } else {
                        format!("状态：已解锁（{} 个项目）", state.project_count)
                    }
                }
            };
            let _ = self.status_item.set_text(label);
        }
    }
}

pub fn setup_tray<R: Runtime>(
    app: &AppHandle<R>,
    engine: Arc<SyncEngine>,
) -> tauri::Result<TrayController<R>> {
    let status_item = MenuItemBuilder::with_id("status", "状态：初始化中...")
        .enabled(false)
        .build(app)?;
    let open_item = MenuItemBuilder::with_id("open", "打开 Envo").build(app)?;
    let sync_item = MenuItemBuilder::with_id("sync", "立即同步").build(app)?;
    let lock_item = MenuItemBuilder::with_id("lock", "锁定保险库").build(app)?;
    let quit_item = MenuItemBuilder::with_id("quit", "退出").build(app)?;

    let menu = MenuBuilder::new(app)
        .item(&status_item)
        .item(&PredefinedMenuItem::separator(app)?)
        .item(&open_item)
        .item(&sync_item)
        .item(&lock_item)
        .item(&PredefinedMenuItem::separator(app)?)
        .item(&quit_item)
        .build()?;

    let builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("Envo — 端到端加密环境同步")
        .show_menu_on_left_click(false)
        .on_menu_event({
            let engine = engine.clone();
            move |app_handle, event| match event.id().as_ref() {
                "open" => show_main_window(app_handle),
                "sync" => {
                    let eng = engine.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = eng.sync_now().await;
                    });
                }
                "lock" => {
                    let _ = engine.lock();
                }
                "quit" => {
                    app_handle.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                position,
                rect,
                ..
            } = event
            {
                if let Err(error) = show_popup(tray.app_handle(), position, rect) {
                    tracing::warn!(%error, "could not open tray panel");
                    show_main_window(tray.app_handle());
                }
            }
        });

    #[cfg(target_os = "macos")]
    let builder = builder
        .icon(tauri::include_image!("icons/tray-template.png"))
        .icon_as_template(true);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.icon(tauri::include_image!("icons/tray.png"));

    builder.build(app)?;
    let controller = TrayController { status_item };
    controller.update_status(&engine);
    Ok(controller)
}

pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

const POPUP: &str = "tray-popup";

fn popup_position(
    icon: (i32, i32, i32, i32),
    area: (i32, i32, i32, i32),
    size: (i32, i32),
    gap: i32,
) -> (i32, i32) {
    let (x, y, width, height) = icon;
    let (left, top, right, bottom) = area;
    let (w, h) = size;
    let below = y + height + gap;
    let above = y - h - gap;
    let preferred = if below + h <= bottom { below } else { above };
    (
        (x + width / 2 - w / 2).clamp(left, (right - w).max(left)),
        preferred.clamp(top, (bottom - h).max(top)),
    )
}

fn show_popup<R: Runtime>(
    app: &AppHandle<R>,
    click: tauri::PhysicalPosition<f64>,
    icon: tauri::Rect,
) -> tauri::Result<()> {
    let window = app
        .get_webview_window(POPUP)
        .expect("configured tray window");
    let monitor = app
        .available_monitors()?
        .into_iter()
        .find(|m| {
            let origin = m.position();
            let size = m.size();
            click.x >= f64::from(origin.x)
                && click.x < f64::from(origin.x) + f64::from(size.width)
                && click.y >= f64::from(origin.y)
                && click.y < f64::from(origin.y) + f64::from(size.height)
        })
        .or(app.primary_monitor()?);
    if let Some(m) = monitor {
        let scale = m.scale_factor();
        let area = m.work_area();
        let origin = icon.position.to_physical::<i32>(scale);
        let extent = icon.size.to_physical::<u32>(scale);
        let size = window
            .inner_size()?
            .to_logical::<f64>(window.scale_factor()?)
            .to_physical::<u32>(scale);
        let (x, y) = popup_position(
            (
                origin.x,
                origin.y,
                extent.width as i32,
                extent.height as i32,
            ),
            (
                area.position.x,
                area.position.y,
                area.position.x + area.size.width as i32,
                area.position.y + area.size.height as i32,
            ),
            (size.width as i32, size.height as i32),
            (4. * scale).round() as i32,
        );
        // AppKit window positions are global logical points. Converting with the
        // destination display's scale also handles moving across Retina displays.
        #[cfg(target_os = "macos")]
        window.set_position(tauri::LogicalPosition::new(
            f64::from(x) / scale,
            f64::from(y) / scale,
        ))?;
        #[cfg(not(target_os = "macos"))]
        window.set_position(tauri::PhysicalPosition::new(x, y))?;
    }
    window.show()?;
    window.set_focus()
}

pub fn setup_popup<R: Runtime>(app: &AppHandle<R>) {
    let popup = app
        .get_webview_window(POPUP)
        .expect("configured tray window");
    let window = popup.clone();
    popup.on_window_event(move |event| match event {
        tauri::WindowEvent::Focused(false) => {
            let _ = window.hide();
        }
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let _ = window.hide();
        }
        _ => {}
    });
}

#[tauri::command]
pub fn open_workspace(app: AppHandle) {
    show_main_window(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchors_at_menu_bar_and_taskbar_and_clamps_to_work_area() {
        assert_eq!(
            popup_position((980, 0, 20, 24), (0, 24, 1000, 800), (320, 240), 4),
            (680, 28)
        );
        assert_eq!(
            popup_position((-50, 760, 24, 40), (-1000, 0, 0, 760), (320, 240), 4),
            (-320, 516)
        );
    }
}
