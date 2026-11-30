use std::sync::Mutex;
use tauri::{Manager, PhysicalPosition, PhysicalSize, WindowSizeConstraints};

#[tauri::command]
pub fn desktop_fullscreen(enabled:Option<bool>,window:tauri::WebviewWindow)->Result<bool,String>{
    let current=window.is_fullscreen().map_err(|e|e.to_string())?;
    if let Some(enabled)=enabled.filter(|target|*target!=current){
        let config=window.app_handle().config();
        let config=config.app.windows.iter().find(|c|c.label==window.label());
        let shadow=config.is_none_or(|c|c.shadow);
        let resizable=config.is_none_or(|c|c.resizable);
        let previous_resizable=window.is_resizable().map_err(|e|e.to_string())?;
        let maximized=enabled&&window.is_maximized().map_err(|e|e.to_string())?;
        let result=(||{
            // Tao otherwise calculates the fullscreen client area against the maximized work area.
            if maximized{window.unmaximize()?;}
            // Tauri's separate resize-border HWND must not cover a fullscreen webview.
            if enabled{window.set_resizable(false)?;window.set_shadow(false)?;}
            window.set_fullscreen(enabled)?;
            if !enabled{let shadow_result=window.set_shadow(shadow);window.set_resizable(resizable)?;shadow_result?;}
            Ok::<(),tauri::Error>(())
        })();
        if result.is_err() && enabled{let _=window.set_shadow(shadow);let _=window.set_resizable(previous_resizable);if maximized{let _=window.maximize();}}
        result.map_err(|e|e.to_string())?;
    }
    window.is_fullscreen().map_err(|e|e.to_string())
}

struct Restore {
    top: bool,
    resizable: bool,
    maximizable: bool,
    fullscreen: bool,
    constraints: WindowSizeConstraints,
    #[cfg(windows)]
    placement: windows_sys::Win32::UI::WindowsAndMessaging::WINDOWPLACEMENT,
    #[cfg(not(windows))]
    size: PhysicalSize<u32>,
    #[cfg(not(windows))]
    position: PhysicalPosition<i32>,
    #[cfg(not(windows))]
    maximized: bool,
}

impl Restore {
    fn capture(window: &tauri::WebviewWindow) -> Result<Self, String> {
        let config = window
            .app_handle()
            .config()
            .app
            .windows
            .iter()
            .find(|config| config.label == window.label());
        let constraints = config.map(configured_constraints).unwrap_or_default();
        #[cfg(windows)]
        let placement = {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                GetWindowPlacement, WINDOWPLACEMENT,
            };
            let mut placement: WINDOWPLACEMENT = unsafe { std::mem::zeroed() };
            placement.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
            // WINDOWPLACEMENT retains the normal rectangle even when the player is maximized.
            if unsafe {
                GetWindowPlacement(window.hwnd().map_err(|e| e.to_string())?.0, &mut placement)
            } == 0
            {
                return Err(std::io::Error::last_os_error().to_string());
            }
            placement
        };
        Ok(Self {
            resizable: window.is_resizable().map_err(|e|e.to_string())?,
            maximizable: window.is_maximizable().map_err(|e|e.to_string())?,
            top: window.is_always_on_top().map_err(|e| e.to_string())?,
            fullscreen: window.is_fullscreen().map_err(|e| e.to_string())?,
            constraints,
            #[cfg(windows)]
            placement,
            #[cfg(not(windows))]
            size: window.inner_size().map_err(|e| e.to_string())?,
            #[cfg(not(windows))]
            position: window.outer_position().map_err(|e| e.to_string())?,
            #[cfg(not(windows))]
            maximized: window.is_maximized().map_err(|e| e.to_string())?,
        })
    }

    fn apply(&self, window: &tauri::WebviewWindow) -> Result<(), String> {
        window.set_resizable(self.resizable).map_err(|e|e.to_string())?;
        window.set_maximizable(self.maximizable).map_err(|e|e.to_string())?;
        window
            .set_size_constraints(self.constraints)
            .map_err(|e| e.to_string())?;
        window
            .set_always_on_top(self.top)
            .map_err(|e| e.to_string())?;
        #[cfg(windows)]
        if unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::SetWindowPlacement(
                window.hwnd().map_err(|e| e.to_string())?.0,
                &self.placement,
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
        #[cfg(not(windows))]
        {
            window.set_size(self.size).map_err(|e| e.to_string())?;
            window
                .set_position(self.position)
                .map_err(|e| e.to_string())?;
            if self.maximized {
                window.maximize().map_err(|e| e.to_string())?;
            }
        }
        window
            .set_fullscreen(self.fullscreen)
            .map_err(|e| e.to_string())
    }
}

fn configured_constraints(config: &tauri::utils::config::WindowConfig) -> WindowSizeConstraints {
    WindowSizeConstraints {
        min_width: config.min_width.map(|v| tauri::LogicalUnit(v).into()),
        min_height: config.min_height.map(|v| tauri::LogicalUnit(v).into()),
        max_width: config.max_width.map(|v| tauri::LogicalUnit(v).into()),
        max_height: config.max_height.map(|v| tauri::LogicalUnit(v).into()),
    }
}

#[derive(Default)]
pub struct Compact(Mutex<Option<Restore>>);

impl Compact {
    pub fn set(
        &self,
        window: &tauri::WebviewWindow,
        enabled: bool,
        expanded: bool,
    ) -> Result<(), String> {
        let mut saved = self.0.lock().map_err(|e| e.to_string())?;
        let entering = enabled && saved.is_none();
        if entering {
            *saved = Some(Restore::capture(window)?);
        }
        let result = (|| {
            if enabled {
                if entering {
                    window.set_fullscreen(false).map_err(|e| e.to_string())?;
                    window.unmaximize().map_err(|e| e.to_string())?;
                    window
                        .set_size_constraints(WindowSizeConstraints {
                            min_width: Some(tauri::LogicalUnit(380.).into()),
                            min_height: Some(tauri::LogicalUnit(64.).into()),
                            ..Default::default()
                        })
                        .map_err(|e| e.to_string())?;
                    window.set_resizable(false).map_err(|e|e.to_string())?;
                    window.set_maximizable(false).map_err(|e|e.to_string())?;
                    window.set_always_on_top(true).map_err(|e| e.to_string())?;
                }
                let position = window.outer_position().map_err(|e| e.to_string())?;
                let previous_size = window.outer_size().map_err(|e| e.to_string())?;
                window
                    .set_size(tauri::LogicalSize::new(
                        420.,
                        if expanded { 164. } else { 74. },
                    ))
                    .map_err(|e| e.to_string())?;
                if let Some(monitor) = window.current_monitor().map_err(|e| e.to_string())? {
                    let size = window.outer_size().map_err(|e| e.to_string())?;
                    let area = monitor.work_area();
                    let next = resize_position(
                        position,
                        previous_size,
                        size,
                        area.position,
                        area.size,
                        (24. * monitor.scale_factor()) as i32,
                    );
                    if next != position {
                        window.set_position(next).map_err(|e| e.to_string())?;
                    }
                }
            } else if let Some(old) = saved.as_ref() {
                old.apply(window)?;
                *saved = None;
            }
            Ok(())
        })();
        if result.is_err()
            && entering
            && saved.as_ref().is_some_and(|old| old.apply(window).is_ok())
        {
            *saved = None;
        }
        result
    }


}

fn snap_position(
    position: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    origin: PhysicalPosition<i32>,
    area: PhysicalSize<u32>,
    threshold: i32,
) -> PhysicalPosition<i32> {
    let right = origin.x + area.width as i32 - size.width as i32;
    let bottom = origin.y + area.height as i32 - size.height as i32;
    PhysicalPosition::new(
        if (position.x - origin.x).abs() <= threshold {
            origin.x
        } else if (position.x - right).abs() <= threshold {
            right
        } else {
            position.x
        },
        if (position.y - origin.y).abs() <= threshold {
            origin.y
        } else if (position.y - bottom).abs() <= threshold {
            bottom
        } else {
            position.y
        },
    )
}

fn resize_position(
    position: PhysicalPosition<i32>,
    previous: PhysicalSize<u32>,
    size: PhysicalSize<u32>,
    origin: PhysicalPosition<i32>,
    area: PhysicalSize<u32>,
    threshold: i32,
) -> PhysicalPosition<i32> {
    let mut next = position;
    let right = origin.x + area.width as i32;
    let bottom = origin.y + area.height as i32;
    // Keep docked edges anchored while hover expands the player, including above the taskbar.
    if (position.x + previous.width as i32 - right).abs() <= threshold {
        next.x = right - size.width as i32;
    }
    if (position.y + previous.height as i32 - bottom).abs() <= threshold {
        next.y = bottom - size.height as i32;
    }
    next.x = next
        .x
        .clamp(origin.x, (right - size.width as i32).max(origin.x));
    next.y = next
        .y
        .clamp(origin.y, (bottom - size.height as i32).max(origin.y));
    snap_position(next, size, origin, area, threshold)
}

#[tauri::command]
pub fn desktop_compact(
    window: tauri::WebviewWindow,
    enabled: bool,
    expanded: bool,
) -> Result<(), String> {
    window.state::<Compact>().set(&window, enabled, expanded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_uses_taskbar_work_area_negative_monitors_and_scaled_thresholds() {
        let size = PhysicalSize::new(420, 74);
        let origin = PhysicalPosition::new(-1920, 0);
        let area = PhysicalSize::new(1920, 1040);
        assert_eq!(
            snap_position(PhysicalPosition::new(-1910, 400), size, origin, area, 24),
            PhysicalPosition::new(-1920, 400)
        );
        assert_eq!(
            snap_position(PhysicalPosition::new(-440, 953), size, origin, area, 24),
            PhysicalPosition::new(-420, 966)
        );
        assert_eq!(
            snap_position(PhysicalPosition::new(-1884, 400), size, origin, area, 36),
            PhysicalPosition::new(-1920, 400)
        );
        assert_eq!(
            snap_position(PhysicalPosition::new(-1883, 400), size, origin, area, 36),
            PhysicalPosition::new(-1883, 400)
        );
    }

    #[test]
    fn hover_expansion_anchors_docked_edges_and_stays_in_work_area() {
        let origin = PhysicalPosition::new(0, 40);
        let area = PhysicalSize::new(1920, 1000);
        let small = PhysicalSize::new(420, 74);
        let expanded = PhysicalSize::new(420, 164);
        assert_eq!(
            resize_position(
                PhysicalPosition::new(1500, 966),
                small,
                expanded,
                origin,
                area,
                24
            ),
            PhysicalPosition::new(1500, 876)
        );
        assert_eq!(
            resize_position(
                PhysicalPosition::new(1500, 876),
                expanded,
                small,
                origin,
                area,
                24
            ),
            PhysicalPosition::new(1500, 966)
        );
        assert_eq!(
            resize_position(
                PhysicalPosition::new(400, 1000),
                small,
                expanded,
                origin,
                area,
                24
            ),
            PhysicalPosition::new(400, 876)
        );
        assert_eq!(
            resize_position(
                PhysicalPosition::new(400, 200),
                small,
                expanded,
                origin,
                area,
                24
            ),
            PhysicalPosition::new(400, 200)
        );
    }

    #[test]
    fn original_constraints_include_partial_limits() {
        let config: tauri::utils::config::WindowConfig =
            serde_json::from_value(serde_json::json!({
                "label":"main", "minWidth":960, "minHeight":680, "maxWidth":2200,
            }))
            .unwrap();
        let constraints = configured_constraints(&config);
        assert_eq!(constraints.min_width, Some(tauri::LogicalUnit(960.).into()));
        assert_eq!(
            constraints.min_height,
            Some(tauri::LogicalUnit(680.).into())
        );
        assert_eq!(
            constraints.max_width,
            Some(tauri::LogicalUnit(2200.).into())
        );
        assert_eq!(constraints.max_height, None);
    }
}
