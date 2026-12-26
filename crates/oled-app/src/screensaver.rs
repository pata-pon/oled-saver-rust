use oled_platform::display::{secondary_displays, DisplayInfo};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    BOOL, COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, DeleteDC,
    DeleteObject, Ellipse, EndPaint, FillRect, GetDC, GetStockObject, InvalidateRect, Rectangle, ReleaseDC,
    SelectObject, SetBkMode, SetDCBrushColor, SetTextColor, TextOutW, BLACK_BRUSH,
    CLIP_DEFAULT_PRECIS, DC_BRUSH, DEFAULT_CHARSET, FF_MODERN, FIXED_PITCH, FW_NORMAL, HBITMAP,
    HBRUSH, HDC, HFONT, HGDIOBJ, NONANTIALIASED_QUALITY, NULL_PEN, OUT_DEFAULT_PRECIS,
    PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, KillTimer, SetCursor, SetLayeredWindowAttributes,
    LoadCursorW, RegisterClassExW, SetTimer, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, CREATESTRUCTW, GWLP_USERDATA, HCURSOR, IDC_ARROW, MA_NOACTIVATE, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SW_SHOWNOACTIVATE, WM_CREATE, WM_DESTROY, WM_ERASEBKGND, WM_MOUSEACTIVATE,
    WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, LWA_ALPHA, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const CLASS_NAME: &str = "OledSaverRustScreenSaver";
const TIMER_ANIM: usize = 1;
const FRAME_MS: u32 = 33;

const PALETTE: [(u8, u8, u8); 5] = [
    (237, 231, 218), // cream ink
    (213, 155, 58),  // Bauhaus yellow
    (199, 74, 62),   // Bauhaus red
    (104, 152, 184), // Bauhaus blue (lifted for dark displays)
    (243, 240, 234), // pale highlight
];

const GLYPHS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ@#$%&*+=<>?/\\|";

static ACTIVE: AtomicBool = AtomicBool::new(false);
static CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);
static WINDOWS: Mutex<Vec<isize>> = Mutex::new(Vec::new());

thread_local! {
    static SCREENS: RefCell<HashMap<isize, Screen>> = RefCell::new(HashMap::new());
}

pub fn is_active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

#[derive(Clone)]
struct LaunchConfig {
    patterns: Vec<u8>,
    opacity: f64,
    speed: f32,
    density: f32,
    display_ids: Vec<String>,
}

static CONFIG: Mutex<LaunchConfig> = Mutex::new(LaunchConfig {
    patterns: Vec::new(),
    opacity: 1.0,
    speed: 1.0,
    density: 1.0,
    display_ids: Vec::new(),
});

pub fn pattern_code(id: &str) -> u8 {
    match oled_core::normalize_pattern(id).as_str() {
        "mascot" => 1,
        "fireflies" => 2,
        "aquarium" => 3,
        _ => 0,
    }
}

/// Starts fullscreen animated screensaver windows on eligible displays using
/// the selected patterns, opacity, speed and density.
pub fn start_with(settings: &oled_core::ScreensaverSettings) -> bool {
    if ACTIVE.load(Ordering::SeqCst) {
        return true;
    }
    let mut patterns: Vec<u8> = settings
        .pattern_ids
        .iter()
        .map(|id| pattern_code(id))
        .collect();
    if patterns.is_empty() {
        patterns.push(0);
    }
    let cfg = LaunchConfig {
        patterns,
        opacity: if settings.opacity.is_finite() { settings.opacity.clamp(0.1, 1.0) } else { 1.0 },
        speed: if settings.speed.is_finite() { settings.speed.clamp(0.25, 4.0) as f32 } else { 1.0 },
        density: if settings.density.is_finite() { settings.density.clamp(0.25, 4.0) as f32 } else { 1.0 },
        display_ids: settings.display_ids.clone(),
    };
    unsafe {
        if !ensure_class() {
            return false;
        }
        let all_secondary = secondary_displays();
        let displays: Vec<_> = if cfg.display_ids.is_empty() {
            all_secondary
        } else {
            let selected: Vec<_> = all_secondary
                .into_iter()
                .filter(|d| cfg.display_ids.iter().any(|id| id.eq_ignore_ascii_case(&d.device_name)))
                .collect();
            if selected.is_empty() { secondary_displays() } else { selected }
        };
        if let Ok(mut guard) = CONFIG.lock() {
            *guard = cfg;
        }
        let mut created = Vec::new();
        for (index, display) in displays.iter().enumerate() {
            if let Some(hwnd) = create_screen_window(display, index) {
                created.push(hwnd);
            }
        }
        if created.is_empty() {
            return false;
        }
        match WINDOWS.lock() {
            Ok(mut guard) => *guard = created,
            Err(poisoned) => *poisoned.into_inner() = created,
        }
        ACTIVE.store(true, Ordering::SeqCst);
    }
    true
}

pub fn stop() {
    let hwnds: Vec<isize> = match WINDOWS.lock() {
        Ok(mut guard) => std::mem::take(&mut *guard),
        Err(poisoned) => std::mem::take(&mut poisoned.into_inner()),
    };
    ACTIVE.store(false, Ordering::SeqCst);
    unsafe {
        for raw in hwnds {
            let _ = DestroyWindow(HWND(raw as *mut c_void));
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn ensure_class() -> bool {
    if CLASS_REGISTERED.load(Ordering::Acquire) {
        return true;
    }
    let class_name = wide(CLASS_NAME);
    let mut wc = WNDCLASSEXW::default();
    wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
    wc.lpfnWndProc = Some(screen_wnd_proc);
    wc.hInstance = GetModuleHandleW(None).unwrap_or_default().into();
    wc.hCursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
    wc.hbrBackground = HBRUSH(GetStockObject(BLACK_BRUSH).0);
    wc.lpszClassName = PCWSTR(class_name.as_ptr());
    if RegisterClassExW(&wc) == 0 {
        return false;
    }
    CLASS_REGISTERED.store(true, Ordering::Release);
    true
}

unsafe fn create_screen_window(display: &DisplayInfo, index: usize) -> Option<isize> {
    if display.width <= 1 || display.height <= 1 {
        return None;
    }
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
        PCWSTR(wide(CLASS_NAME).as_ptr()),
        PCWSTR(wide("").as_ptr()),
        WS_POPUP,
        display.left,
        display.top,
        display.width,
        display.height,
        None,
        None,
        GetModuleHandleW(None).unwrap_or_default(),
        Some(index as *const c_void),
    )
    .ok()?;
    if hwnd.0.is_null() {
        return None;
    }
    let alpha = (CONFIG.lock().map(|c| c.opacity).unwrap_or(1.0) * 255.0).round().clamp(26.0, 255.0) as u8;
    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    let _ = SetWindowPos(
        hwnd,
        windows::Win32::UI::WindowsAndMessaging::HWND_TOPMOST,
        display.left,
        display.top,
        display.width,
        display.height,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
    Some(hwnd.0 as isize)
}

unsafe extern "system" fn screen_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let key = hwnd.0 as isize;
    match msg {
        WM_NCCREATE => {
            let create = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CREATE => {
            let index = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as usize;
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let width = (rect.right - rect.left).max(1);
            let height = (rect.bottom - rect.top).max(1);
            let (pattern, speed, density) = CONFIG
                .lock()
                .map(|c| {
                    let p = if c.patterns.is_empty() { 0 } else { c.patterns[index % c.patterns.len()] };
                    (p, c.speed, c.density)
                })
                .unwrap_or((0, 1.0, 1.0));
            let mut screen = Screen::new(index, width, height, pattern, speed, density);
            if !screen.init(hwnd) {
                return LRESULT(-1);
            }
            SCREENS.with(|screens| {
                screens.borrow_mut().insert(key, screen);
            });
            SetTimer(hwnd, TIMER_ANIM, FRAME_MS, None);
            let _ = InvalidateRect(hwnd, None, BOOL(0));
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_ANIM {
                let advanced = SCREENS.with(|screens| {
                    let mut map = screens.borrow_mut();
                    if let Some(screen) = map.get_mut(&key) {
                        screen.advance();
                        true
                    } else {
                        false
                    }
                });
                if advanced {
                    let _ = InvalidateRect(hwnd, None, BOOL(0));
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut paint);
            SCREENS.with(|screens| {
                if let Some(screen) = screens.borrow().get(&key) {
                    if !screen.mem_dc.0.is_null() {
                        let _ = BitBlt(
                            hdc,
                            0,
                            0,
                            screen.width,
                            screen.height,
                            screen.mem_dc,
                            0,
                            0,
                            SRCCOPY,
                        );
                    }
                }
            });
            let _ = EndPaint(hwnd, &paint);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => {
            // Hide the pointer only while it is directly over a screensaver
            // surface. The global ShowCursor counter is never touched, so the
            // cursor stays visible over the Quick Panel and the rest of the app.
            if (lparam.0 & 0xffff) as u32 == 1 {
                let _ = SetCursor(HCURSOR::default());
                LRESULT(1)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_DESTROY => {
            let _ = KillTimer(hwnd, TIMER_ANIM);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            SCREENS.with(|screens| {
                screens.borrow_mut().remove(&key);
            });
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }

    fn range(&mut self, min: u32, max: u32) -> u32 {
        if max <= min {
            return min;
        }
        min + self.next_u32() % (max - min)
    }

    fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }

    fn palette(&mut self) -> usize {
        match self.range(0, 100) {
            0..=44 => 0,
            45..=74 => 1,
            75..=87 => 2,
            88..=95 => 3,
            _ => 4,
        }
    }
}

struct Column {
    x: i32,
    y: f32,
    speed: f32,
    trail: usize,
    palette: usize,
    seed: u32,
}

struct Particle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    radius: i32,
    palette: usize,
    phase: f32,
}

struct Screen {
    width: i32,
    height: i32,
    cell_h: i32,
    cell_w: i32,
    mem_dc: HDC,
    bitmap: HBITMAP,
    old_bitmap: HGDIOBJ,
    font: HFONT,
    old_font: HGDIOBJ,
    black_brush: HBRUSH,
    columns: Vec<Column>,
    particles: Vec<Particle>,
    rng: Rng,
    tick: u64,
    time: f32,
    last_frame: Instant,
    pattern: u8,
    speed_factor: f32,
    density_factor: f32,
}

impl Screen {
    fn new(index: usize, width: i32, height: i32, pattern: u8, speed_factor: f32, density_factor: f32) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let seed = 0x9E37_79B9_7F4A_7C15u64
            ^ (index as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
            ^ ((width as u64) << 32)
            ^ (height as u64)
            ^ nanos;
        Self {
            width,
            height,
            cell_h: 24,
            cell_w: 18,
            mem_dc: HDC(ptr::null_mut()),
            bitmap: HBITMAP(ptr::null_mut()),
            old_bitmap: HGDIOBJ(ptr::null_mut()),
            font: HFONT(ptr::null_mut()),
            old_font: HGDIOBJ(ptr::null_mut()),
            black_brush: HBRUSH(ptr::null_mut()),
            columns: Vec::new(),
            particles: Vec::new(),
            rng: Rng::new(seed),
            tick: 0,
            time: 0.0,
            last_frame: Instant::now(),
            pattern,
            speed_factor,
            density_factor,
        }
    }

    unsafe fn init(&mut self, hwnd: HWND) -> bool {
        let screen_dc = GetDC(hwnd);
        if screen_dc.0.is_null() {
            return false;
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.0.is_null() {
            ReleaseDC(hwnd, screen_dc);
            return false;
        }
        let bitmap = CreateCompatibleBitmap(screen_dc, self.width, self.height);
        ReleaseDC(hwnd, screen_dc);
        if bitmap.0.is_null() {
            let _ = DeleteDC(mem_dc);
            return false;
        }
        self.mem_dc = mem_dc;
        self.bitmap = bitmap;
        self.old_bitmap = SelectObject(mem_dc, bitmap);
        self.black_brush = HBRUSH(GetStockObject(BLACK_BRUSH).0);

        self.cell_h = (self.height / 26).clamp(18, 72);
        self.cell_w = (self.cell_h * 3 / 4).max(12);
        let font_name = wide("Consolas");
        let font = CreateFontW(
            self.cell_h,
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
            (FIXED_PITCH.0 | FF_MODERN.0) as u32,
            PCWSTR(font_name.as_ptr()),
        );
        if font.0.is_null() {
            self.release_gdi();
            return false;
        }
        self.font = font;
        self.old_font = SelectObject(mem_dc, font);
        SelectObject(mem_dc, GetStockObject(DC_BRUSH));
        SelectObject(mem_dc, GetStockObject(NULL_PEN));
        SetBkMode(mem_dc, TRANSPARENT);

        self.setup_scene();
        self.render();
        self.last_frame = Instant::now();
        true
    }

    unsafe fn release_gdi(&mut self) {
        if self.mem_dc.0.is_null() {
            return;
        }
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
        self.black_brush = HBRUSH(ptr::null_mut());
    }

    fn setup_scene(&mut self) {
        self.columns.clear();
        if self.pattern == 0 {
            let base_cols = (self.width / self.cell_w).max(1) as f32;
            let cols = (base_cols * self.density_factor.max(0.5)).clamp(4.0, 400.0) as usize;
            self.columns.reserve(cols);
            let height = self.height as f32;
            for i in 0..cols {
                let palette = self.rng.palette();
                let trail = (self.rng.range(6, 16) as f32 * self.density_factor.clamp(0.5, 2.5)) as usize;
                let speed = self.cell_h as f32 * self.rng.range(5, 11) as f32 * self.speed_factor;
                let y = self.rng.unit() * (height * 1.6) - height * 0.6;
                let seed = self.rng.next_u32();
                self.columns.push(Column {
                    x: (i as f32 * (self.width as f32 / cols as f32)) as i32 + self.cell_w / 8,
                    y,
                    speed,
                    trail: trail.max(3),
                    palette,
                    seed,
                });
            }
        }

        let base_count = ((self.width as i64 * self.height as i64) / 90_000).clamp(14, 48) as f32;
        let mult = match self.pattern {
            2 => 2.4,
            3 => 0.9,
            1 => 0.45,
            _ => 1.0,
        };
        let count = (base_count * mult * self.density_factor).clamp(6.0, 220.0) as usize;
        self.particles.clear();
        self.particles.reserve(count);
        let (width, height) = (self.width as f32, self.height as f32);
        for _ in 0..count {
            let angle = self.rng.unit() * std::f32::consts::TAU;
            let speed = (14.0 + self.rng.unit() * 42.0) * self.speed_factor;
            self.particles.push(Particle {
                x: self.rng.unit() * width,
                y: self.rng.unit() * height,
                vx: angle.cos() * speed,
                vy: angle.sin() * speed * 0.7,
                radius: self.rng.range(1, 4) as i32,
                palette: self.rng.palette(),
                phase: self.rng.unit() * std::f32::consts::TAU,
            });
        }
    }
    fn advance(&mut self) {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_frame)
            .as_secs_f32()
            .clamp(0.001, 0.1);
        self.last_frame = now;
        self.time += dt;
        self.tick = self.tick.wrapping_add(1);

        let height = self.height as f32;
        let cell_h = self.cell_h as f32;
        for column in &mut self.columns {
            column.y += column.speed * dt * self.speed_factor;
            if column.y - column.trail as f32 * cell_h > height {
                let trail = (self.rng.range(6, 16) as f32 * self.density_factor.clamp(0.5, 2.5)) as usize;
                let speed = cell_h * self.rng.range(5, 11) as f32 * self.speed_factor;
                column.trail = trail;
                column.speed = speed;
                column.palette = self.rng.palette();
                column.y = -(self.rng.unit() * height * 0.3 + trail as f32 * cell_h);
                column.seed = self.rng.next_u32();
            }
        }

        let (width, height) = (self.width as f32, self.height as f32);
        let margin = 16.0;
        let time = self.time;
        let pdt = dt * self.speed_factor;
        for particle in &mut self.particles {
            particle.x += (particle.vx + (time * 0.7 + particle.phase).sin() * 10.0) * pdt;
            particle.y += (particle.vy + (time * 0.9 + particle.phase * 1.7).cos() * 8.0) * pdt;
            if self.pattern == 3 && particle.y < -margin {
                particle.y = height + margin;
            }
            if particle.x < -margin {
                particle.x = width + margin;
            } else if particle.x > width + margin {
                particle.x = -margin;
            }
            if particle.y < -margin {
                particle.y = height + margin;
            } else if particle.y > height + margin {
                particle.y = -margin;
            }
        }

        self.render();
    }

    fn render(&mut self) {
        unsafe {
            if self.mem_dc.0.is_null() || self.black_brush.0.is_null() {
                return;
            }
            render_frame(self);
        }
    }
}

unsafe fn render_frame(screen: &mut Screen) {
    let bounds = RECT {
        left: 0,
        top: 0,
        right: screen.width,
        bottom: screen.height,
    };
    FillRect(screen.mem_dc, &bounds, screen.black_brush);
    match screen.pattern {
        1 => render_mascot(screen, &bounds),
        2 => render_fireflies(screen),
        3 => render_aquarium(screen, &bounds),
        _ => render_glyph_rain(screen),
    }
}

unsafe fn render_glyph_rain(screen: &mut Screen) {
    for particle in &screen.particles {
        let (r, g, b) = PALETTE[particle.palette];
        let cx = particle.x as i32;
        let cy = particle.y as i32;
        let radius = particle.radius;
        SetDCBrushColor(screen.mem_dc, color(r as f32 * 0.28, g as f32 * 0.28, b as f32 * 0.28));
        let _ = Ellipse(screen.mem_dc, cx - radius * 2, cy - radius * 2, cx + radius * 2 + 1, cy + radius * 2 + 1);
        SetDCBrushColor(screen.mem_dc, color(r as f32 * 0.85, g as f32 * 0.85, b as f32 * 0.85));
        let _ = Ellipse(screen.mem_dc, cx - radius, cy - radius, cx + radius + 1, cy + radius + 1);
    }
    let cell_h = screen.cell_h as f32;
    for (index, column) in screen.columns.iter().enumerate() {
        let (r, g, b) = PALETTE[column.palette];
        for k in 0..column.trail {
            let gy = column.y - k as f32 * cell_h;
            if gy + cell_h < 0.0 || gy > screen.height as f32 {
                continue;
            }
            let row = (gy / cell_h).floor() as i64;
            let glyph = glyph_at(column.seed, index, row, screen.tick);
            let text_color = if k == 0 {
                color(
                    r as f32 * 0.25 + 255.0 * 0.75,
                    g as f32 * 0.25 + 255.0 * 0.75,
                    b as f32 * 0.25 + 255.0 * 0.75,
                )
            } else {
                let t = 1.0 - ((k as f32 + 0.5) / (column.trail as f32 + 0.5));
                let fade = 0.85 * t.powf(1.7);
                color(r as f32 * fade, g as f32 * fade, b as f32 * fade)
            };
            SetTextColor(screen.mem_dc, text_color);
            let cell = [glyph];
            let _ = TextOutW(screen.mem_dc, column.x, gy as i32, &cell);
        }
    }
}

unsafe fn render_fireflies(screen: &mut Screen) {
    for particle in &screen.particles {
        let pulse = 0.55 + 0.45 * (screen.time * 2.5 + particle.phase).sin();
        let (r, g, b) = match particle.palette {
            0 => (213.0, 155.0, 58.0),
            1 => (237.0, 231.0, 218.0),
            2 => (199.0, 74.0, 62.0),
            _ => (120.0, 166.0, 196.0),
        };
        let cx = particle.x as i32;
        let cy = particle.y as i32;
        let halo = (particle.radius * 4) + 2;
        SetDCBrushColor(screen.mem_dc, color(r * 0.22 * pulse, g * 0.22 * pulse, b * 0.22 * pulse));
        let _ = Ellipse(screen.mem_dc, cx - halo, cy - halo, cx + halo + 1, cy + halo + 1);
        let glow = particle.radius * 2;
        SetDCBrushColor(screen.mem_dc, color(r * 0.75 * pulse, g * 0.75 * pulse, b * 0.75 * pulse));
        let _ = Ellipse(screen.mem_dc, cx - glow, cy - glow, cx + glow + 1, cy + glow + 1);
        let core = (particle.radius + 1).max(2);
        SetDCBrushColor(screen.mem_dc, color(255.0 * pulse, 245.0 * pulse, 205.0 * pulse));
        let _ = Ellipse(screen.mem_dc, cx - core, cy - core, cx + core + 1, cy + core + 1);
    }
}

unsafe fn render_aquarium(screen: &mut Screen, bounds: &RECT) {
    let dc_brush = HBRUSH(GetStockObject(DC_BRUSH).0);
    SetDCBrushColor(screen.mem_dc, color(22.0, 27.0, 34.0));
    FillRect(screen.mem_dc, bounds, dc_brush);
    // Rising bubbles.
    for particle in &screen.particles {
        let radius = particle.radius + 2;
        let cx = particle.x as i32 + ((screen.time * 0.8 + particle.phase).sin() * 8.0) as i32;
        let cy = particle.y as i32;
        SetDCBrushColor(screen.mem_dc, color(86.0, 134.0, 166.0));
        let _ = Ellipse(screen.mem_dc, cx - radius, cy - radius, cx + radius + 1, cy + radius + 1);
        SetDCBrushColor(screen.mem_dc, color(226.0, 232.0, 236.0));
        let inner = (radius - 1).max(1);
        let _ = Ellipse(screen.mem_dc, cx - inner + 1, cy - inner + 1, cx + inner, cy + inner);
    }
    // Geometric fish gliding across the tank.
    let unit = (screen.height / 40).clamp(6, 28) as i32;
    for i in 0..5 {
        let phase = i as f32 * 1.7;
        let dir = if i % 2 == 0 { 1.0 } else { -1.0 };
        let span = (screen.width as f32 + 240.0).max(300.0);
        let x = if dir > 0.0 {
            ((screen.time * (55.0 + i as f32 * 13.0) + phase * 90.0) % span) - 120.0
        } else {
            screen.width as f32 + 120.0 - ((screen.time * (60.0 + i as f32 * 9.0) + phase * 70.0) % span)
        };
        let y = screen.height as f32 * (0.22 + 0.14 * (i as f32 % 4.0)) + (screen.time * 0.9 + phase).sin() * 28.0;
        let cx = x as i32;
        let cy = y as i32;
        let (r, g, b) = match i % 4 {
            0 => (199.0, 74.0, 62.0),
            1 => (213.0, 155.0, 58.0),
            2 => (104.0, 152.0, 184.0),
            _ => (237.0, 231.0, 218.0),
        };
        SetDCBrushColor(screen.mem_dc, color(r, g, b));
        let _ = Ellipse(screen.mem_dc, cx - unit * 2, cy - unit, cx + unit * 2, cy + unit);
        // tail
        let tail_x = if dir > 0.0 { cx - unit * 3 } else { cx + unit * 2 };
        let _ = Ellipse(screen.mem_dc, tail_x, cy - unit, tail_x + unit, cy + unit);
        // eye
        SetDCBrushColor(screen.mem_dc, color(12.0, 20.0, 28.0));
        let eye_x = if dir > 0.0 { cx + unit } else { cx - unit };
        let _ = Ellipse(screen.mem_dc, eye_x - 2, cy - 4, eye_x + 2, cy);
    }
}

unsafe fn render_mascot(screen: &mut Screen, bounds: &RECT) {
    // Sparse stars.
    for particle in &screen.particles {
        let radius = (particle.radius / 2).max(1);
        let cx = particle.x as i32;
        let cy = particle.y as i32;
        SetDCBrushColor(screen.mem_dc, color(160.0, 155.0, 140.0));
        let _ = Ellipse(screen.mem_dc, cx - radius, cy - radius, cx + radius + 1, cy + radius + 1);
    }
    let w = bounds.right as f32;
    let h = bounds.bottom as f32;
    let unit = (h / 26.0).clamp(8.0, 44.0);
    let cx = w * 0.5 + (screen.time * 0.55).sin() * (w * 0.28);
    let cy = h * 0.5 + (screen.time * 1.9).sin() * unit * 1.1;
    let u = unit;
    // Ground shadow bar.
    SetDCBrushColor(screen.mem_dc, color(28.0, 28.0, 28.0));
    let _ = Rectangle(screen.mem_dc, (cx - u * 3.0) as i32, (h * 0.82) as i32, (cx + u * 3.0) as i32, (h * 0.82 + u * 0.3) as i32);
    // Ears (Bauhaus triangles approximated by squares rotated via stacked bars).
    SetDCBrushColor(screen.mem_dc, color(230.0, 60.0, 45.0));
    let _ = Rectangle(screen.mem_dc, (cx - u * 3.0) as i32, (cy - u * 4.0) as i32, (cx - u * 1.6) as i32, (cy - u * 2.2) as i32);
    let _ = Rectangle(screen.mem_dc, (cx + u * 1.6) as i32, (cy - u * 4.0) as i32, (cx + u * 3.0) as i32, (cy - u * 2.2) as i32);
    // Head.
    SetDCBrushColor(screen.mem_dc, color(244.0, 196.0, 48.0));
    let _ = Rectangle(screen.mem_dc, (cx - u * 3.0) as i32, (cy - u * 2.4) as i32, (cx + u * 3.0) as i32, (cy + u * 1.6) as i32);
    // Body.
    SetDCBrushColor(screen.mem_dc, color(30.0, 100.0, 210.0));
    let _ = Rectangle(screen.mem_dc, (cx - u * 2.2) as i32, (cy + u * 1.6) as i32, (cx + u * 2.2) as i32, (cy + u * 4.6) as i32);
    // Belly square panel.
    SetDCBrushColor(screen.mem_dc, color(243.0, 240.0, 234.0));
    let _ = Rectangle(screen.mem_dc, (cx - u * 0.9) as i32, (cy + u * 2.3) as i32, (cx + u * 0.9) as i32, (cy + u * 3.8) as i32);
    // Feet.
    SetDCBrushColor(screen.mem_dc, color(28.0, 28.0, 28.0));
    let _ = Rectangle(screen.mem_dc, (cx - u * 2.0) as i32, (cy + u * 4.6) as i32, (cx - u * 0.6) as i32, (cy + u * 5.2) as i32);
    let _ = Rectangle(screen.mem_dc, (cx + u * 0.6) as i32, (cy + u * 4.6) as i32, (cx + u * 2.0) as i32, (cy + u * 5.2) as i32);
    // Eyes (blink every couple seconds).
    let blink = (screen.time * 0.9).fract() < 0.08;
    if blink {
        SetDCBrushColor(screen.mem_dc, color(28.0, 28.0, 28.0));
        let _ = Rectangle(screen.mem_dc, (cx - u * 1.9) as i32, (cy - u * 0.6) as i32, (cx - u * 0.8) as i32, (cy - u * 0.3) as i32);
        let _ = Rectangle(screen.mem_dc, (cx + u * 0.8) as i32, (cy - u * 0.6) as i32, (cx + u * 1.9) as i32, (cy - u * 0.3) as i32);
    } else {
        let eye_r = (u * 0.42).max(3.0);
        SetDCBrushColor(screen.mem_dc, color(28.0, 28.0, 28.0));
        for ex in [cx - u * 1.35, cx + u * 1.35] {
            let _ = Ellipse(screen.mem_dc, (ex - eye_r) as i32, (cy - u * 0.9 - eye_r) as i32, (ex + eye_r) as i32, (cy - u * 0.9 + eye_r) as i32);
        }
        SetDCBrushColor(screen.mem_dc, color(243.0, 240.0, 234.0));
        for ex in [cx - u * 1.25, cx + u * 1.45] {
            let _ = Ellipse(screen.mem_dc, (ex) as i32, (cy - u * 1.0) as i32, (ex + u * 0.25) as i32, (cy - u * 0.75) as i32);
        }
    }
    // Small red Bauhaus nose dot.
    SetDCBrushColor(screen.mem_dc, color(230.0, 60.0, 45.0));
    let nose = (u * 0.28).max(2.0);
    let _ = Ellipse(screen.mem_dc, (cx - nose) as i32, (cy + u * 0.15) as i32, (cx + nose) as i32, (cy + u * 0.15 + nose * 2.0) as i32);
}
impl Drop for Screen {
    fn drop(&mut self) {
        unsafe { self.release_gdi() };
    }
}

fn color(r: f32, g: f32, b: f32) -> COLORREF {
    let r = r.clamp(0.0, 255.0) as u32;
    let g = g.clamp(0.0, 255.0) as u32;
    let b = b.clamp(0.0, 255.0) as u32;
    COLORREF(r | (g << 8) | (b << 16))
}

fn glyph_at(seed: u32, column: usize, row: i64, tick: u64) -> u16 {
    let mut h = seed
        ^ (column as u32).wrapping_mul(0x9E37_79B1)
        ^ (row as u32).wrapping_mul(0x85EB_CA6B)
        ^ ((tick / 8) as u32).wrapping_mul(0xC2B2_AE35);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    GLYPHS[(h as usize) % GLYPHS.len()] as u16
}
