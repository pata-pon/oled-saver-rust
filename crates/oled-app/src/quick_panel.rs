//! Custom-drawn, anti-aliased Bauhaus Quick Panel (GDI+ vector graphics).
//! Matches the reference dark/light mockups: left control card with circular
//! Pause ring, action buttons, presets and Start with Windows; right display
//! cards with mode selector, sliders, enable toggle and Identify/Inspect.

use super::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;

use windows::core::PCWSTR;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::GdiPlus::*;

const FREDOKA_TTF: &[u8] = include_bytes!("../../../assets/fonts/fredoka/Fredoka-Bold.ttf");
const INTER_REGULAR_TTF: &[u8] = include_bytes!("../../../assets/fonts/inter/Inter-Regular.ttf");
const INTER_BOLD_TTF: &[u8] = include_bytes!("../../../assets/fonts/inter/Inter-Bold.ttf");
// Font faces used by the Quick Panel: 0 = Fredoka Bold (title + Pause ring),
// 1 = Inter Regular, 2 = Inter Bold (everything else).
const FACE_DISPLAY: u8 = 0;
const FACE_BODY: u8 = 1;
const FACE_BOLD: u8 = 2;
const WM_MOUSEMOVE_MSG: u32 = 0x0200;
const WM_LBUTTONDOWN_MSG: u32 = 0x0201;
const WM_LBUTTONUP_MSG2: u32 = 0x0202;
const WM_CAPTURECHANGED_MSG: u32 = 0x0215;
const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
const WM_NCHITTEST_MSG: u32 = 0x0084;
const CLIENT_MIN_H: i32 = 704;
const BODY_Y: f32 = 190.0;
const LEFT_X: f32 = 28.0;
const LEFT_W: f32 = 300.0;
const LEFT_H: f32 = 392.0;
const RIGHT_X: f32 = 352.0;
const CARD_H: f32 = 192.0;
const CARD_GAP: f32 = 18.0;
const RIGHT_MARGIN: f32 = 28.0;
/// Card width in the classic single-column layout (1-2 monitors).
const CARD_W_SINGLE: f32 = 540.0;
/// Widest card used when monitors are tiled in multiple columns.
const CARD_W_MULTI_MAX: f32 = 500.0;
/// Narrowest usable card (dropdown + slider + Identify/Inspect still fit).
const CARD_MIN_W: f32 = 360.0;
/// Space kept below the last card row for the bottom-right Bauhaus decoration.
const BOTTOM_DECO_SPACE: f32 = 108.0;
const MODES: [&str; 5] = ["auto", "hardware", "gamma", "overlay", "off"];
const MODE_LABELS: [&str; 5] = ["AUTO", "HARDWARE DDC", "GAMMA", "OVERLAY", "OFF"];

#[link(name = "user32")]
extern "system" {
    fn SetCapture(hwnd: isize) -> isize;
    fn ReleaseCapture() -> i32;
    fn TrackMouseEvent(tme: *mut TrackMouseEventRaw) -> i32;
}
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: isize, attr: u32, value: *const c_void, size: u32) -> i32;
}

#[repr(C)]
struct TrackMouseEventRaw {
    cb_size: u32,
    flags: u32,
    hwnd_track: isize,
    hover_time: u32,
}

#[derive(Clone, Copy)]
struct Palette {
    bg: u32,
    card: u32,
    border: u32,
    ink: u32,
    muted: u32,
    red: u32,
    yellow: u32,
    blue: u32,
    cream: u32,
    track: u32,
    card_hover: u32,
}

fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg: 0x1A1D22,
            card: 0x242931,
            border: 0x3A404B,
            ink: 0xEDE7DA,
            muted: 0x8F939D,
            red: 0xC74A3E,
            yellow: 0xD59B3A,
            blue: 0x356987,
            cream: 0xE9E2D5,
            track: 0x343944,
            card_hover: 0x2D333D,
        }
    } else {
        Palette {
            bg: 0xF2EFE6,
            card: 0xEBE7DC,
            border: 0xD2CCBF,
            ink: 0x24262A,
            muted: 0x8A8478,
            red: 0xC74A3E,
            yellow: 0xD59B3A,
            blue: 0x3B6F8F,
            cream: 0xF8F5ED,
            track: 0xD6D0C3,
            card_hover: 0xE2DDD1,
        }
    }
}

use std::sync::atomic::{AtomicU32, Ordering};

static TIMER_TICKS: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    Minimize,
    Close,
    Pause,
    Action(usize),
    Screensaver,
    ThemeSwitch,
    Settings,
    Preset(usize),
    StartWindows,
    Mode(usize),
    Slider(usize),
    Use(usize),
    Identify(usize),
    Inspect(usize),
    Dropdown(usize, usize),
}

#[derive(Clone, Copy)]
struct QpState {
    hover: Option<Hit>,
    drag: Option<usize>,
    dropdown: Option<usize>,
    tracking: bool,
    theme_anim: Option<(f32, f32, std::time::Instant)>,
}

thread_local! {
    static UI: RefCell<QpState> = RefCell::new(QpState { hover: None, drag: None, dropdown: None, tracking: false, theme_anim: None });
}

struct GpCtx {
    families: [*mut GpFontFamily; 3],
    _collections: Vec<*mut GpFontCollection>,
    fonts: HashMap<(u8, i32), *mut GpFont>,
    fmt: *mut GpStringFormat,
}

thread_local! {
    static GP: RefCell<Option<GpCtx>> = RefCell::new(None);
}

unsafe fn load_family(bytes: &'static [u8], fallback: &str, collections: &mut Vec<*mut GpFontCollection>) -> *mut GpFontFamily {
    let mut coll: *mut GpFontCollection = std::ptr::null_mut();
    if GdipNewPrivateFontCollection(&mut coll).0 == 0 {
        let _ = GdipPrivateAddMemoryFont(coll, bytes.as_ptr() as *const c_void, bytes.len() as i32);
        let mut list: [*mut GpFontFamily; 1] = [std::ptr::null_mut()];
        let mut found = 0i32;
        if GdipGetFontCollectionFamilyList(coll, &mut list, &mut found).0 == 0 && found > 0 && !list[0].is_null() {
            collections.push(coll);
            return list[0];
        }
    }
    for name in [fallback, "Segoe UI"] {
        let face = wide(name);
        let mut family: *mut GpFontFamily = std::ptr::null_mut();
        if GdipCreateFontFamilyFromName(PCWSTR(face.as_ptr()), std::ptr::null_mut(), &mut family).0 == 0 {
            return family;
        }
    }
    std::ptr::null_mut()
}

unsafe fn init_gp() -> Option<GpCtx> {
    let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    let mut token = 0usize;
    if GdiplusStartup(&mut token, &input, std::ptr::null_mut()).0 != 0 {
        return None;
    }
    let mut collections: Vec<*mut GpFontCollection> = Vec::new();
    let display = load_family(FREDOKA_TTF, "Bahnschrift", &mut collections);
    let body = load_family(INTER_REGULAR_TTF, "Segoe UI", &mut collections);
    let bold = load_family(INTER_BOLD_TTF, "Segoe UI", &mut collections);
    let families = [display, body, bold];
    let mut fmt: *mut GpStringFormat = std::ptr::null_mut();
    let _ = GdipCreateStringFormat(0, 0, &mut fmt);
    let _ = GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);
    let _ = GdipSetStringFormatFlags(fmt, StringFormatFlagsNoWrap.0);
    Some(GpCtx { families, _collections: collections, fonts: HashMap::new(), fmt })
}

unsafe fn with_gp<R>(f: impl FnOnce(&mut GpCtx) -> R) -> Option<R> {
    GP.with(|cell| {
        let mut borrow = cell.borrow_mut();
        if borrow.is_none() {
            *borrow = init_gp();
        }
        borrow.as_mut().map(f)
    })
}

unsafe fn font_for(ctx: &mut GpCtx, face: u8, size: f32) -> *mut GpFont {
    let key = (face, (size * 10.0).round() as i32);
    if let Some(f) = ctx.fonts.get(&key) {
        return *f;
    }
    let mut font: *mut GpFont = std::ptr::null_mut();
    let fam = ctx.families[(face as usize).min(2)];
    if !fam.is_null() {
        let _ = GdipCreateFont(fam, size, FontStyleRegular.0, UnitPixel, &mut font);
    }
    ctx.fonts.insert(key, font);
    font
}

// Cached GDI+ brushes/pens/paths for the Quick Panel (recreated objects per
// primitive were the dominant cost of the 60 ms repaint loop).
thread_local! {
    static BRUSH_CACHE: RefCell<HashMap<u32, *mut GpSolidFill>> = RefCell::new(HashMap::new());
    static PEN_CACHE: RefCell<HashMap<u64, *mut GpPen>> = RefCell::new(HashMap::new());
    static PATH_CACHE: RefCell<HashMap<(i32, i32, i32, i32, i32), *mut GpPath>> = RefCell::new(HashMap::new());
}

unsafe fn solid(_g: *mut GpGraphics, color: u32, alpha: u8) -> *mut GpSolidFill {
    let argb = ((alpha as u32) << 24) | (color & 0x00FF_FFFF);
    BRUSH_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some(brush) = cache.get(&argb) {
            return *brush;
        }
        let mut brush: *mut GpSolidFill = std::ptr::null_mut();
        let _ = GdipCreateSolidFill(argb, &mut brush);
        cache.insert(argb, brush);
        brush
    })
}

unsafe fn cached_pen(color: u32, alpha: u8, width: f32, round_caps: bool) -> *mut GpPen {
    let wq = (width.max(0.1) * 100.0).round().clamp(1.0, 50_000.0) as u64;
    let key = (((alpha as u64) << 56) | (((color & 0x00FF_FFFF) as u64) << 32) | (wq << 1)) | if round_caps { 1 } else { 0 };
    PEN_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some(p) = cache.get(&key) {
            return *p;
        }
        let mut pen: *mut GpPen = std::ptr::null_mut();
        let argb = ((alpha as u32) << 24) | (color & 0x00FF_FFFF);
        if GdipCreatePen1(argb, width, UnitPixel, &mut pen).0 == 0 {
            let _ = GdipSetPenLineJoin(pen, LineJoinRound);
            if round_caps {
                let _ = GdipSetPenStartCap(pen, LineCapRound);
                let _ = GdipSetPenEndCap(pen, LineCapRound);
            }
        }
        cache.insert(key, pen);
        pen
    })
}

unsafe fn fill_rect(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, color: u32, alpha: u8) {
    let b = solid(g, color, alpha);
    if !b.is_null() {
        let _ = GdipFillRectangle(g, b as *mut GpBrush, x, y, w, h);
    }
}

unsafe fn round_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> *mut GpPath {
    let key = (
        (x * 4.0).round() as i32,
        (y * 4.0).round() as i32,
        (w * 4.0).round() as i32,
        (h * 4.0).round() as i32,
        (r * 10.0).round() as i32,
    );
    PATH_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some(p) = cache.get(&key) {
            return *p;
        }
        let mut path: *mut GpPath = std::ptr::null_mut();
        if GdipCreatePath(FillModeAlternate, &mut path).0 == 0 {
            let r = r.min(w * 0.5).min(h * 0.5);
            if r <= 0.0 {
                let _ = GdipAddPathLine(path, x, y, x + w, y);
                let _ = GdipAddPathLine(path, x + w, y, x + w, y + h);
                let _ = GdipAddPathLine(path, x + w, y + h, x, y + h);
                let _ = GdipAddPathLine(path, x, y + h, x, y);
                let _ = GdipClosePathFigure(path);
            } else {
                let d = r * 2.0;
                let _ = GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
                let _ = GdipAddPathLine(path, x + r, y, x + w - r, y);
                let _ = GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
                let _ = GdipAddPathLine(path, x + w, y + r, x + w, y + h - r);
                let _ = GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
                let _ = GdipAddPathLine(path, x + w - r, y + h, x + r, y + h);
                let _ = GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
                let _ = GdipAddPathLine(path, x, y + h - r, x, y + r);
                let _ = GdipClosePathFigure(path);
            }
        }
        cache.insert(key, path);
        path
    })
}

unsafe fn fill_round(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32, alpha: u8) {
    let path = round_path(x, y, w, h, r);
    if path.is_null() { return; }
    let b = solid(g, color, alpha);
    if !b.is_null() {
        let _ = GdipFillPath(g, b as *mut GpBrush, path);
    }
}

unsafe fn stroke_round(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32, width: f32, alpha: u8) {
    let path = round_path(x, y, w, h, r);
    if path.is_null() { return; }
    let pen = cached_pen(color, alpha, width, false);
    if !pen.is_null() {
        let _ = GdipDrawPath(g, pen, path);
    }
}

unsafe fn card(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, pal: &Palette, fill: u32) {
    fill_round(g, x, y, w, h, 14.0, fill, 255);
    stroke_round(g, x, y, w, h, 14.0, pal.border, 1.0, 255);
}

unsafe fn fill_circle(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32, alpha: u8) {
    let b = solid(g, color, alpha);
    if !b.is_null() {
        let _ = GdipFillEllipse(g, b as *mut GpBrush, cx - r, cy - r, r * 2.0, r * 2.0);
    }
}

unsafe fn stroke_circle(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32, width: f32, alpha: u8) {
    let pen = cached_pen(color, alpha, width, false);
    if !pen.is_null() {
        let _ = GdipDrawEllipse(g, pen, cx - r, cy - r, r * 2.0, r * 2.0);
    }
}

unsafe fn line(g: *mut GpGraphics, x1: f32, y1: f32, x2: f32, y2: f32, color: u32, width: f32, alpha: u8) {
    let pen = cached_pen(color, alpha, width, true);
    if !pen.is_null() {
        let _ = GdipDrawLine(g, pen, x1, y1, x2, y2);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn text(
    g: *mut GpGraphics,
    ctx: &mut GpCtx,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size: f32,
    bold: bool,
    color: u32,
    align: StringAlignment,
) {
    text_face(g, ctx, if bold { FACE_BOLD } else { FACE_BODY }, text, x, y, w, h, size, color, align);
}

#[allow(clippy::too_many_arguments)]
unsafe fn text_face(
    g: *mut GpGraphics,
    ctx: &mut GpCtx,
    face: u8,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size: f32,
    color: u32,
    align: StringAlignment,
) {
    let font = font_for(ctx, face, size);
    if font.is_null() { return; }
    let mut utf16: Vec<u16> = text.encode_utf16().collect();
    let _ = GdipSetStringFormatAlign(ctx.fmt, align);
    let rect = RectF { X: x, Y: y, Width: w, Height: h };
    let brush = solid(g, color, 255);
    if !brush.is_null() {
        let _ = GdipDrawString(g, PCWSTR(utf16.as_mut_ptr()), utf16.len() as i32, font, &rect, ctx.fmt, brush as *mut GpBrush);
    }
}

#[derive(Clone)]
struct DisplayLite {
    name: String,
    enabled: bool,
    mode: String,
    extra: u8,
}

struct Model {
    dark: bool,
    paused: bool,
    monitor: bool,
    blackout: bool,
    screensaver: bool,
    start_windows: bool,
    displays: Vec<DisplayLite>,
}

unsafe fn model() -> Model {
    APP.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return Model { dark: true, paused: false, monitor: false, blackout: false, screensaver: false, start_windows: false, displays: Vec::new() };
        };
        // Pick up monitors that were powered on / plugged in since the last tick.
        state.dim_manager.refresh();
        let mut displays = Vec::new();
        for info in state.dim_manager.displays() {
            let ds = ensure_display_setting(state, &info.device_name).clone();
            displays.push(DisplayLite { name: info.display_name().to_string(), enabled: ds.enabled, mode: ds.mode, extra: ds.extra_dim_percent });
        }
        Model {
            dark: state.settings.dark_mode,
            paused: state.paused,
            monitor: state.monitor_enabled,
            blackout: state.secondary_blackout,
            screensaver: screensaver::is_active(),
            start_windows: state.settings.start_with_windows,
            displays,
        }
    })
}

#[derive(Clone, Copy)]
struct CardLayout {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    mode: RectF,
    slider_x: f32,
    slider_w: f32,
    slider_y: f32,
    use_cx: f32,
    use_cy: f32,
    use_area: RectF,
    identify: RectF,
    inspect: RectF,
}

struct Layout {
    win_w: f32,
    left: RectF,
    ring_cx: f32,
    ring_cy: f32,
    ring_r: f32,
    actions: [RectF; 2],
    saver: RectF,
    theme_switch: RectF,
    settings_btn: RectF,
    presets: RectF,
    preset_w: f32,
    preset_label_y: f32,
    start: RectF,
    cards: Vec<CardLayout>,
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> RectF {
    RectF { X: x, Y: y, Width: w, Height: h }
}
fn inside(r: &RectF, x: f32, y: f32) -> bool {
    x >= r.X && x <= r.X + r.Width && y >= r.Y && y <= r.Y + r.Height
}
fn distance(x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    ((x1 - x2) * (x1 - x2) + (y1 - y2) * (y1 - y2)).sqrt()
}

#[repr(C)]
struct WorkRectRaw {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

/// Primary monitor work area (excludes the taskbar), in physical pixels.
/// Falls back to the full primary screen if the query fails.
unsafe fn work_area() -> (f32, f32, f32, f32) {
    let mut wr = WorkRectRaw { left: 0, top: 0, right: 0, bottom: 0 };
    if SystemParametersInfoW(0x0030, 0, &mut wr as *mut WorkRectRaw as *mut c_void, 0) != 0
        && wr.right > wr.left
        && wr.bottom > wr.top
    {
        return (wr.left as f32, wr.top as f32, (wr.right - wr.left) as f32, (wr.bottom - wr.top) as f32);
    }
    (0.0, 0.0, GetSystemMetrics(0) as f32, GetSystemMetrics(1) as f32)
}

/// Card tiling geometry: `cols` columns by `rows` rows with the given card width.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Grid {
    cols: usize,
    rows: usize,
    card_w: f32,
}

fn card_width_for(cols: usize, work_w: f32) -> f32 {
    if cols <= 1 {
        CARD_W_SINGLE
    } else {
        let avail = work_w - RIGHT_X - RIGHT_MARGIN - (cols as f32 - 1.0) * CARD_GAP;
        (avail / cols as f32).clamp(CARD_MIN_W, CARD_W_MULTI_MAX)
    }
}

fn client_width_for(cols: usize, card_w: f32) -> f32 {
    RIGHT_X + cols as f32 * card_w + (cols.max(1) as f32 - 1.0) * CARD_GAP + RIGHT_MARGIN
}

fn client_height_for(rows: usize) -> f32 {
    let rows = rows.max(1) as f32;
    (BODY_Y + rows * CARD_H + (rows - 1.0) * CARD_GAP + BOTTOM_DECO_SPACE).max(CLIENT_MIN_H as f32)
}

/// Chooses a tiling for `n` monitors inside the available work area:
/// 1-2 monitors keep the classic single column (920x704 panel); 3+ monitors
/// tile into as few rows as possible, adding columns when the work area
/// cannot fit more stacked rows.
fn grid_for(n: usize, work_w: f32, work_h: f32) -> Grid {
    let n = n.max(1);
    if n <= 2 {
        return Grid { cols: 1, rows: n, card_w: CARD_W_SINGLE };
    }
    let mut fallback = Grid { cols: 1, rows: n, card_w: CARD_W_SINGLE };
    for cols in 2..=n {
        let rows = (n + cols - 1) / cols;
        let card_w = card_width_for(cols, work_w);
        let w = client_width_for(cols, card_w);
        let h = client_height_for(rows);
        if w <= work_w {
            fallback = Grid { cols, rows, card_w };
            if h <= work_h {
                return fallback;
            }
        }
    }
    fallback
}

fn desired_client_size(n: usize, work_w: f32, work_h: f32) -> (i32, i32) {
    let g = grid_for(n, work_w, work_h);
    let w = client_width_for(g.cols, g.card_w).ceil() as i32;
    let h = client_height_for(g.rows).ceil() as i32;
    (w, h)
}

fn layout_for(w: f32, _h: f32, n: usize, grid: Grid) -> Layout {
    let left = rect(LEFT_X, BODY_Y, LEFT_W, LEFT_H);
    let ring_cx = LEFT_X + LEFT_W * 0.5;
    let ring_cy = BODY_Y + 104.0;
    let ring_r = 70.0;
    let bw = (LEFT_W - 40.0 - 10.0) * 0.5;
    let bx1 = LEFT_X + 20.0;
    let bx2 = bx1 + bw + 10.0;
    let by1 = BODY_Y + 190.0;
    let actions = [rect(bx1, by1, bw, 44.0), rect(bx2, by1, bw, 44.0)];
    let saver = rect(LEFT_X + 20.0, BODY_Y + 242.0, LEFT_W - 40.0, 52.0);
    let presets = rect(LEFT_X + 20.0, BODY_Y + 332.0, LEFT_W - 40.0, 38.0);
    let preset_label_y = BODY_Y + 312.0;
    let start = rect(LEFT_X, BODY_Y + LEFT_H + 16.0, LEFT_W, 46.0);
    let theme_switch = rect(w - 190.0, 44.0, 162.0, 36.0);
    let settings_btn = rect(w - 128.0, 88.0, 100.0, 34.0);
    let card_w = grid.card_w;
    let mut cards = Vec::with_capacity(n);
    for i in 0..n {
        let col = i % grid.cols;
        let row = i / grid.cols;
        let cx = RIGHT_X + col as f32 * (card_w + CARD_GAP);
        let cy = BODY_Y + row as f32 * (CARD_H + CARD_GAP);
        let mode = rect(cx + 24.0, cy + 52.0, 162.0, 40.0);
        let slider_x = cx + 212.0;
        let slider_w = (card_w - 212.0 - 28.0).max(80.0);
        let slider_y = cy + 74.0;
        let use_cx = cx + 36.0;
        let use_cy = cy + 146.0;
        let use_area = rect(cx + 18.0, cy + 122.0, 160.0, 48.0);
        let inspect = rect(cx + card_w - 24.0 - 110.0, cy + 124.0, 110.0, 40.0);
        let identify = rect(inspect.X - 10.0 - 110.0, cy + 124.0, 110.0, 40.0);
        cards.push(CardLayout { x: cx, y: cy, w: card_w, h: CARD_H, mode, slider_x, slider_w, slider_y, use_cx, use_cy, use_area, identify, inspect });
    }
    Layout { win_w: w, left, ring_cx, ring_cy, ring_r, actions, saver, theme_switch, settings_btn, presets, preset_w: presets.Width / 4.0, preset_label_y, start, cards }
}

unsafe fn layout(w: f32, h: f32, n: usize) -> Layout {
    let (_, _, work_w, work_h) = work_area();
    let grid = grid_for(n, work_w, work_h);
    layout_for(w, h, n, grid)
}
fn hit_test(l: &Layout, x: f32, y: f32, dropdown: Option<usize>) -> Option<Hit> {
    let min_r = rect(l.win_w - 94.0, 12.0, 34.0, 30.0);
    let close_r = rect(l.win_w - 52.0, 12.0, 34.0, 30.0);
    if inside(&close_r, x, y) { return Some(Hit::Close); }
    if inside(&min_r, x, y) { return Some(Hit::Minimize); }
    if let Some(di) = dropdown {
        if let Some(card) = l.cards.get(di) {
            let mx = card.mode.X;
            let mw = card.mode.Width;
            let my = card.mode.Y + card.mode.Height + 4.0;
            for k in 0..MODES.len() {
                let item = rect(mx, my + k as f32 * 32.0, mw, 32.0);
                if inside(&item, x, y) {
                    return Some(Hit::Dropdown(di, k));
                }
            }
        }
    }
    if inside(&l.theme_switch, x, y) { return Some(Hit::ThemeSwitch); }
    if inside(&l.settings_btn, x, y) { return Some(Hit::Settings); }
    if distance(x, y, l.ring_cx, l.ring_cy) <= l.ring_r {
        return Some(Hit::Pause);
    }
    for (i, r) in l.actions.iter().enumerate() {
        if inside(r, x, y) { return Some(Hit::Action(i)); }
    }
    if inside(&l.saver, x, y) { return Some(Hit::Screensaver); }
    if inside(&l.presets, x, y) {
        let idx = ((x - l.presets.X) / l.preset_w).floor() as usize;
        return Some(Hit::Preset(idx.min(3)));
    }
    if inside(&l.start, x, y) { return Some(Hit::StartWindows); }
    for (i, card) in l.cards.iter().enumerate() {
        if inside(&card.mode, x, y) { return Some(Hit::Mode(i)); }
        let slider_area = rect(card.slider_x - 12.0, card.slider_y - 26.0, card.slider_w + 24.0, 52.0);
        if inside(&slider_area, x, y) { return Some(Hit::Slider(i)); }
        if inside(&card.use_area, x, y) { return Some(Hit::Use(i)); }
        if inside(&card.identify, x, y) { return Some(Hit::Identify(i)); }
        if inside(&card.inspect, x, y) { return Some(Hit::Inspect(i)); }
        // open dropdown by clicking mode
    }
    None
}

unsafe fn apply_titlebar(hwnd: isize, dark: bool) {
    let flag: i32 = if dark { 1 } else { 0 };
    let _ = DwmSetWindowAttribute(hwnd, 20, &flag as *const i32 as *const c_void, 4);
    let _ = DwmSetWindowAttribute(hwnd, 19, &flag as *const i32 as *const c_void, 4);
    let pref: i32 = 2; // DWMWCP_ROUND
    let _ = DwmSetWindowAttribute(hwnd, 33, &pref as *const i32 as *const c_void, 4);
}

/// Repaints only the 8 px top colour strip (sliding notch) directly onto the
/// window DC. Idle ticks use this instead of a full GDI+ repaint of the panel.
unsafe fn paint_strip(hwnd: isize) {
    let win = windows::Win32::Foundation::HWND(hwnd as *mut c_void);
    let mut rc = RECT::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(win, &mut rc);
    let w = (rc.right - rc.left) as f32;
    let h = (rc.bottom - rc.top) as f32;
    if w < 2.0 || h < 12.0 {
        return;
    }
    let dark = APP.with(|c| c.borrow().as_ref().map(|s| s.settings.dark_mode).unwrap_or(true));
    let hdc = windows::Win32::Graphics::Gdi::GetDC(win);
    if hdc.0.is_null() {
        return;
    }
    with_gp(|_| ());
    let mut g: *mut GpGraphics = std::ptr::null_mut();
    if GdipCreateFromHDC(hdc, &mut g).0 == 0 && !g.is_null() {
        let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        let _ = GdipSetPixelOffsetMode(g, PixelOffsetModeHighQuality);
        let _ = GdipSetClipRect(g, 0.0, 0.0, w, 10.0, CombineModeIntersect);
        let pal = palette(dark);
        fill_rect(g, 0.0, 0.0, w, 8.0, pal.bg, 255);
        let bars = [pal.red, pal.yellow, pal.blue, if dark { pal.bg } else { pal.cream }];
        for (i, c) in bars.iter().enumerate() {
            let x0 = w * i as f32 / 4.0;
            let x1 = w * (i + 1) as f32 / 4.0;
            fill_rect(g, x0, 0.0, x1 - x0 + 0.5, 8.0, *c, 255);
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        let notch = ((now * 0.10).fract() * (w as f64 + 80.0) - 40.0) as f32;
        fill_rect(g, notch, 0.0, 26.0, 8.0, pal.bg, 255);
        stroke_round(g, 0.5, 0.5, w - 1.0, h - 1.0, 10.0, pal.border, 1.0, 220);
        let _ = GdipFlush(g, FlushIntentionFlush);
        let _ = GdipDeleteGraphics(g);
    }
    let _ = windows::Win32::Graphics::Gdi::ReleaseDC(win, hdc);
}

pub unsafe fn refresh() {
    let hwnd = APP.with(|c| c.borrow().as_ref().map(|s| s.panel_hwnd).unwrap_or(0));
    if hwnd != 0 {
        let dark = APP.with(|c| c.borrow().as_ref().map(|s| s.settings.dark_mode).unwrap_or(true));
        apply_titlebar(hwnd, dark);
        let _ = windows::Win32::Graphics::Gdi::InvalidateRect(windows::Win32::Foundation::HWND(hwnd as *mut c_void), None, false);
    }
}

/// Resizes the borderless panel to the tiling for the current monitor count
/// when monitors were added/removed while it was open, keeping it inside the
/// primary work area.
unsafe fn sync_panel_size(hwnd: isize) {
    let count = APP.with(|c| {
        let mut borrow = c.borrow_mut();
        if let Some(state) = borrow.as_mut() {
            state.dim_manager.refresh();
            state.dim_manager.displays().len()
        } else {
            0
        }
    })
    .max(1);
    let (wl, wt, ww, wh) = work_area();
    let (dw, dh) = desired_client_size(count, ww, wh);
    let win = windows::Win32::Foundation::HWND(hwnd as *mut c_void);
    let mut rc = RECT::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(win, &mut rc);
    if rc.right - rc.left == dw && rc.bottom - rc.top == dh {
        return;
    }
    let mut wr = RECT::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(win, &mut wr);
    let mut x = wr.left;
    let mut y = wr.top;
    if (x + dw) as f32 > wl + ww - 8.0 {
        x = (wl + ww - 8.0 - dw as f32) as i32;
    }
    if (y + dh) as f32 > wt + wh - 8.0 {
        y = (wt + wh - 8.0 - dh as f32) as i32;
    }
    if (x as f32) < wl + 8.0 {
        x = (wl + 8.0) as i32;
    }
    if (y as f32) < wt + 8.0 {
        y = (wt + 8.0) as i32;
    }
    let _ = SetWindowPos(hwnd, 0, x, y, dw, dh, 0x0004 | SWP_NOACTIVATE);
}

pub unsafe fn open() {
    let existing = APP.with(|c| c.borrow().as_ref().map(|s| s.panel_hwnd).unwrap_or(0));
    if existing != 0 {
        ShowWindow(existing, 9);
        SetForegroundWindow(existing);
        sync_panel_size(existing);
        refresh();
        return;
    }
    let count = APP.with(|c| {
        let mut borrow = c.borrow_mut();
        if let Some(state) = borrow.as_mut() {
            state.dim_manager.refresh();
            state.dim_manager.displays().len()
        } else {
            0
        }
    })
    .max(1);
    let (wl, wt, ww, wh) = work_area();
    let (outer_w, outer_h) = desired_client_size(count, ww, wh);
    let x = ((wl + ww) - outer_w as f32 - 32.0).max(wl + 8.0) as i32;
    let y = ((wt + wh) - outer_h as f32 - 72.0).max(wt + 8.0) as i32;
    let class = wide("OledSaverRustPanel");
    let title = wide("OLED Saver");
    let hwnd = match windows::Win32::UI::WindowsAndMessaging::CreateWindowExW(
        windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(0),
        PCWSTR(class.as_ptr()),
        PCWSTR(title.as_ptr()),
        windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x8000_0000), // borderless WS_POPUP
        x,
        y,
        outer_w,
        outer_h,
        None,
        None,
        windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default(),
        None,
    ) {
        std::result::Result::Ok(h) => h,
        Err(_) => return,
    };
    let raw = hwnd.0 as isize;
    APP.with(|c| { if let Some(s) = c.borrow_mut().as_mut() { s.panel_hwnd = raw; } });
    UI.with(|u| { *u.borrow_mut() = QpState { hover: None, drag: None, dropdown: None, tracking: false, theme_anim: None }; });
    let dark = APP.with(|c| c.borrow().as_ref().map(|s| s.settings.dark_mode).unwrap_or(true));
    apply_titlebar(raw, dark);
    let _ = ShowWindow(raw, 5);
    let _ = SetForegroundWindow(raw);
    let _ = SetTimer(raw, 1, 60, 0);
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_panel(g: *mut GpGraphics, ctx: &mut GpCtx, w: f32, h: f32, m: &Model, ui: &QpState) {
    let pal = palette(m.dark);
    let l = layout(w, h, m.displays.len());
    // Background.
    fill_rect(g, 0.0, 0.0, w, h, pal.bg, 255);
    stroke_round(g, 0.5, 0.5, w - 1.0, h - 1.0, 10.0, pal.border, 1.0, 220);
    // Top four-colour bar with slow sliding notch.
    let bar_colors = [pal.red, pal.yellow, pal.blue, if m.dark { pal.bg } else { pal.cream }];
    for (i, c) in bar_colors.iter().enumerate() {
        let x0 = w * i as f32 / 4.0;
        let x1 = w * (i + 1) as f32 / 4.0;
        fill_rect(g, x0, 0.0, x1 - x0 + 0.5, 8.0, *c, 255);
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    let notch = ((now * 0.10).fract() * (w as f64 + 80.0) - 40.0) as f32;
    fill_rect(g, notch, 0.0, 26.0, 8.0, pal.bg, 255);

    // Custom window buttons (borderless frame).
    let min_r = rect(w - 94.0, 12.0, 34.0, 30.0);
    let close_r = rect(w - 52.0, 12.0, 34.0, 30.0);
    if ui.hover == Some(Hit::Minimize) {
        fill_round(g, min_r.X, min_r.Y, min_r.Width, min_r.Height, 7.0, pal.card_hover, 255);
    }
    if ui.hover == Some(Hit::Close) {
        fill_round(g, close_r.X, close_r.Y, close_r.Width, close_r.Height, 7.0, pal.red, 255);
    }
    let min_c = if ui.hover == Some(Hit::Minimize) { pal.ink } else { pal.muted };
    let close_c = if ui.hover == Some(Hit::Close) { pal.cream } else { pal.muted };
    line(g, min_r.X + 10.0, min_r.Y + 15.0, min_r.X + 24.0, min_r.Y + 15.0, min_c, 1.6, 255);
    line(g, close_r.X + 10.5, close_r.Y + 9.5, close_r.X + 23.5, close_r.Y + 22.5, close_c, 1.6, 255);
    line(g, close_r.X + 23.5, close_r.Y + 9.5, close_r.X + 10.5, close_r.Y + 22.5, close_c, 1.6, 255);

    // Header: big title + geometric logo beside it. The title width is measured
    // once so the logo always sits to the right of the text (Fredoka Bold is
    // wider than the previous display face) and is vertically centred on the
    // title's cap height.
    const TITLE_TEXT: &str = "OLED SAVER";
    const TITLE_SIZE: f32 = 62.0;
    text_face(g, ctx, FACE_DISPLAY, TITLE_TEXT, 28.0, 52.0, 400.0, 88.0, TITLE_SIZE, pal.ink, StringAlignmentNear);
    static TITLE_WIDTH: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    let title_w = *TITLE_WIDTH.get_or_init(|| crate::form::measure_text(0, TITLE_SIZE, TITLE_TEXT));
    let ls = 24.0;
    let lx = 28.0 + title_w + 9.0;
    // Title ink spans y 71..115 (cap-height centre 93); the 48 px logo cluster
    // spans ly..ly+48, so ly = 69 centres it on the text.
    let ly = 69.0;
    fill_rect(g, lx, ly, ls, ls, pal.red, 255);
    fill_circle(g, lx + ls + 16.0, ly + 12.0, 12.0, pal.cream, 255);
    fill_rect(g, lx, ly + ls, ls, ls, pal.blue, 255);
    let pie = solid(g, pal.yellow, 255);
    if !pie.is_null() {
        let _ = GdipFillPie(g, pie as *mut GpBrush, lx + ls, ly + ls, ls, ls, 180.0, 90.0);
    }

    // Animated theme switch (sun / sliding knob / moon) at the top-right corner.
    let theme_t = {
        let target = if m.dark { 0.0 } else { 1.0 };
        match ui.theme_anim {
            Some((from, to, start)) => {
                if (to - target).abs() > 0.05 {
                    target
                } else {
                    let el = start.elapsed().as_secs_f32() / 0.28;
                    if el >= 1.0 {
                        to
                    } else {
                        let e = el * el * (3.0 - 2.0 * el);
                        from + (to - from) * e
                    }
                }
            }
            None => target,
        }
    };
    let ts = l.theme_switch;
    let ts_hover = ui.hover == Some(Hit::ThemeSwitch);
    let ts_bg = if ts_hover { pal.card_hover } else { pal.bg };
    fill_round(g, ts.X, ts.Y, ts.Width, ts.Height, 18.0, ts_bg, 255);
    stroke_round(g, ts.X, ts.Y, ts.Width, ts.Height, 18.0, if ts_hover { pal.ink } else { pal.border }, 1.2, 255);
    let tcy = ts.Y + ts.Height * 0.5;
    let sun_x = ts.X + 26.0;
    let moon_x = ts.X + ts.Width - 26.0;
    let sun_c = if theme_t < 0.5 { pal.ink } else { pal.muted };
    let moon_c = if theme_t >= 0.5 { pal.ink } else { pal.muted };
    fill_circle(g, sun_x, tcy, 3.5, sun_c, 255);
    for k in 0..8 {
        let a = k as f32 * std::f32::consts::TAU / 8.0;
        line(g, sun_x + a.cos() * 5.8, tcy + a.sin() * 5.8, sun_x + a.cos() * 7.8, tcy + a.sin() * 7.8, sun_c, 1.5, 255);
    }
    fill_circle(g, moon_x, tcy, 5.6, moon_c, 255);
    fill_circle(g, moon_x + 3.0, tcy - 2.0, 4.7, ts_bg, 255);
    let track_x = ts.X + ts.Width * 0.5 - 17.0;
    fill_round(g, track_x, tcy - 8.0, 34.0, 16.0, 8.0, pal.track, 255);
    stroke_round(g, track_x, tcy - 8.0, 34.0, 16.0, 8.0, pal.border, 1.0, 255);
    let knob_x = track_x + 8.0 + theme_t * 18.0;
    fill_circle(g, knob_x, tcy, 5.6, pal.ink, 255);

    // Settings button underneath the theme switch, with gear icon.
    let sb = l.settings_btn;
    let sb_hover = ui.hover == Some(Hit::Settings);
    fill_round(g, sb.X, sb.Y, sb.Width, sb.Height, 8.0, if sb_hover { pal.card_hover } else { pal.bg }, 200);
    stroke_round(g, sb.X, sb.Y, sb.Width, sb.Height, 8.0, if sb_hover { pal.ink } else { pal.border }, 1.2, 255);
    let gx = sb.X + 17.0;
    let gy = sb.Y + sb.Height * 0.5;
    stroke_circle(g, gx, gy, 4.3, pal.ink, 1.6, 255);
    fill_circle(g, gx, gy, 1.5, pal.ink, 255);
    for k in 0..8 {
        let a = k as f32 * std::f32::consts::TAU / 8.0;
        line(g, gx + a.cos() * 5.2, gy + a.sin() * 5.2, gx + a.cos() * 7.0, gy + a.sin() * 7.0, pal.ink, 1.8, 255);
    }
    text(g, ctx, "SETTINGS", sb.X + 29.0, sb.Y + 2.0, sb.Width - 33.0, sb.Height - 4.0, 10.5, true, pal.ink, StringAlignmentNear);

    line(g, 28.0, 170.0, w - 28.0, 170.0, pal.border, 1.2, 255);

    // Left card.
    card(g, l.left.X, l.left.Y, l.left.Width, l.left.Height, &pal, pal.card);
    let ring_hover = ui.hover == Some(Hit::Pause);
    stroke_circle(g, l.ring_cx, l.ring_cy, l.ring_r - 5.0, pal.blue, 8.0, if ring_hover { 255 } else { 235 });
    stroke_circle(g, l.ring_cx, l.ring_cy, l.ring_r - 22.0, pal.red, 7.0, if ring_hover { 255 } else { 235 });
    fill_circle(g, l.ring_cx, l.ring_cy, l.ring_r - 34.0, if ring_hover { pal.card_hover } else { pal.card }, 255);
    let pause_label = if m.paused { "RESUME" } else { "PAUSE" };
    text_face(g, ctx, FACE_DISPLAY, pause_label, l.ring_cx - 100.0, l.ring_cy - 18.0, 200.0, 36.0, 21.0, pal.ink, StringAlignmentCenter);

    let action_labels = ["HW MONITOR", "BLACKOUT"];
    let action_accents = [pal.yellow, pal.yellow];
    let action_active = [m.monitor, m.blackout];
    for i in 0..2 {
        let r = l.actions[i];
        let hovered = ui.hover == Some(Hit::Action(i));
        let bg = if hovered { pal.card_hover } else if action_active[i] { if i == 1 { pal.red } else { pal.blue } } else { pal.bg };
        fill_round(g, r.X, r.Y, r.Width, r.Height, 8.0, bg, if hovered { 255 } else { 150 });
        stroke_round(g, r.X, r.Y, r.Width, r.Height, 8.0, if action_active[i] { pal.ink } else { pal.border }, 1.25, 255);
        if !action_active[i] {
            fill_round(g, r.X + r.Width - 18.0, r.Y + 4.0, 11.0, 11.0, 2.0, action_accents[i], 255);
        }
        text(g, ctx, action_labels[i], r.X + 4.0, r.Y + 4.0, r.Width - 8.0, r.Height - 8.0, 12.5, true, pal.ink, StringAlignmentCenter);
    }

    // Large Screen Saver button with monitor icon (occupies the left card body).
    let sv = l.saver;
    let sv_hover = ui.hover == Some(Hit::Screensaver);
    let sv_on = m.screensaver;
    let sv_bg = if sv_on || sv_hover { pal.card_hover } else { pal.bg };
    fill_round(g, sv.X, sv.Y, sv.Width, sv.Height, 10.0, sv_bg, 255);
    stroke_round(g, sv.X, sv.Y, sv.Width, sv.Height, 10.0, if sv_on || sv_hover { pal.yellow } else { pal.border }, if sv_on || sv_hover { 2.0 } else { 1.25 }, 255);
    fill_round(g, sv.X + sv.Width - 18.0, sv.Y + 5.0, 11.0, 11.0, 2.0, pal.yellow, 255);
    let ix = sv.X + 22.0;
    let icy = sv.Y + sv.Height * 0.5;
    stroke_round(g, ix, icy - 10.0, 26.0, 18.0, 3.0, pal.ink, 1.8, 255);
    line(g, ix + 13.0, icy + 8.0, ix + 13.0, icy + 12.0, pal.ink, 1.8, 255);
    line(g, ix + 6.5, icy + 12.0, ix + 19.5, icy + 12.0, pal.ink, 1.8, 255);
    fill_round(g, ix + 4.5, icy - 6.2, 4.6, 4.6, 1.0, pal.red, 255);
    fill_round(g, ix + 10.7, icy - 6.2, 4.6, 4.6, 1.0, pal.yellow, 255);
    fill_round(g, ix + 16.9, icy - 6.2, 4.6, 4.6, 1.0, pal.blue, 255);
    fill_round(g, ix + 4.5, icy - 0.2, 10.8, 4.6, 1.0, pal.muted, 200);
    text(g, ctx, "SCREEN SAVER", sv.X + 60.0, sv.Y + 4.0, sv.Width - 84.0, sv.Height - 8.0, 15.0, true, pal.ink, StringAlignmentNear);
    text(g, ctx, "PRESETS", l.left.X + 20.0, l.preset_label_y, 140.0, 18.0, 10.5, true, pal.muted, StringAlignmentNear);
    fill_round(g, l.presets.X, l.presets.Y, l.presets.Width, l.presets.Height, 8.0, pal.bg, 170);
    stroke_round(g, l.presets.X, l.presets.Y, l.presets.Width, l.presets.Height, 8.0, pal.border, 1.25, 255);
    let active_preset = {
        let e = m.displays.first().map(|d| d.extra);
        match e {
            Some(v) if [0u8, 25, 50, 75].contains(&v) && m.displays.iter().all(|d| d.extra == v) => Some(v),
            _ => None,
        }
    };
    for i in 0..4 {
        let seg = rect(l.presets.X + i as f32 * l.preset_w, l.presets.Y, l.preset_w, l.presets.Height);
        let hovered = ui.hover == Some(Hit::Preset(i));
        let level = [0u8, 25, 50, 75][i];
        if active_preset == Some(level) {
            fill_round(g, seg.X + 1.0, seg.Y + 1.0, seg.Width - 2.0, seg.Height - 2.0, 7.0, pal.red, 255);
        } else if hovered {
            fill_round(g, seg.X + 1.0, seg.Y + 1.0, seg.Width - 2.0, seg.Height - 2.0, 7.0, pal.card_hover, 255);
        }
        if i > 0 {
            line(g, seg.X, seg.Y + 6.0, seg.X, seg.Y + seg.Height - 6.0, pal.border, 1.0, 255);
        }
        text(g, ctx, &format!("{level}%"), seg.X, seg.Y + 4.0, seg.Width, seg.Height - 8.0, 13.5, true, if active_preset == Some(level) { pal.cream } else { pal.ink }, StringAlignmentCenter);
    }

    // Start with Windows.
    let sw_hover = ui.hover == Some(Hit::StartWindows);
    card(g, l.start.X, l.start.Y, l.start.Width, l.start.Height, &pal, if sw_hover { pal.card_hover } else { pal.card });
    let cbox = rect(l.start.X + 18.0, l.start.Y + 13.0, 20.0, 20.0);
    fill_round(g, cbox.X, cbox.Y, cbox.Width, cbox.Height, 4.0, pal.bg, 255);
    stroke_round(g, cbox.X, cbox.Y, cbox.Width, cbox.Height, 4.0, if m.start_windows { pal.blue } else { pal.muted }, 1.6, 255);
    if m.start_windows {
        fill_round(g, cbox.X + 5.0, cbox.Y + 5.0, 10.0, 10.0, 2.0, pal.blue, 255);
    }
    text(g, ctx, "START WITH WINDOWS", l.start.X + 50.0, l.start.Y + 8.0, l.start.Width - 60.0, l.start.Height - 16.0, 13.0, true, pal.ink, StringAlignmentNear);

    // Display cards.
    for (i, card_l) in l.cards.iter().enumerate() {
        let Some(d) = m.displays.get(i) else { continue; };
        card(g, card_l.x, card_l.y, card_l.w, card_l.h, &pal, pal.card);
        let title = d.name.to_uppercase();
        text(g, ctx, &title, card_l.x + 24.0, card_l.y + 8.0, card_l.w - 48.0, 36.0, 20.0, true, pal.ink, StringAlignmentNear);
        // Mode selector.
        let mode_hover = ui.hover == Some(Hit::Mode(i)) || ui.dropdown == Some(i);
        fill_round(g, card_l.mode.X, card_l.mode.Y, card_l.mode.Width, card_l.mode.Height, 8.0, pal.bg, 190);
        stroke_round(g, card_l.mode.X, card_l.mode.Y, card_l.mode.Width, card_l.mode.Height, 8.0, if mode_hover { pal.muted } else { pal.border }, 1.25, 255);
        let mode_idx = MODES.iter().position(|x| x.eq_ignore_ascii_case(&d.mode)).unwrap_or(0);
        text(g, ctx, MODE_LABELS[mode_idx], card_l.mode.X + 14.0, card_l.mode.Y + 4.0, card_l.mode.Width - 42.0, card_l.mode.Height - 8.0, 13.0, true, pal.ink, StringAlignmentNear);
        let ax = card_l.mode.X + card_l.mode.Width - 24.0;
        let ay = card_l.mode.Y + card_l.mode.Height * 0.5 - 2.0;
        let arrow = solid(g, pal.ink, 255);
        if !arrow.is_null() {
            let tri = [windows::Win32::Graphics::GdiPlus::PointF { X: ax - 5.0, Y: ay }, windows::Win32::Graphics::GdiPlus::PointF { X: ax + 5.0, Y: ay }, windows::Win32::Graphics::GdiPlus::PointF { X: ax, Y: ay + 6.0 }];
            let _ = GdipFillPolygon(g, arrow as *mut GpBrush, tri.as_ptr(), 3, FillModeAlternate);
        }
        // Slider.
        let color = match i % 3 { 0 => pal.red, 1 => pal.blue, _ => pal.yellow };
        let frac = d.extra.min(100) as f32 / 100.0;
        let thumb_x = card_l.slider_x + card_l.slider_w * frac;
        let hovered_or_drag = ui.hover == Some(Hit::Slider(i)) || ui.drag == Some(i);
        for k in 0..5 {
            let tx = card_l.slider_x + card_l.slider_w * k as f32 / 4.0;
            fill_circle(g, tx, card_l.slider_y - 16.0, 2.0, pal.muted, 150);
            fill_circle(g, tx, card_l.slider_y + 16.0, 2.0, pal.muted, 110);
        }
        line(g, card_l.slider_x, card_l.slider_y, card_l.slider_x + card_l.slider_w, card_l.slider_y, pal.track, 2.0, 255);
        if frac > 0.001 {
            line(g, card_l.slider_x, card_l.slider_y, thumb_x, card_l.slider_y, color, 3.2, 255);
        }
        let tw = if hovered_or_drag { 14.0 } else { 11.0 };
        fill_round(g, thumb_x - tw * 0.5, card_l.slider_y - 14.0, tw, 28.0, 4.0, color, 255);
        // Enable toggle.
        stroke_circle(g, card_l.use_cx, card_l.use_cy, 10.5, if d.enabled { pal.ink } else { pal.muted }, 2.0, 255);
        if d.enabled {
            fill_circle(g, card_l.use_cx, card_l.use_cy, 5.6, color, 255);
        }
        text(g, ctx, "USE", card_l.use_cx + 20.0, card_l.use_cy - 13.0, 120.0, 26.0, 13.5, true, pal.ink, StringAlignmentNear);
        // Identify / Inspect.
        for (rect_btn, label, hit) in [(card_l.identify, "IDENTIFY", Hit::Identify(i)), (card_l.inspect, "INSPECT", Hit::Inspect(i))] {
            let hovered = ui.hover == Some(hit);
            fill_round(g, rect_btn.X, rect_btn.Y, rect_btn.Width, rect_btn.Height, 8.0, if hovered { pal.card_hover } else { pal.bg }, 180);
            stroke_round(g, rect_btn.X, rect_btn.Y, rect_btn.Width, rect_btn.Height, 8.0, if hovered { pal.ink } else { pal.border }, 1.3, 255);
            text(g, ctx, label, rect_btn.X, rect_btn.Y + 4.0, rect_btn.Width, rect_btn.Height - 8.0, 13.0, true, pal.ink, StringAlignmentCenter);
        }
    }
    // Dropdown overlay drawn last.
    if let Some(di) = ui.dropdown {
        if let Some(card_l) = l.cards.get(di) {
            let mx = card_l.mode.X;
            let mw = card_l.mode.Width;
            let my = card_l.mode.Y + card_l.mode.Height + 4.0;
            let total_h = MODES.len() as f32 * 32.0;
            fill_round(g, mx, my, mw, total_h, 8.0, pal.card, 255);
            stroke_round(g, mx, my, mw, total_h, 8.0, pal.border, 1.25, 255);
            for k in 0..MODES.len() {
                let item = rect(mx, my + k as f32 * 32.0, mw, 32.0);
                let hovered = ui.hover == Some(Hit::Dropdown(di, k));
                if hovered {
                    fill_rect(g, item.X + 2.0, item.Y + 1.0, item.Width - 4.0, item.Height - 2.0, pal.card_hover, 255);
                }
                text(g, ctx, MODE_LABELS[k], item.X + 14.0, item.Y + 3.0, item.Width - 24.0, item.Height - 6.0, 12.5, false, pal.ink, StringAlignmentNear);
            }
        }
    }

    // Bottom-right Bauhaus decoration.
    let dx = w - RIGHT_MARGIN - 196.0;
    let dy = h - 96.0;
    for row in 0..5 {
        for col in 0..6 {
            fill_circle(g, dx + col as f32 * 12.5, dy + 12.0 + row as f32 * 12.5, 2.2, pal.muted, 190);
        }
    }
    let sq = 34.0;
    fill_rect(g, dx + 96.0, dy + 2.0, sq, sq, pal.red, 255);
    fill_rect(g, dx + 116.0, dy + 24.0, sq, sq, pal.blue, 255);
    // Yellow half-disc.
    let half = solid(g, pal.yellow, 255);
    if !half.is_null() {
        let _ = GdipFillPie(g, half as *mut GpBrush, dx + 38.0, dy + 26.0, 64.0, 64.0, 180.0, 180.0);
    }
}

unsafe fn paint(hwnd: isize) {
    crate::form::paint_backbuffer(hwnd, |mem_dc, w, h| {
        with_gp(|_| ());
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        if GdipCreateFromHDC(mem_dc, &mut g).0 == 0 && !g.is_null() {
            let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            let _ = GdipSetPixelOffsetMode(g, PixelOffsetModeHighQuality);
            let _ = GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
            let _ = GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
            let _ = GdipSetCompositingQuality(g, CompositingQualityHighQuality);
            let m = model();
            let mut ui_snapshot = QpState { hover: None, drag: None, dropdown: None, tracking: false, theme_anim: None };
            UI.with(|u| {
                let ui = u.borrow();
                ui_snapshot = QpState { hover: ui.hover, drag: ui.drag, dropdown: ui.dropdown, tracking: ui.tracking, theme_anim: ui.theme_anim };
            });
            with_gp(|ctx| paint_panel(g, ctx, w as f32, h as f32, &m, &ui_snapshot));
            let _ = GdipFlush(g, FlushIntentionSync);
            let _ = GdipDeleteGraphics(g);
        }
    });
}

#[derive(Clone, Copy)]
enum After {
    None,
    ToggleMonitor,
    ToggleScreensaver,
    ToggleTheme,
    OpenSettings,
    Identify(usize),
    Inspect(usize),
}

unsafe fn set_slider_from_x(hwnd: isize, idx: usize, x: f32, save: bool) {
    let mut rc = RECT::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(windows::Win32::Foundation::HWND(hwnd as *mut c_void), &mut rc);
    let n = APP.with(|c| c.borrow().as_ref().map(|s| s.dim_manager.displays().len()).unwrap_or(0));
    let l = layout((rc.right - rc.left) as f32, (rc.bottom - rc.top) as f32, n);
    let Some(card_l) = l.cards.get(idx) else { return; };
    let frac = ((x - card_l.slider_x) / card_l.slider_w).clamp(0.0, 1.0);
    let percent = (frac * 100.0).round() as u8;
    let snap = snapshot_clone();
    APP.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else { return; };
        if let Some(info) = state.dim_manager.displays().get(idx) {
            ensure_display_setting(state, &info.device_name).extra_dim_percent = percent;
            if save {
                save_settings(state);
            }
            apply_dimming(state, &snap);
        }
    });
}

unsafe fn perform_hit(hwnd: isize, hit: Hit) {
    let snap = snapshot_clone();
    let mut after = After::None;
    let need_repaint = true;
    match hit {
        Hit::Minimize => {
            let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(windows::Win32::Foundation::HWND(hwnd as *mut c_void), windows::Win32::UI::WindowsAndMessaging::SW_MINIMIZE);
        }
        Hit::Close => {
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(windows::Win32::Foundation::HWND(hwnd as *mut c_void));
        }
        Hit::Pause => APP.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                state.paused = !state.paused;
                apply_dimming(state, &snap);
            }
        }),
        Hit::Action(i) => {
            if i == 0 {
                after = After::ToggleMonitor;
            } else {
                APP.with(|cell| {
                    if let Some(state) = cell.borrow_mut().as_mut() {
                        state.secondary_blackout = !state.secondary_blackout;
                        update_blackout_windows(state);
                    }
                });
            }
        }
        Hit::Screensaver => after = After::ToggleScreensaver,
        Hit::ThemeSwitch => after = After::ToggleTheme,
        Hit::Settings => after = After::OpenSettings,
        Hit::Preset(idx) => {
            let level = [0u8, 25, 50, 75][idx.min(3)];
            APP.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    let displays = state.dim_manager.displays();
                    for info in displays {
                        ensure_display_setting(state, &info.device_name).extra_dim_percent = level;
                    }
                    save_settings(state);
                    apply_dimming(state, &snap);
                }
            });
        }
        Hit::StartWindows => APP.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                let enable = !state.settings.start_with_windows;
                let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                if startup::set_enabled(enable, &exe) {
                    state.settings.start_with_windows = enable;
                    save_settings(state);
                }
            }
        }),
        Hit::Mode(i) => {
            UI.with(|u| {
                let mut ui = u.borrow_mut();
                ui.dropdown = if ui.dropdown == Some(i) { None } else { Some(i) };
            });
        }
        Hit::Dropdown(i, k) => {
            let mode = MODES[k.min(MODES.len() - 1)];
            APP.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    if let Some(info) = state.dim_manager.displays().get(i) {
                        ensure_display_setting(state, &info.device_name).mode = mode.into();
                        save_settings(state);
                        apply_dimming(state, &snap);
                    }
                }
            });
            UI.with(|u| u.borrow_mut().dropdown = None);
        }
        Hit::Slider(i) => {
            UI.with(|u| u.borrow_mut().drag = Some(i));
            let _ = SetCapture(hwnd);
        }
        Hit::Use(i) => APP.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                if let Some(info) = state.dim_manager.displays().get(i) {
                    let ds = ensure_display_setting(state, &info.device_name);
                    ds.enabled = !ds.enabled;
                    save_settings(state);
                    apply_dimming(state, &snap);
                }
            }
        }),
        Hit::Identify(i) => after = After::Identify(i),
        Hit::Inspect(i) => after = After::Inspect(i),
    }
    match after {
        After::ToggleMonitor => {
            let enabled = APP.with(|c| c.borrow().as_ref().map(|s| s.monitor_enabled).unwrap_or(false));
            set_monitor_enabled(!enabled);
        }
        After::ToggleScreensaver => set_screensaver_enabled(!screensaver::is_active()),
        After::ToggleTheme => {
            let was_dark = APP.with(|c| c.borrow().as_ref().map(|s| s.settings.dark_mode).unwrap_or(true));
            super::toggle_theme();
            let now_dark = APP.with(|c| c.borrow().as_ref().map(|s| s.settings.dark_mode).unwrap_or(true));
            let from = if was_dark { 0.0 } else { 1.0 };
            let to = if now_dark { 0.0 } else { 1.0 };
            UI.with(|u| {
                u.borrow_mut().theme_anim = Some((from, to, std::time::Instant::now()));
            });
        }
        After::OpenSettings => {
            super::settings_ui::open();
        }
        After::Identify(i) => {
            let info = APP.with(|c| c.borrow().as_ref().and_then(|s| s.dim_manager.displays().get(i).cloned()));
            if let Some(info) = info { display_tools::identify(&info); }
        }
        After::Inspect(i) => {
            let info = APP.with(|c| c.borrow().as_ref().and_then(|s| s.dim_manager.displays().get(i).cloned()));
            if let Some(info) = info { display_tools::inspect(&info); }
        }
        _ => {}
    }
    if need_repaint {
        let _ = windows::Win32::Graphics::Gdi::InvalidateRect(windows::Win32::Foundation::HWND(hwnd as *mut c_void), None, false);
    }
}

pub unsafe extern "system" fn wnd_proc(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize {
    let win = windows::Win32::Foundation::HWND(hwnd as *mut c_void);
    match msg {
        WM_PAINT_MSG => {
            paint(hwnd);
            0
        }
        WM_NCHITTEST_MSG => {
            let sx = (lparam & 0xFFFF) as i16 as i32;
            let sy = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let mut wr = RECT::default();
            let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(win, &mut wr);
            let cx = (sx - wr.left) as f32;
            let cy = (sy - wr.top) as f32;
            let mut rc = RECT::default();
            let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(win, &mut rc);
            let w = (rc.right - rc.left) as f32;
            let h = (rc.bottom - rc.top) as f32;
            let n = APP.with(|c| c.borrow().as_ref().map(|s| s.dim_manager.displays().len()).unwrap_or(0));
            let l = layout(w, h, n);
            let min_r = rect(w - 94.0, 12.0, 34.0, 30.0);
            let close_r = rect(w - 52.0, 12.0, 34.0, 30.0);
            if cy >= 0.0
                && cy < 170.0
                && !inside(&min_r, cx, cy)
                && !inside(&close_r, cx, cy)
                && !inside(&l.theme_switch, cx, cy)
                && !inside(&l.settings_btn, cx, cy)
            {
                // HTCAPTION = 2
                2
            } else {
                // HTCLIENT = 1
                1
            }
        }
        WM_ERASEBKGND_MSG => 1,
        WM_TIMER_MSG if wparam == 1 => {
            if !crate::form::is_minimized(hwnd) {
                let fast = UI.with(|u| {
                    let mut ui = u.borrow_mut();
                    if let Some((_, _, start)) = ui.theme_anim {
                        if start.elapsed().as_secs_f32() > 0.38 {
                            ui.theme_anim = None;
                            false
                        } else {
                            true
                        }
                    } else {
                        ui.drag.is_some()
                    }
                });
                let tick = TIMER_TICKS.fetch_add(1, Ordering::Relaxed);
                if fast || tick % 16 == 15 {
                    // Once a second, reconcile the panel size with the monitor
                    // tiling before repainting (handles hot-plugged monitors).
                    if !fast {
                        sync_panel_size(hwnd);
                    }
                    let _ = windows::Win32::Graphics::Gdi::InvalidateRect(win, None, false);
                } else {
                    paint_strip(hwnd);
                }
            }
            0
        }
        WM_LBUTTONDOWN_MSG => {
            let x = (lparam & 0xFFFF) as i16 as f32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            let n = APP.with(|c| c.borrow().as_ref().map(|s| s.dim_manager.displays().len()).unwrap_or(0));
            let mut rc = RECT::default();
            let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(win, &mut rc);
            let l = layout((rc.right - rc.left) as f32, (rc.bottom - rc.top) as f32, n);
            let dropdown = UI.with(|u| u.borrow().dropdown);
            if let Some(hit) = hit_test(&l, x, y, dropdown) {
                if let Hit::Slider(i) = hit {
                    set_slider_from_x(hwnd, i, x, false);
                }
                perform_hit(hwnd, hit);
            } else if dropdown.is_some() {
                UI.with(|u| u.borrow_mut().dropdown = None);
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(win, None, false);
            }
            0
        }
        WM_MOUSEMOVE_MSG => {
            let x = (lparam & 0xFFFF) as i16 as f32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            let drag = UI.with(|u| u.borrow().drag);
            let dragging = drag.is_some();
            if let Some(i) = drag {
                set_slider_from_x(hwnd, i, x, false);
            }
            let n = APP.with(|c| c.borrow().as_ref().map(|s| s.dim_manager.displays().len()).unwrap_or(0));
            let mut rc = RECT::default();
            let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(win, &mut rc);
            let l = layout((rc.right - rc.left) as f32, (rc.bottom - rc.top) as f32, n);
            let dropdown = UI.with(|u| u.borrow().dropdown);
            let hover = hit_test(&l, x, y, dropdown);
            let changed = UI.with(|u| {
                let mut ui = u.borrow_mut();
                let changed = ui.hover != hover;
                ui.hover = hover;
                if !ui.tracking {
                    ui.tracking = true;
                    let mut tme = TrackMouseEventRaw {
                        cb_size: std::mem::size_of::<TrackMouseEventRaw>() as u32,
                        flags: 0x0000_0002, // TME_LEAVE
                        hwnd_track: hwnd,
                        hover_time: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                }
                changed
            });
            if changed || dragging {
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(win, None, false);
            }
            0
        }
        WM_LBUTTONUP_MSG2 => {
            let drag = UI.with(|u| u.borrow_mut().drag.take());
            if let Some(i) = drag {
                let x = (lparam & 0xFFFF) as i16 as f32;
                set_slider_from_x(hwnd, i, x, true);
                let _ = ReleaseCapture();
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(win, None, false);
            }
            0
        }
        WM_CAPTURECHANGED_MSG => {
            UI.with(|u| u.borrow_mut().drag = None);
            0
        }
        WM_MOUSELEAVE_MSG => {
            UI.with(|u| {
                let mut ui = u.borrow_mut();
                ui.hover = None;
                ui.tracking = false;
            });
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(win, None, false);
            0
        }
        WM_KEYDOWN_MSG if wparam == 0x1B => {
            let had_dropdown = UI.with(|u| u.borrow_mut().dropdown.take().is_some());
            if had_dropdown {
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(win, None, false);
            } else {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_CLOSE_MSG => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY_MSG => {
            let _ = KillTimer(hwnd, 1);
            APP.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    if s.panel_hwnd == hwnd { s.panel_hwnd = 0; }
                }
            });
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_tiles_one_to_many_monitors() {
        // 1-2 monitors keep the classic 920x704 single-column panel.
        for n in 1..=2 {
            let g = grid_for(n, 2560.0, 1400.0);
            assert_eq!((g.cols, g.rows, g.card_w), (1, n, CARD_W_SINGLE));
            assert_eq!(desired_client_size(n, 2560.0, 1400.0), (920, 704));
            assert_eq!(desired_client_size(n, 1920.0, 1040.0), (920, 704));
        }

        // 3-4 monitors tile 2 x 2 on a 2560x1440 desktop.
        for n in 3..=4 {
            let g = grid_for(n, 2560.0, 1400.0);
            assert_eq!((g.cols, g.rows), (2, 2));
            let (w, h) = desired_client_size(n, 2560.0, 1400.0);
            assert!(w > 920 && w <= 2560 && h == 704);
            assert_eq!(grid_for(n, 1920.0, 1040.0).cols, 2);
        }

        // 5-8 monitors keep two columns with extra rows while they fit.
        assert_eq!(grid_for(6, 2560.0, 1400.0).rows, 3);
        let g8 = grid_for(8, 2560.0, 1400.0);
        assert_eq!((g8.cols, g8.rows), (2, 4));
        let (w, h) = desired_client_size(8, 2560.0, 1400.0);
        assert!(w <= 2560 && h <= 1400);

        // 12 monitors spill into 3 columns x 4 rows on 1440p.
        let g12 = grid_for(12, 2560.0, 1400.0);
        assert_eq!((g12.cols, g12.rows), (3, 4));
        let (w, h) = desired_client_size(12, 2560.0, 1400.0);
        assert!(w <= 2560 && h <= 1400);

        // 1080p work area: 7 monitors use at least 3 columns so height fits.
        let g7 = grid_for(7, 1920.0, 1040.0);
        assert!(g7.cols >= 3 && g7.cols * g7.rows >= 7);
        let (w, h) = desired_client_size(7, 1920.0, 1040.0);
        assert!(w <= 1920 && h <= 1040);

        // Huge counts always produce a tiling covering every monitor.
        for n in [9usize, 10, 11, 15, 16, 20] {
            for (ww, wh) in [(2560.0f32, 1400.0f32), (1920.0, 1040.0)] {
                let g = grid_for(n, ww, wh);
                assert!(g.cols >= 1 && g.rows >= 1 && g.cols * g.rows >= n, "n={n} {ww}x{wh} -> {g:?}");
                assert!(g.card_w >= CARD_MIN_W);
            }
        }
    }

    #[test]
    fn tiled_cards_stay_inside_window_and_do_not_overlap() {
        for (n, ww, wh) in [
            (1usize, 2560.0f32, 1400.0f32),
            (2, 2560.0, 1400.0),
            (3, 2560.0, 1400.0),
            (4, 2560.0, 1400.0),
            (5, 2560.0, 1400.0),
            (6, 1920.0, 1040.0),
            (8, 2560.0, 1400.0),
            (9, 2560.0, 1400.0),
            (12, 2560.0, 1400.0),
        ] {
            let (w, h) = desired_client_size(n, ww, wh);
            assert!(w as f32 <= ww && h as f32 <= wh, "n={n} window {w}x{h} exceeds {ww}x{wh}");
            let grid = grid_for(n, ww, wh);
            let l = layout_for(w as f32, h as f32, n, grid);
            assert_eq!(l.cards.len(), n);
            for (i, c) in l.cards.iter().enumerate() {
                assert!(c.x >= 0.0 && c.y >= 0.0);
                assert!(c.x + c.w <= w as f32 + 0.01, "card {i} overflows width (n={n})");
                assert!(c.y + c.h + 8.0 <= h as f32 + 0.01, "card {i} overflows height (n={n})");
                // Leave the bottom-right decoration strip clear.
                assert!(c.y + c.h + 12.0 <= h as f32 + 0.01, "card {i} overlaps bottom strip (n={n})");
                for prev in &l.cards[..i] {
                    let separate = c.x + c.w <= prev.x
                        || prev.x + prev.w <= c.x
                        || c.y + c.h <= prev.y
                        || prev.y + prev.h <= c.y;
                    assert!(separate, "card {i} overlaps card at n={n}");
                }
                // Interactive controls stay inside their card.
                assert!(c.mode.X >= c.x && c.mode.X + c.mode.Width <= c.x + c.w);
                assert!(c.identify.X >= c.x && c.identify.X + c.identify.Width <= c.inspect.X);
                assert!(c.inspect.X + c.inspect.Width <= c.x + c.w + 0.01);
                assert!(c.slider_x >= c.x && c.slider_x + c.slider_w <= c.x + c.w + 0.01);
                assert!(c.use_area.X >= c.x && c.use_cy < c.y + c.h);
            }
            // The sidebar never collides with the card grid.
            for c in &l.cards {
                assert!(c.x >= l.left.X + l.left.Width + 10.0);
            }
        }
    }
}