use oled_platform::display::enumerate;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, DeleteDC, DeleteObject,
    EndPaint, FillRect, GetDC, GetStockObject, InvalidateRect, ReleaseDC, SelectObject, SetBkMode,
    SetTextColor, TextOutW, BLACK_BRUSH, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    FW_NORMAL, HBITMAP, HBRUSH, HDC, HFONT, HGDIOBJ, NONANTIALIASED_QUALITY, OUT_DEFAULT_PRECIS,
    PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, KillTimer,
    RegisterClassExW, SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, CREATESTRUCTW, GWLP_USERDATA, HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SW_SHOWNOACTIVATE, WM_CREATE, WM_DESTROY, WM_ERASEBKGND, WM_NCCREATE, WM_PAINT,
    WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

const CLASS_NAME: &str = "OledSaverRustCare";
const TIMER_ANIM: usize = 1;
const FRAME_MS: u32 = 40;
const GLYPHS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ@#$%&*+=<>?/\\|";
static CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);
static SEED_COUNTER: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static SURFACES: RefCell<HashMap<isize, CareSurface>> = RefCell::new(HashMap::new());
}

struct Column {
    x: i32,
    y: f32,
    speed: f32,
    len: i32,
    seed: u32,
}

struct CareSurface {
    width: i32,
    height: i32,
    cell_h: i32,
    mem_dc: HDC,
    bitmap: HBITMAP,
    old_bitmap: HGDIOBJ,
    font: HFONT,
    old_font: HGDIOBJ,
    columns: Vec<Column>,
    last: Instant,
    tick: u32,
    rng: u32,
}

impl CareSurface {
    unsafe fn create(hwnd: HWND, width: i32, height: i32) -> Option<Self> {
        let screen_dc = GetDC(hwnd);
        if screen_dc.0.is_null() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bitmap = CreateCompatibleBitmap(screen_dc, width.max(1), height.max(1));
        ReleaseDC(hwnd, screen_dc);
        if mem_dc.0.is_null() || bitmap.0.is_null() {
            if !mem_dc.0.is_null() { let _ = DeleteDC(mem_dc); }
            if !bitmap.0.is_null() { let _ = DeleteObject(bitmap); }
            return None;
        }
        let old_bitmap = SelectObject(mem_dc, bitmap);
        let cell_h = (height / 24).clamp(16, 48);
        let cell_w = (cell_h * 3 / 4).max(12);
        let face = wide("Consolas");
        let font = CreateFontW(
            cell_h,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            NONANTIALIASED_QUALITY.0 as u32,
            0,
            PCWSTR(face.as_ptr()),
        );
        let old_font = if font.0.is_null() { HGDIOBJ(ptr::null_mut()) } else { SelectObject(mem_dc, font) };
        let _ = SetBkMode(mem_dc, TRANSPARENT);
        let _ = SelectObject(mem_dc, GetStockObject(BLACK_BRUSH));
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
        let mut seed = (nanos as u32)
            ^ (SEED_COUNTER.fetch_add(1, Ordering::Relaxed) as u32).wrapping_mul(0x9E37_79B9)
            ^ ((width as u32) << 16)
            ^ height as u32;
        if seed == 0 { seed = 0x1234_5678; }
        let cols = ((width + cell_w - 1) / cell_w).max(1);
        let mut columns = Vec::with_capacity(cols as usize);
        let mut rng = seed;
        for i in 0..cols {
            rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let span = (height + cell_h * 18).max(1) as f32;
            columns.push(Column {
                x: i * cell_w,
                y: -((rng % span as u32) as f32),
                speed: 3.5 + ((rng >> 8) % 100) as f32 * 0.09,
                len: 4 + ((rng >> 16) % 10) as i32,
                seed: (rng >> 4) | 1,
            });
        }
        Some(Self {
            width,
            height,
            cell_h,
            mem_dc,
            bitmap,
            old_bitmap,
            font,
            old_font,
            columns,
            last: Instant::now(),
            tick: 0,
            rng: seed,
        })
    }

    fn advance(&mut self, dt: f32) {
        self.tick = self.tick.wrapping_add(1);
        let dt = dt.clamp(0.0, 0.2);
        for col in &mut self.columns {
            col.y += col.speed * self.cell_h as f32 * dt;
            if col.y - (col.len * self.cell_h) as f32 > self.height as f32 {
                self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                col.y = -((self.rng % 80) as f32);
                col.speed = 3.5 + ((self.rng >> 8) % 100) as f32 * 0.09;
                col.len = 4 + ((self.rng >> 16) % 10) as i32;
                col.seed = (self.rng >> 4) | 1;
            }
        }
    }

    unsafe fn render(&self) {
        let bounds = RECT { left: 0, top: 0, right: self.width, bottom: self.height };
        let black = HBRUSH(GetStockObject(BLACK_BRUSH).0);
        FillRect(self.mem_dc, &bounds, black);
        for col in &self.columns {
            for k in 0..col.len {
                let y = col.y as i32 - k * self.cell_h;
                if y + self.cell_h < 0 || y > self.height {
                    continue;
                }
                let idx = ((col.seed.wrapping_add((k as u32).wrapping_mul(7)).wrapping_add(self.tick / 4)) as usize) % GLYPHS.len();
                let ch = GLYPHS[idx] as u16;
                let (r, g, b) = if k == 0 {
                    (237u8, 231u8, 218u8)
                } else {
                    let fade = (200 - k * 13).clamp(24, 200);
                    ((fade as f32 * 0.96) as u8, (fade as f32 * 0.92) as u8, (fade as f32 * 0.80) as u8)
                };
                SetTextColor(self.mem_dc, COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16)));
                let _ = TextOutW(self.mem_dc, col.x, y, &[ch]);
            }
        }
    }

    unsafe fn release(&mut self) {
        if !self.mem_dc.0.is_null() {
            if !self.old_font.0.is_null() {
                SelectObject(self.mem_dc, self.old_font);
                self.old_font = HGDIOBJ(ptr::null_mut());
            }
            if !self.font.0.is_null() {
                let _ = DeleteObject(self.font);
                self.font = HFONT(ptr::null_mut());
            }
            if !self.old_bitmap.0.is_null() {
                SelectObject(self.mem_dc, self.old_bitmap);
                self.old_bitmap = HGDIOBJ(ptr::null_mut());
            }
            if !self.bitmap.0.is_null() {
                let _ = DeleteObject(self.bitmap);
                self.bitmap = HBITMAP(ptr::null_mut());
            }
            let _ = DeleteDC(self.mem_dc);
            self.mem_dc = HDC(ptr::null_mut());
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn ensure_class() -> bool {
    if CLASS_REGISTERED.load(Ordering::Relaxed) {
        return true;
    }
    let class_name = wide(CLASS_NAME);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(care_wnd_proc),
        hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
        lpszClassName: PCWSTR(class_name.as_ptr()),
        ..Default::default()
    };
    if RegisterClassExW(&wc) == 0 {
        return false;
    }
    CLASS_REGISTERED.store(true, Ordering::Relaxed);
    true
}

unsafe extern "system" fn care_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCCREATE => {
            let cs = lparam.0 as *const CREATESTRUCTW;
            if !cs.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CREATE => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut (i32, i32);
            if !ptr.is_null() {
                let (w, h) = *ptr;
                drop(Box::from_raw(ptr));
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                if let Some(surface) = CareSurface::create(hwnd, w, h) {
                    let key = hwnd.0 as isize;
                    SURFACES.with(|s| { s.borrow_mut().insert(key, surface); });
                    let _ = SetTimer(hwnd, TIMER_ANIM, FRAME_MS, None);
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_ANIM => {
            let key = hwnd.0 as isize;
            SURFACES.with(|s| {
                if let Some(surface) = s.borrow_mut().get_mut(&key) {
                    let now = Instant::now();
                    let dt = now.duration_since(surface.last).as_secs_f32();
                    surface.last = now;
                    surface.advance(dt);
                }
            });
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let key = hwnd.0 as isize;
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let mut blitted = false;
            SURFACES.with(|s| {
                if let Some(surface) = s.borrow().get(&key) {
                    surface.render();
                    let _ = BitBlt(hdc, 0, 0, surface.width, surface.height, surface.mem_dc, 0, 0, SRCCOPY);
                    blitted = true;
                }
            });
            if !blitted {
                let black = HBRUSH(GetStockObject(BLACK_BRUSH).0);
                FillRect(hdc, &rect, black);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_DESTROY => {
            let key = hwnd.0 as isize;
            let _ = KillTimer(hwnd, TIMER_ANIM);
            SURFACES.with(|s| {
                if let Some(mut surface) = s.borrow_mut().remove(&key) {
                    surface.release();
                }
            });
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn create_overlay(x: i32, y: i32, width: i32, height: i32, opacity: f64) -> isize {
    if width <= 1 || height <= 1 || !ensure_class() {
        return 0;
    }
    let boxed: Box<(i32, i32)> = Box::new((width, height));
    let ptr = Box::into_raw(boxed);
    let class = wide(CLASS_NAME);
    let title = wide("OLED Saver Care");
    let hwnd = match CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        PCWSTR(class.as_ptr()),
        PCWSTR(title.as_ptr()),
        WS_POPUP,
        x,
        y,
        width,
        height,
        None,
        None,
        GetModuleHandleW(None).unwrap_or_default(),
        Some(ptr as *const c_void),
    ) {
        Ok(h) => h,
        Err(_) => {
            drop(Box::from_raw(ptr));
            return 0;
        }
    };
    let alpha = (opacity.clamp(0.01, 0.6) * 255.0).round().clamp(1.0, 255.0) as u8;
    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    hwnd.0 as isize
}

pub struct CareManager {
    windows: Vec<isize>,
    deadline: Option<Instant>,
}

impl CareManager {
    pub const fn new() -> Self {
        Self { windows: Vec::new(), deadline: None }
    }

    pub unsafe fn start_fullscreen_on(&mut self, opacity: f64, duration_secs: u32, display_ids: &[String]) -> bool {
        if !self.windows.is_empty() || duration_secs == 0 {
            return false;
        }
        let displays = enumerate();
        let mut chosen: Vec<_> = displays
            .iter()
            .filter(|d| display_ids.is_empty() || display_ids.iter().any(|id| id.eq_ignore_ascii_case(&d.device_name)))
            .collect();
        if chosen.is_empty() && !display_ids.is_empty() {
            chosen = displays.iter().collect();
        }
        for display in chosen {
            let hwnd = create_overlay(display.left, display.top, display.width, display.height, opacity);
            if hwnd != 0 {
                self.windows.push(hwnd);
            }
        }
        if self.windows.is_empty() {
            return false;
        }
        self.deadline = Some(Instant::now() + Duration::from_secs(duration_secs as u64));
        true
    }

    /// Starts a small localized overlay over a stable window region.
    pub unsafe fn start_region(&mut self, x: i32, y: i32, width: i32, height: i32, opacity: f64, duration_secs: u32) -> bool {
        if !self.windows.is_empty() || width < 80 || height < 80 || duration_secs == 0 {
            return false;
        }
        let hwnd = create_overlay(x, y, width, height, opacity);
        if hwnd == 0 {
            return false;
        }
        self.windows.push(hwnd);
        self.deadline = Some(Instant::now() + Duration::from_secs(duration_secs as u64));
        true
    }

    pub fn is_active(&self) -> bool {
        !self.windows.is_empty()
    }

    pub unsafe fn tick(&mut self) {
        if let Some(deadline) = self.deadline {
            if Instant::now() >= deadline {
                self.stop();
            }
        }
    }

    pub unsafe fn stop(&mut self) {
        for raw in self.windows.drain(..) {
            let _ = DestroyWindow(HWND(raw as *mut c_void));
        }
        self.deadline = None;
    }
}
