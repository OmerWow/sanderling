//! Where the window is on the screen, for pages that ask.

use euclid::{Box2D, Point2D, Size2D};
use servo::{DevicePoint, ScreenGeometry, ScreenPoint};

use crate::window::Window;

/// Returns None if the system does not say which screen it is.
pub fn geometry(window: &Window) -> Option<ScreenGeometry> {
    let monitor = window
        .current_monitor()
        .or_else(|| window.primary_monitor())?;
    let size = monitor.size();
    let size = Size2D::new(size.width as i32, size.height as i32);
    // Wayland does not tell where windows are.
    let position = window.outer_position().unwrap_or_default();
    let outer = window.outer_size();
    Some(ScreenGeometry {
        size,
        available_size: available(window).unwrap_or(size),
        window_rect: Box2D::from_origin_and_size(
            Point2D::new(position.x, position.y),
            Size2D::new(outer.width as i32, outer.height as i32),
        ),
    })
}

/// The point on the screen for one on the window, in the pixels that pages count in.
pub fn point(window: &Window, on_window: DevicePoint) -> Option<ScreenPoint> {
    let corner = window.inner_position().ok()?;
    let scale = window.page_scale() as f32;
    Some(ScreenPoint::new(
        (corner.x as f32 + on_window.x) / scale,
        (corner.y as f32 + on_window.y) / scale,
    ))
}

/// Where the mouse is on the window, also while something is dragged from another program, when no
/// events say so. Returns None if the system does not tell.
#[cfg(windows)]
pub fn mouse(window: &Window) -> Option<DevicePoint> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: the window exists as long as `window`, and `point` is a place of the right type.
    let is_known = unsafe {
        GetCursorPos(&mut point) != 0 && ScreenToClient(handle.hwnd.get() as _, &mut point) != 0
    };
    is_known.then(|| DevicePoint::new(point.x as f32, point.y as f32))
}

#[cfg(target_os = "macos")]
pub fn mouse(window: &Window) -> Option<DevicePoint> {
    use objc2_app_kit::NSView;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: the view exists as long as `window`, which only gives its handle to the main thread.
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    let system_window = view.window()?;
    // SAFETY: only reads where the mouse is, on the main thread.
    let point = unsafe { system_window.mouseLocationOutsideOfEventStream() };
    // The view counts from the top.
    let point = view.convertPoint_fromView(point, None);
    let scale = system_window.backingScaleFactor();
    Some(DevicePoint::new(
        (point.x * scale) as f32,
        (point.y * scale) as f32,
    ))
}

/// Only on X11. On Wayland no files can be dropped, which is all that this is for.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn mouse(window: &Window) -> Option<DevicePoint> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::protocol::xproto::ConnectionExt;
    use x11rb::rust_connection::RustConnection;

    thread_local! {
        static CONNECTION: Option<RustConnection> =
            x11rb::connect(None).ok().map(|(connection, _)| connection);
    }

    let id = match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(handle) => handle.window as u32,
        RawWindowHandle::Xcb(handle) => handle.window.get(),
        _ => return None,
    };
    CONNECTION.with(|connection| {
        let pointer = connection.as_ref()?.query_pointer(id).ok()?.reply().ok()?;
        (pointer.same_screen)
            .then(|| DevicePoint::new(f32::from(pointer.win_x), f32::from(pointer.win_y)))
    })
}

/// Whether the mouse is above the window although Windows has just said that it left, which happens
/// when something else was in between for a moment. The next move makes it watch the mouse again.
#[cfg(windows)]
pub fn is_mouse_above(window: &Window) -> bool {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetCursorPos, WindowFromPoint};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = window.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return false;
    };
    let window = handle.hwnd.get() as _;
    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: RECT is plain numbers, for which zero is fine.
    let mut area = unsafe { std::mem::zeroed() };
    // SAFETY: the window exists as long as `handle`, and the others are places of the right type.
    let is_in_window = unsafe {
        GetCursorPos(&mut point) != 0
            && WindowFromPoint(point) == window
            && ScreenToClient(window, &mut point) != 0
            && GetClientRect(window, &mut area) != 0
    };
    is_in_window && (0..area.right).contains(&point.x) && (0..area.bottom).contains(&point.y)
}

/// Only Windows says wrongly that the mouse has left.
#[cfg(not(windows))]
pub fn is_mouse_above(_: &Window) -> bool {
    false
}

/// The size of the screen without the taskbar.
#[cfg(windows)]
fn available(window: &Window) -> Option<Size2D<i32, servo::DevicePixel>> {
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: MONITORINFO is plain numbers, for which zero is fine.
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MONITORINFO>() as u32;
    // SAFETY: the window exists as long as `window`, and `info` has the size it says.
    let is_known = unsafe {
        let monitor = MonitorFromWindow(handle.hwnd.get() as _, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info)
    };
    let area = info.rcWork;
    (is_known != 0).then(|| Size2D::new(area.right - area.left, area.bottom - area.top))
}

/// The size of the screen without the menu bar and the Dock.
#[cfg(target_os = "macos")]
fn available(window: &Window) -> Option<Size2D<i32, servo::DevicePixel>> {
    use objc2_app_kit::NSView;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: the view exists as long as `window`, which only gives its handle to the main thread.
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    let screen = view.window()?.screen()?;
    let (size, scale) = (screen.visibleFrame().size, screen.backingScaleFactor());
    Some(Size2D::new(
        (size.width * scale) as i32,
        (size.height * scale) as i32,
    ))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn available(_: &Window) -> Option<Size2D<i32, servo::DevicePixel>> {
    None
}
