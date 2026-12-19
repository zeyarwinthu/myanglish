use std::cell::RefCell;

use windows::Win32::Foundation::{
    D2DERR_RECREATE_TARGET, ERROR_CLASS_ALREADY_EXISTS, HINSTANCE, HMODULE, HWND, LPARAM, LRESULT,
    POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget,
    ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_METRICS, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromRect, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleHandleExW,
};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RegGetValueW,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor,
    LogicalToPhysicalPointForPerMonitorDPI, MDT_EFFECTIVE_DPI, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DROPSHADOW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA,
    GetWindowLongPtrW, HWND_TOPMOST, IDC_ARROW, LoadCursorW, MA_NOACTIVATE, RegisterClassExW,
    SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    UnregisterClassW, WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_PAINT, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows_core::{Error, PCWSTR, Result};

use crate::candidates::{
    self, Colors, GAP, Layout, NUMBER_FONT_SIZE, ROW_RADIUS, Rect, RectF, Rgb, WORD_FONT_SIZE,
};
use crate::guard::guard;
use crate::log;

const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const ACCENT: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent";

static ANCHOR: u8 = 0;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct List {
    pub candidates: Vec<String>,
    pub selected: Option<usize>,
}

pub struct CandidateWindow {
    hwnd: HWND,
    class: Vec<u16>,
    module: HINSTANCE,
    inner: Box<RefCell<Inner>>,
}

struct Inner {
    factory: ID2D1Factory,
    dwrite: IDWriteFactory,
    word_format: IDWriteTextFormat,
    number_format: IDWriteTextFormat,
    target: Option<ID2D1HwndRenderTarget>,
    view: Option<View>,
}

struct View {
    rows: Vec<Vec<u16>>,
    selected: Option<usize>,
    page: usize,
    pages: usize,
    layout: Layout,
    colors: Colors,
    dpi: u32,
    size: D2D_SIZE_U,
}

impl CandidateWindow {
    pub fn new() -> Result<CandidateWindow> {
        let module = this_module()?;
        let class = wide(&format!("MyanglishCandidates-{:x}", module.0.addr()));
        register_class(module, &class)?;
        match create(module, &class) {
            Ok(window) => Ok(window),
            Err(err) => {
                // SAFETY: class is NUL-terminated; no window of it exists, so it can go.
                let _ = unsafe { UnregisterClassW(PCWSTR(class.as_ptr()), Some(module)) };
                Err(err)
            }
        }
    }

    pub fn show(&self, list: &List, anchor: RECT, app: HWND) -> Result<()> {
        let anchor = physical(anchor, app);
        let _scope = DpiScope::per_monitor();
        // SAFETY: anchor is a plain RECT that outlives the call.
        let monitor = unsafe { MonitorFromRect(&anchor, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..MONITORINFO::default()
        };
        // SAFETY: info is writable and its cbSize is set.
        unsafe { GetMonitorInfoW(monitor, &mut info) }.ok()?;
        let (mut dpi, mut dpi_y) = (96, 96);
        // SAFETY: monitor came from MonitorFromRect, and both outputs are writable.
        if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y) }.is_err() {
            dpi = 96;
        }

        let page = candidates::page(list.selected.unwrap_or(0), list.candidates.len());
        let words = list
            .candidates
            .get(page.start..page.end)
            .unwrap_or_default();
        let rows: Vec<Vec<u16>> = words.iter().map(|w| w.encode_utf16().collect()).collect();
        let (size, position) = {
            let Ok(mut inner) = self.inner.try_borrow_mut() else {
                return Ok(());
            };
            let (widths, height) = measure(&inner.dwrite, &inner.word_format, &rows)?;
            let layout = Layout::new(&widths, height, page.count);
            let width = candidates::to_pixels(layout.width, dpi);
            let height = candidates::to_pixels(layout.height, dpi);
            let position = candidates::place(
                rect(anchor),
                width,
                height,
                candidates::to_pixels(GAP, dpi),
                rect(info.rcWork),
            );
            inner.view = Some(View {
                selected: list
                    .selected
                    .and_then(|s| s.checked_sub(page.start))
                    .filter(|i| *i < rows.len()),
                rows,
                page: page.index,
                pages: page.count,
                layout,
                colors: theme(),
                dpi,
                size: D2D_SIZE_U {
                    width: u32::try_from(width).unwrap_or(1),
                    height: u32::try_from(height).unwrap_or(1),
                },
            });
            ((width, height), position)
        };
        // SAFETY: hwnd is this window, created on this thread.
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                position.0,
                position.1,
                size.0,
                size.1,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        }?;
        // SAFETY: as above; it only marks the window for a WM_PAINT.
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
        Ok(())
    }

    pub fn hide(&self) {
        // SAFETY: hwnd is this window, created on this thread.
        let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }
}

impl Drop for CandidateWindow {
    fn drop(&mut self) {
        // SAFETY: hwnd is this window; the pointer to inner is cleared first, so no message
        // sent while the window is destroyed can reach inner.
        unsafe { SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0) };
        // SAFETY: as above; this thread created the window.
        let _ = unsafe { DestroyWindow(self.hwnd) };
        // SAFETY: class is NUL-terminated; this fails harmlessly while another thread of the
        // app still has a window of it.
        let _ = unsafe { UnregisterClassW(PCWSTR(self.class.as_ptr()), Some(self.module)) };
    }
}

fn create(module: HINSTANCE, class: &[u16]) -> Result<CandidateWindow> {
    // SAFETY: plain factory creation; the results are owned interfaces.
    let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }?;
    // SAFETY: as above.
    let factory: ID2D1Factory =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }?;
    let word_format = text_format(&dwrite, "Myanmar Text", WORD_FONT_SIZE, "my-MM")?;
    let number_format = text_format(&dwrite, "Segoe UI", NUMBER_FONT_SIZE, "en-us")?;
    // SAFETY: a plain call on a live text format.
    unsafe { number_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER) }?;
    let inner = Box::new(RefCell::new(Inner {
        factory,
        dwrite,
        word_format,
        number_format,
        target: None,
        view: None,
    }));
    let hwnd = {
        let _scope = DpiScope::per_monitor();
        // SAFETY: class was registered for this module and is NUL-terminated; the window
        // is created hidden, with no parent.
        unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                PCWSTR(class.as_ptr()),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module),
                None,
            )
        }?
    };
    // SAFETY: hwnd is the new window; inner is boxed, so the pointer stays valid until
    // Drop clears it before destroying the window.
    unsafe {
        SetWindowLongPtrW(
            hwnd,
            GWLP_USERDATA,
            std::ptr::from_ref::<RefCell<Inner>>(&inner) as isize,
        )
    };
    let corner = DWMWCP_ROUND;
    // SAFETY: corner is a DWM_WINDOW_CORNER_PREFERENCE that outlives the call; older Windows
    // versions refuse the attribute, which is harmless.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&corner).cast(),
            size_of_val(&corner) as u32,
        )
    };
    Ok(CandidateWindow {
        hwnd,
        class: class.to_vec(),
        module,
        inner,
    })
}

fn register_class(module: HINSTANCE, class: &[u16]) -> Result<()> {
    // SAFETY: a system cursor; no module handle is needed.
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();
    let info = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: CS_DROPSHADOW,
        lpfnWndProc: Some(window_proc),
        hInstance: module,
        hCursor: cursor,
        lpszClassName: PCWSTR(class.as_ptr()),
        ..WNDCLASSEXW::default()
    };
    // SAFETY: info is fully set, and class (NUL-terminated) outlives the call.
    if unsafe { RegisterClassExW(&info) } != 0 {
        return Ok(());
    }
    let err = Error::from_thread();
    if err.code() == ERROR_CLASS_ALREADY_EXISTS.to_hresult() {
        Ok(())
    } else {
        Err(err)
    }
}

fn this_module() -> Result<HINSTANCE> {
    let mut module = HMODULE(std::ptr::null_mut());
    // SAFETY: with FROM_ADDRESS the name is read as an address, and ANCHOR is a static inside
    // this DLL; UNCHANGED_REFCOUNT means the handle needs no FreeLibrary.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(std::ptr::addr_of!(ANCHOR).cast()),
            &mut module,
        )
    }?;
    Ok(module.into())
}

fn text_format(
    dwrite: &IDWriteFactory,
    family: &str,
    size: f32,
    locale: &str,
) -> Result<IDWriteTextFormat> {
    let (family, locale) = (wide(family), wide(locale));
    // SAFETY: both strings are NUL-terminated and outlive the call; no font collection
    // means the system fonts.
    let format = unsafe {
        dwrite.CreateTextFormat(
            PCWSTR(family.as_ptr()),
            None::<&IDWriteFontCollection>,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            PCWSTR(locale.as_ptr()),
        )
    }?;
    // SAFETY: plain calls on the new text format.
    unsafe {
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
    }
    Ok(format)
}

fn measure(
    dwrite: &IDWriteFactory,
    format: &IDWriteTextFormat,
    rows: &[Vec<u16>],
) -> Result<(Vec<f32>, f32)> {
    let mut widths = Vec::with_capacity(rows.len());
    let mut height = 0.0f32;
    for row in rows {
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: row and format outlive the calls; metrics is writable.
        unsafe {
            let layout = dwrite.CreateTextLayout(row, format, 10_000.0, 1_000.0)?;
            layout.GetMetrics(&mut metrics)?;
        }
        widths.push(metrics.widthIncludingTrailingWhitespace);
        height = height.max(metrics.height);
    }
    Ok((widths, height))
}

extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guard(
        "candidate window",
        || LRESULT(0),
        || match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                paint(hwnd);
                LRESULT(0)
            }
            // SAFETY: the default handling, with the arguments Windows passed in.
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        },
    )
}

fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: hwnd is receiving WM_PAINT; EndPaint below balances this.
    unsafe { BeginPaint(hwnd, &mut ps) };
    // SAFETY: GWLP_USERDATA is 0 or the pointer create() stored, which stays valid until
    // Drop clears it; only this thread uses the window.
    let inner = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const RefCell<Inner>;
    // SAFETY: as above.
    if let Some(inner) = unsafe { inner.as_ref() }
        && let Ok(mut inner) = inner.try_borrow_mut()
        && let Err(err) = inner.draw(hwnd)
    {
        log::error("draw the candidates", &err);
    }
    // SAFETY: balances BeginPaint above.
    let _ = unsafe { EndPaint(hwnd, &ps) };
}

impl Inner {
    fn draw(&mut self, hwnd: HWND) -> Result<()> {
        let Inner {
            factory,
            word_format,
            number_format,
            target,
            view,
            ..
        } = self;
        let Some(view) = view else {
            return Ok(());
        };
        let current = match target.take() {
            Some(current) => current,
            None => {
                let properties = D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 0.0,
                    dpiY: 0.0,
                    usage: D2D1_RENDER_TARGET_USAGE_NONE,
                    minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
                };
                let window = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd,
                    pixelSize: view.size,
                    presentOptions: D2D1_PRESENT_OPTIONS_NONE,
                };
                // SAFETY: both property structs outlive the call; hwnd is this window.
                unsafe { factory.CreateHwndRenderTarget(&properties, &window) }?
            }
        };
        // SAFETY: plain calls on a live render target; size outlives the call.
        unsafe {
            current.Resize(&view.size)?;
            current.SetDpi(view.dpi as f32, view.dpi as f32);
            current.BeginDraw();
        }
        let drawn = render(&current, view, word_format, number_format);
        // SAFETY: ends the BeginDraw above.
        match unsafe { current.EndDraw(None, None) } {
            Err(err) if err.code() == D2DERR_RECREATE_TARGET => {
                // SAFETY: it only marks the window for another WM_PAINT.
                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            }
            Err(err) => {
                *target = Some(current);
                return Err(err);
            }
            Ok(()) => *target = Some(current),
        }
        drawn
    }
}

fn render(
    target: &ID2D1RenderTarget,
    view: &View,
    word_format: &IDWriteTextFormat,
    number_format: &IDWriteTextFormat,
) -> Result<()> {
    let colors = &view.colors;
    let layout = &view.layout;
    let brush = |rgb: Rgb| -> Result<ID2D1SolidColorBrush> {
        // SAFETY: the colour outlives the call; the result is an owned brush.
        unsafe { target.CreateSolidColorBrush(&color(rgb), None) }
    };
    let selected = brush(colors.selected)?;
    let accent = brush(colors.accent)?;
    let text = brush(colors.text)?;
    let number = brush(colors.number)?;
    let dot = brush(colors.dot)?;
    let dot_current = brush(colors.dot_current)?;

    // SAFETY: the colour outlives the call.
    unsafe { target.Clear(Some(&color(colors.background))) };
    for (index, word) in view.rows.iter().enumerate() {
        if view.selected == Some(index) {
            // SAFETY: the rectangles and brushes outlive the calls.
            unsafe {
                target.FillRoundedRectangle(&rounded(layout.row(index), ROW_RADIUS), &selected);
                target.FillRoundedRectangle(&rounded(layout.bar(index), 1.5), &accent);
            }
        }
        let digit: Vec<u16> = (index + 1).to_string().encode_utf16().collect();
        // SAFETY: the strings, formats, rectangles and brushes outlive the calls.
        unsafe {
            target.DrawText(
                &digit,
                number_format,
                &d2d(layout.number(index)),
                &number,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
            target.DrawText(
                word,
                word_format,
                &d2d(layout.word(index)),
                &text,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
    if view.pages > 1 {
        for page in 0..view.pages {
            let (x, y) = layout.dot_center(page, view.pages);
            let (radius, fill) = if page == view.page {
                (2.5, &dot_current)
            } else {
                (1.5, &dot)
            };
            let square = RectF {
                left: x - radius,
                top: y - radius,
                right: x + radius,
                bottom: y + radius,
            };
            // SAFETY: the rectangle and brush outlive the call.
            unsafe { target.FillRoundedRectangle(&rounded(square, radius), fill) };
        }
    }
    Ok(())
}

fn physical(rect: RECT, app: HWND) -> RECT {
    if app.0.is_null() {
        return rect;
    }
    let mut start = POINT {
        x: rect.left,
        y: rect.top,
    };
    let mut end = POINT {
        x: rect.right,
        y: rect.bottom,
    };
    // SAFETY: app is the document's window, and both points are writable.
    unsafe {
        let _ = LogicalToPhysicalPointForPerMonitorDPI(Some(app), &mut start);
        let _ = LogicalToPhysicalPointForPerMonitorDPI(Some(app), &mut end);
    }
    RECT {
        left: start.x,
        top: start.y,
        right: end.x,
        bottom: end.y,
    }
}

fn theme() -> Colors {
    let light = registry_dword(PERSONALIZE, "AppsUseLightTheme").is_none_or(|v| v != 0);
    let palette = registry_binary(ACCENT, "AccentPalette");
    candidates::colors(light, palette.as_deref())
}

fn registry_dword(key: &str, value: &str) -> Option<u32> {
    let (key, value) = (wide(key), wide(value));
    let mut data = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: both names are NUL-terminated; data is a writable u32 and size says so.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::from_mut(&mut data).cast()),
            Some(&mut size),
        )
    };
    status.is_ok().then_some(data)
}

fn registry_binary(key: &str, value: &str) -> Option<Vec<u8>> {
    let (key, value) = (wide(key), wide(value));
    let mut data = vec![0u8; 64];
    let mut size = data.len() as u32;
    // SAFETY: both names are NUL-terminated; data is writable for size bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if !status.is_ok() {
        return None;
    }
    data.truncate(size as usize);
    Some(data)
}

struct DpiScope(DPI_AWARENESS_CONTEXT);

impl DpiScope {
    fn per_monitor() -> DpiScope {
        // SAFETY: changes only this thread's DPI awareness; Drop puts the old one back.
        DpiScope(unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
        })
    }
}

impl Drop for DpiScope {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            // SAFETY: restores the awareness this thread had before per_monitor().
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}

fn color(rgb: Rgb) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: f32::from(rgb.0) / 255.0,
        g: f32::from(rgb.1) / 255.0,
        b: f32::from(rgb.2) / 255.0,
        a: 1.0,
    }
}

fn d2d(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

fn rounded(r: RectF, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: d2d(r),
        radiusX: radius,
        radiusY: radius,
    }
}

fn rect(r: RECT) -> Rect {
    Rect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{GetClassInfoExW, IsWindowVisible};

    use super::*;

    #[test]
    fn the_window_starts_hidden_and_its_class_goes_away_with_it() {
        let window = CandidateWindow::new().unwrap();
        let (module, class) = (window.module, window.class.clone());
        // SAFETY: hwnd is the window just made on this thread.
        assert!(!unsafe { IsWindowVisible(window.hwnd) }.as_bool());
        drop(window);
        let mut info = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            ..WNDCLASSEXW::default()
        };
        // SAFETY: class is NUL-terminated and info is writable.
        let found = unsafe { GetClassInfoExW(Some(module), PCWSTR(class.as_ptr()), &mut info) };
        assert!(found.is_err());
    }

    #[test]
    fn colours_convert_to_direct2d() {
        let c = color(Rgb(255, 0, 51));
        assert_eq!((c.r, c.g, c.b, c.a), (1.0, 0.0, 0.2, 1.0));
    }

    #[test]
    fn names_are_nul_terminated() {
        assert_eq!(wide("ab"), vec![0x61, 0x62, 0]);
    }
}
