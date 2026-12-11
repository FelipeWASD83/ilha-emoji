//! The window: Win32 without the system frame (the top bar drags it, the edges resize it, Windows 11 rounds the
//! corners and keeps the shadow and the snap layouts), and the message loop.

use crate::gfx::Gfx;
use crate::i18n::Lang;
use crate::ui::{App, Effect};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{w, HSTRING, PCWSTR};

pub const CLASS: PCWSTR = w!("IlhaEmojiWindow");
const WM_APP_INBOX: u32 = WM_APP + 1;
const WM_MOUSELEAVE: u32 = 0x02A3;

static HWND_V: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn hwnd() -> HWND {
    HWND(HWND_V.load(Ordering::SeqCst) as *mut _)
}

fn wake() {
    unsafe {
        let _ = PostMessageW(Some(hwnd()), WM_APP_INBOX, WPARAM(0), LPARAM(0));
    }
}

fn scale_of(h: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(h) };
    if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
}

fn pos(h: HWND, l: LPARAM) -> (f32, f32) {
    let s = scale_of(h);
    ((l.0 & 0xffff) as i16 as f32 / s, ((l.0 >> 16) & 0xffff) as i16 as f32 / s)
}

fn with_app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| {
        let mut b = a.try_borrow_mut().ok()?;
        Some(f(b.as_mut()?))
    })
}

fn redraw(h: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(h), None, false);
    }
}

fn pick_font(h: HWND, lang: Lang) -> Option<PathBuf> {
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let label = HSTRING::from(if lang == Lang::Pt { "Fonte de emoji (.ttf, .ttc)" } else { "Emoji font (.ttf, .ttc)" });
        let spec = HSTRING::from("*.ttf;*.ttc");
        let filters = [COMDLG_FILTERSPEC { pszName: PCWSTR(label.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }];
        let _ = dlg.SetFileTypes(&filters);
        let _ = dlg.SetOptions(FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM);
        dlg.Show(Some(h)).ok()?;
        let item = dlg.GetResult().ok()?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

fn run_effect(h: HWND, e: Effect) {
    unsafe {
        match e {
            Effect::Minimize => {
                let _ = ShowWindow(h, SW_MINIMIZE);
            }
            Effect::ToggleMax => {
                let _ = ShowWindow(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
            }
            Effect::Close => {
                let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            Effect::Import => {
                let lang = with_app(|a| a.lang).unwrap_or(Lang::En);
                let picked = pick_font(h, lang);
                with_app(|a| a.imported_file(picked));
                redraw(h);
            }
            Effect::Open(url) => {
                ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL);
            }
        }
    }
}

extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_NCCALCSIZE if wp.0 != 0 => {
                // the client area is the whole window; maximized, it stops at the screen's work area
                if IsZoomed(h).as_bool() {
                    let p = lp.0 as *mut NCCALCSIZE_PARAMS;
                    let dpi = GetDpiForWindow(h);
                    let fx = GetSystemMetricsForDpi(SM_CXFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                    let fy = GetSystemMetricsForDpi(SM_CYFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                    let r = &mut (*p).rgrc[0];
                    r.left += fx;
                    r.right -= fx;
                    r.top += fy;
                    r.bottom -= fy;
                }
                LRESULT(0)
            }
            WM_NCHITTEST => {
                let x = (lp.0 & 0xffff) as i16 as i32;
                let y = ((lp.0 >> 16) & 0xffff) as i16 as i32;
                let mut wr = RECT::default();
                let _ = GetWindowRect(h, &mut wr);
                let s = scale_of(h);
                let edge = (6.0 * s) as i32;
                if !IsZoomed(h).as_bool() {
                    let (l, r, t, b) = (x < wr.left + edge, x >= wr.right - edge, y < wr.top + edge, y >= wr.bottom - edge);
                    let code = match (l, r, t, b) {
                        (true, _, true, _) => HTTOPLEFT,
                        (_, true, true, _) => HTTOPRIGHT,
                        (true, _, _, true) => HTBOTTOMLEFT,
                        (_, true, _, true) => HTBOTTOMRIGHT,
                        (true, _, _, _) => HTLEFT,
                        (_, true, _, _) => HTRIGHT,
                        (_, _, true, _) => HTTOP,
                        (_, _, _, true) => HTBOTTOM,
                        _ => HTCLIENT,
                    };
                    if code != HTCLIENT {
                        return LRESULT(code as isize);
                    }
                }
                let mut pt = POINT { x, y };
                let _ = ScreenToClient(h, &mut pt);
                let (cx, cy) = (pt.x as f32 / s, pt.y as f32 / s);
                let cap = APP.with(|a| a.try_borrow().ok().and_then(|b| b.as_ref().map(|a| a.is_caption(cx, cy)))).unwrap_or(false);
                LRESULT(if cap { HTCAPTION as isize } else { HTCLIENT as isize })
            }
            WM_GETMINMAXINFO => {
                let mi = lp.0 as *mut MINMAXINFO;
                let s = scale_of(h);
                (*mi).ptMinTrackSize = POINT { x: (920.0 * s) as i32, y: (660.0 * s) as i32 };
                LRESULT(0)
            }
            WM_SIZE => {
                let (wpx, hpx) = ((lp.0 & 0xffff) as u32, ((lp.0 >> 16) & 0xffff) as u32);
                if wpx > 0 && hpx > 0 {
                    let s = scale_of(h);
                    with_app(|a| {
                        a.resize(h, wpx, hpx, s);
                        a.render();
                    });
                }
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let r = &*(lp.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                BeginPaint(h, &mut ps);
                with_app(|a| a.render());
                let _ = EndPaint(h, &ps);
                LRESULT(0)
            }
            WM_ACTIVATE => {
                // the state can change outside the app (sign-in, a Windows update, the command line)
                if (wp.0 & 0xffff) != 0 && with_app(|a| a.refresh()).is_some() {
                    redraw(h);
                }
                DefWindowProcW(h, m, wp, lp)
            }
            WM_MOUSEMOVE => {
                let (x, y) = pos(h, lp);
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut tme);
                if with_app(|a| a.mouse_move(x, y)).unwrap_or(false) {
                    redraw(h);
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                if with_app(|a| a.mouse_leave()).unwrap_or(false) {
                    redraw(h);
                }
                LRESULT(0)
            }
            WM_SETCURSOR if (lp.0 & 0xffff) as u32 == HTCLIENT => {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let _ = ScreenToClient(h, &mut pt);
                let s = scale_of(h);
                let hand = APP.with(|a| a.try_borrow().ok().and_then(|b| b.as_ref().map(|a| a.has_hit(pt.x as f32 / s, pt.y as f32 / s)))).unwrap_or(false);
                if let Ok(c) = LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }) {
                    SetCursor(Some(c));
                }
                LRESULT(1)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = pos(h, lp);
                SetCapture(h);
                with_app(|a| a.mouse_down(x, y));
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let (x, y) = pos(h, lp);
                let _ = ReleaseCapture();
                let effect = with_app(|a| a.mouse_up(x, y)).flatten();
                redraw(h);
                if let Some(e) = effect {
                    run_effect(h, e);
                }
                LRESULT(0)
            }
            WM_APP_INBOX => {
                if with_app(|a| a.drain()).unwrap_or(false) {
                    redraw(h);
                } else if APP.with(|a| a.try_borrow().is_err()) {
                    // busy in a dialog: try again a moment later
                    SetTimer(Some(h), 1, 200, None);
                }
                LRESULT(0)
            }
            WM_TIMER => {
                let _ = KillTimer(Some(h), wp.0);
                wake();
                LRESULT(0)
            }
            WM_KEYDOWN if wp.0 as u16 == VK_F5.0 => {
                with_app(|a| a.refresh());
                redraw(h);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, m, wp, lp),
        }
    }
}

pub fn run(lang: Option<Lang>) -> i32 {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let Ok(inst) = GetModuleHandleW(None) else { return 1 };
        let icon = LoadIconW(Some(inst.into()), PCWSTR(1 as *const u16)).ok();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: inst.into(),
            lpszClassName: CLASS,
            hIcon: icon.unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        });
        let gfx = match Gfx::new() {
            Ok(g) => g,
            Err(e) => {
                let _ = MessageBoxW(None, &HSTRING::from(e.message()), w!("Island Emoji"), MB_ICONERROR);
                return 1;
            }
        };
        let mut app = App::new(gfx, lang);
        app.start_atlas();
        let title = HSTRING::from(crate::i18n::t(app.lang, crate::i18n::K::AppName));
        // size and place: 1180 x 780 DIP in the middle of the primary screen's work area
        let mut work = RECT::default();
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut work as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        let s = GetDpiForSystem() as f32 / 96.0;
        let (ww, wh) = (((1180.0 * s) as i32).min(work.right - work.left), ((780.0 * s) as i32).min(work.bottom - work.top));
        let (x, y) = (work.left + (work.right - work.left - ww) / 2, work.top + (work.bottom - work.top - wh) / 2);
        // tests: ILHA_EMOJI_HIDDEN=1 (only with ILHA_EMOJI_TEST_ROOT) puts the window off every screen, without focus
        let hidden = std::env::var_os("ILHA_EMOJI_TEST_ROOT").is_some() && std::env::var_os("ILHA_EMOJI_HIDDEN").is_some();
        let (x, y, ex) = if hidden { (-32000, -32000, WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) } else { (x, y, WINDOW_EX_STYLE(0)) };
        APP.with(|a| *a.borrow_mut() = Some(app));
        let Ok(h) = CreateWindowExW(ex, CLASS, &title, WS_OVERLAPPEDWINDOW, x, y, ww, wh, None, None, Some(inst.into()), None) else {
            return 1;
        };
        HWND_V.store(h.0 as isize, Ordering::SeqCst);
        *crate::ui::WAKE.lock().unwrap() = Some(wake);
        // the frame stays (shadow, snap layouts, rounded corners); only its drawing is gone
        let margins = windows::Win32::UI::Controls::MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 };
        let _ = DwmExtendFrameIntoClientArea(h, &margins);
        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as *const _, 4);
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as *const _, 4);
        let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        let _ = ShowWindow(h, if hidden { SW_SHOWNOACTIVATE } else { SW_SHOWNORMAL });
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        APP.with(|a| a.borrow_mut().take());
        0
    }
}

/// `--quit`: closes an open window (the Desktop Glow setup and install.ps1 use it before replacing the exe).
pub fn quit_running() -> i32 {
    unsafe {
        let mut n = 0;
        while let Ok(h) = FindWindowW(CLASS, None) {
            if h.is_invalid() {
                break;
            }
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            n += 1;
            std::thread::sleep(std::time::Duration::from_millis(300));
            if n > 10 {
                break;
            }
        }
        0
    }
}
