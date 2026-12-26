//! Reusable custom-drawn, anti-aliased GDI+ form toolkit for the Bauhaus dialogs.
//! Renders cards, labels, text fields, checkboxes, dropdowns, lists, buttons and
//! borderless window chrome with mixed embedded fonts (Fredoka / Inter / Comfortaa).

#![allow(clippy::too_many_arguments)]

use super::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;

use windows::core::PCWSTR;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, EndPaint,
    SelectObject, HBITMAP, HDC, SRCCOPY,
};
use windows::Win32::Graphics::GdiPlus::*;

pub const WM_MOUSEMOVE_MSG: u32 = 0x0200;
pub const WM_LBUTTONDOWN_MSG: u32 = 0x0201;
pub const WM_MOUSEWHEEL_MSG: u32 = 0x020A;
pub const WM_CHAR_MSG: u32 = 0x0102;
pub const WM_SETCURSOR_MSG: u32 = 0x0020;
pub const WM_NCHITTEST_MSG: u32 = 0x0084;
pub const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
pub const WM_CAPTURECHANGED_MSG: u32 = 0x0215;
pub const WM_KILLFOCUS_MSG: u32 = 0x0008;

pub const ID_MIN: i32 = -1;
pub const ID_CLOSE: i32 = -2;

// Font faces (index into GpCtx::families).
pub const F_DISPLAY: u8 = 0; // Fredoka Bold – rounded geometric display titles
pub const F_BODY: u8 = 1; // Inter Regular – general text
pub const F_BOLD: u8 = 2; // Inter Bold – labels/headings/buttons
pub const F_ROUND: u8 = 3; // Comfortaa Bold – accents/eyebrows

// Colour roles.
pub const C_INK: u8 = 0;
pub const C_MUTED: u8 = 1;
pub const C_RED: u8 = 2;
pub const C_YELLOW: u8 = 3;
pub const C_BLUE: u8 = 4;
pub const C_CREAM: u8 = 5;

const FONT_BYTES: [&[u8]; 4] = [
    include_bytes!("../../../assets/fonts/fredoka/Fredoka-Bold.ttf"),
    include_bytes!("../../../assets/fonts/inter/Inter-Regular.ttf"),
    include_bytes!("../../../assets/fonts/inter/Inter-Bold.ttf"),
    include_bytes!("../../../assets/fonts/comfortaa/Comfortaa-Bold.ttf"),
];

#[link(name = "user32")]
extern "system" {
    fn SetCapture(hwnd: Hwnd) -> Hwnd;
    fn ReleaseCapture() -> i32;
    fn TrackMouseEvent(tme: *mut TrackMouseEventRaw) -> i32;
    fn ScreenToClient(hwnd: Hwnd, pt: *mut PointRaw) -> i32;
    fn SetCursor(cursor: isize) -> isize;
    fn LoadCursorW(instance: isize, name: *const u16) -> isize;
    fn GetKeyState(vk: i32) -> i16;
    fn GetCursorPos(pt: *mut PointRaw) -> i32;
    fn GetDC(hwnd: isize) -> isize;
    fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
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

#[repr(C)]
struct PointRaw {
    x: i32,
    y: i32,
}

pub struct Palette {
    pub bg: u32,
    pub card: u32,
    pub border: u32,
    pub ink: u32,
    pub muted: u32,
    pub red: u32,
    pub yellow: u32,
    pub blue: u32,
    pub cream: u32,
    pub track: u32,
    pub card_hover: u32,
    pub input_bg: u32,
    pub input_border: u32,
    pub border_hi: u32,
    pub popup_bg: u32,
    pub hover_bg: u32,
}

pub fn palette(dark: bool) -> Palette {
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
            input_bg: 0x1B1F25,
            input_border: 0x3E4450,
            border_hi: 0x59616F,
            popup_bg: 0x2A303A,
            hover_bg: 0x30363F,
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
            input_bg: 0xF7F4EC,
            input_border: 0xC9C3B5,
            border_hi: 0x9B9488,
            popup_bg: 0xFBF9F2,
            hover_bg: 0xEFEBE1,
        }
    }
}

fn role_color(pal: &Palette, role: u8) -> u32 {
    match role {
        C_MUTED => pal.muted,
        C_RED => pal.red,
        C_YELLOW => pal.yellow,
        C_BLUE => pal.blue,
        C_CREAM => pal.cream,
        _ => pal.ink,
    }
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |s: u32| -> u32 {
        let x = ((a >> s) & 0xFF) as f32;
        let y = ((b >> s) & 0xFF) as f32;
        ((x + (y - x) * t).round().clamp(0.0, 255.0)) as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

// ---------------------------------------------------------------------------
// GDI+ context and drawing primitives
// ---------------------------------------------------------------------------

pub struct GpCtx {
    families: [*mut GpFontFamily; 4],
    fonts: HashMap<(u8, i32), *mut GpFont>,
    fmts: [[*mut GpStringFormat; 2]; 3],
    icons: HashMap<(String, u32), *mut GpBitmap>,
    buffers: Vec<Box<[u8]>>,
}

thread_local! {
    static GP: RefCell<Option<GpCtx>> = RefCell::new(None);
}

unsafe fn init_gp() -> Option<GpCtx> {
    let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    let mut token = 0usize;
    if GdiplusStartup(&mut token, &input, std::ptr::null_mut()).0 != 0 {
        return None;
    }
    let mut families = [std::ptr::null_mut(); 4];
    for i in 0..4 {
        let mut coll: *mut GpFontCollection = std::ptr::null_mut();
        if GdipNewPrivateFontCollection(&mut coll).0 == 0 {
            let _ = GdipPrivateAddMemoryFont(coll, FONT_BYTES[i].as_ptr() as *const c_void, FONT_BYTES[i].len() as i32);
            let mut list: [*mut GpFontFamily; 1] = [std::ptr::null_mut()];
            let mut found = 0i32;
            if GdipGetFontCollectionFamilyList(coll, &mut list, &mut found).0 == 0 && found > 0 && !list[0].is_null() {
                families[i] = list[0];
            }
        }
        if families[i].is_null() {
            for name in ["Segoe UI", "Arial"] {
                let face = wide(name);
                let mut fam: *mut GpFontFamily = std::ptr::null_mut();
                if GdipCreateFontFamilyFromName(PCWSTR(face.as_ptr()), std::ptr::null_mut(), &mut fam).0 == 0 {
                    families[i] = fam;
                    break;
                }
            }
        }
    }
    let mut fmts = [[std::ptr::null_mut(); 2]; 3];
    for (ai, row) in fmts.iter_mut().enumerate() {
        for (trim, slot) in row.iter_mut().enumerate() {
            let mut f: *mut GpStringFormat = std::ptr::null_mut();
            let _ = GdipCreateStringFormat(0, 0, &mut f);
            let _ = GdipSetStringFormatFlags(f, StringFormatFlagsNoWrap.0);
            let align = match ai {
                1 => StringAlignmentCenter,
                2 => StringAlignmentFar,
                _ => StringAlignmentNear,
            };
            let _ = GdipSetStringFormatAlign(f, align);
            let _ = GdipSetStringFormatLineAlign(f, StringAlignmentCenter);
            let _ = GdipSetStringFormatTrimming(f, if trim == 1 { StringTrimmingEllipsisCharacter } else { StringTrimmingNone });
            *slot = f;
        }
    }
    Some(GpCtx { families, fonts: HashMap::new(), fmts, icons: HashMap::new(), buffers: Vec::new() })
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
    let fam = ctx.families[(face as usize).min(3)];
    if !fam.is_null() {
        let _ = GdipCreateFont(fam, size, FontStyleRegular.0, UnitPixel, &mut font);
    }
    ctx.fonts.insert(key, font);
    font
}

// Reusable GDI+ objects and offscreen buffer. Creating a GpSolidFill/GpPen/GpPath
// per primitive dominated CPU while a dialog was open; caching them by value keeps
// repaints allocation-free for the lifetime of the UI thread.
thread_local! {
    static BRUSH_CACHE: RefCell<HashMap<u32, *mut GpSolidFill>> = RefCell::new(HashMap::new());
    static PEN_CACHE: RefCell<HashMap<u64, *mut GpPen>> = RefCell::new(HashMap::new());
    static PATH_CACHE: RefCell<HashMap<(i32, i32, i32, i32, i32), *mut GpPath>> = RefCell::new(HashMap::new());
    static BACKBUFFER: RefCell<Option<BackBuffer>> = RefCell::new(None);
}

struct BackBuffer {
    dc: HDC,
    bitmap: HBITMAP,
    w: i32,
    h: i32,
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
    if path.is_null() {
        return;
    }
    let b = solid(g, color, alpha);
    if !b.is_null() {
        let _ = GdipFillPath(g, b as *mut GpBrush, path);
    }
}

unsafe fn stroke_round(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32, width: f32, alpha: u8) {
    let path = round_path(x, y, w, h, r);
    if path.is_null() {
        return;
    }
    let pen = cached_pen(color, alpha, width, false);
    if !pen.is_null() {
        let _ = GdipDrawPath(g, pen, path);
    }
}

unsafe fn stroke_line(g: *mut GpGraphics, x1: f32, y1: f32, x2: f32, y2: f32, color: u32, width: f32, alpha: u8) {
    let pen = cached_pen(color, alpha, width, true);
    if !pen.is_null() {
        let _ = GdipDrawLine(g, pen, x1, y1, x2, y2);
    }
}

unsafe fn fill_circle(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32, alpha: u8) {
    let b = solid(g, color, alpha);
    if !b.is_null() {
        let _ = GdipFillEllipse(g, b as *mut GpBrush, cx - r, cy - r, r * 2.0, r * 2.0);
    }
}

unsafe fn fill_pie(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, start: f32, sweep: f32, color: u32, alpha: u8) {
    let b = solid(g, color, alpha);
    if !b.is_null() {
        let _ = GdipFillPie(g, b as *mut GpBrush, cx - r, cy - r, r * 2.0, r * 2.0, start, sweep);
    }
}

unsafe fn fill_tri(g: *mut GpGraphics, a: (f32, f32), b: (f32, f32), c: (f32, f32), color: u32, alpha: u8) {
    let brush = solid(g, color, alpha);
    if !brush.is_null() {
        let pts = [
            PointF { X: a.0, Y: a.1 },
            PointF { X: b.0, Y: b.1 },
            PointF { X: c.0, Y: c.1 },
        ];
        let _ = GdipFillPolygon(g, brush as *mut GpBrush, pts.as_ptr(), 3, FillModeAlternate);
    }
}

unsafe fn draw_text(
    g: *mut GpGraphics,
    ctx: &mut GpCtx,
    face: u8,
    size: f32,
    color: u32,
    alpha: u8,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    align: u8,
    trim: bool,
) {
    let font = font_for(ctx, face, size);
    if font.is_null() || text.is_empty() {
        return;
    }
    let mut utf16: Vec<u16> = text.encode_utf16().collect();
    let fmt = ctx.fmts[(align as usize).min(2)][if trim { 1 } else { 0 }];
    let brush = solid(g, color, alpha);
    if !brush.is_null() {
        let rect = RectF { X: x, Y: y, Width: w.max(1.0), Height: h.max(1.0) };
        let _ = GdipDrawString(g, PCWSTR(utf16.as_mut_ptr()), utf16.len() as i32, font, &rect, fmt, brush as *mut GpBrush);
    }
}

unsafe fn text_width(g: *mut GpGraphics, ctx: &mut GpCtx, face: u8, size: f32, text: &str) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let font = font_for(ctx, face, size);
    if font.is_null() {
        return 0.0;
    }
    let mut utf16: Vec<u16> = text.encode_utf16().collect();
    let layout = RectF { X: 0.0, Y: 0.0, Width: 3000.0, Height: 200.0 };
    let mut bounds = RectF { X: 0.0, Y: 0.0, Width: 0.0, Height: 0.0 };
    let mut fitted = 0i32;
    let mut lines = 0i32;
    let _ = GdipMeasureString(g, PCWSTR(utf16.as_mut_ptr()), utf16.len() as i32, font, &layout, ctx.fmts[0][0], &mut bounds, &mut fitted, &mut lines);
    bounds.Width
}

unsafe fn icon_bitmap(ctx: &mut GpCtx, key: &str, color: u32) -> *mut GpBitmap {
    let ck = (key.to_string(), color & 0x00FF_FFFF);
    if let Some(b) = ctx.icons.get(&ck) {
        return *b;
    }
    let lower = key.to_ascii_lowercase();
    let Some((_, mask)) = icon_masks::CATALOG.iter().find(|(k, _)| *k == lower) else {
        return std::ptr::null_mut();
    };
    let rb = ((color >> 16) & 0xFF) as u32;
    let gb = ((color >> 8) & 0xFF) as u32;
    let bb = (color & 0xFF) as u32;
    let mut buf: Vec<u8> = mask.to_vec();
    for px in buf.chunks_exact_mut(4) {
        px[0] = ((px[0] as u32 * bb) / 255) as u8;
        px[1] = ((px[1] as u32 * gb) / 255) as u8;
        px[2] = ((px[2] as u32 * rb) / 255) as u8;
    }
    let boxed = buf.into_boxed_slice();
    let ptr0 = boxed.as_ptr();
    ctx.buffers.push(boxed);
    let mut bmp: *mut GpBitmap = std::ptr::null_mut();
    // PixelFormat32bppPARGB = 0x000E200B, 64x64, stride 256.
    if GdipCreateBitmapFromScan0(64, 64, 256, 0x000E_200B, Some(ptr0), &mut bmp).0 != 0 {
        return std::ptr::null_mut();
    }
    ctx.icons.insert(ck, bmp);
    bmp
}

// ---------------------------------------------------------------------------
// Form model
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Label,
    Text,
    Check,
    Combo,
    List,
    Button,
    Chrome,
}

#[derive(Clone)]
pub struct Field {
    pub id: i32,
    pub kind: Kind,
    pub rect: RectF,
    pub text: String,
    pub placeholder: String,
    pub items: Vec<String>,
    pub sel: usize,
    pub checked: bool,
    pub face: u8,
    pub size: f32,
    pub color: u8,
    pub align: u8,
    pub accent: u8,
    pub primary: bool,
    pub row_h: f32,
    pub max_len: usize,
    pub show_icons: bool,
}

enum Decor {
    Card { rect: RectF, accent: u8, title: String },
    NoteBox { rect: RectF },
    Swatch { rect: RectF, field: i32 },
    Logo { x: f32, y: f32, size: f32 },
    Shapes { x: f32, y: f32, k: f32 },
    Rule { x1: f32, y1: f32, x2: f32, y2: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Click(i32),
    Combo(i32),
    List(i32, usize),
}

fn inside(r: &RectF, x: f32, y: f32) -> bool {
    x >= r.X && x <= r.X + r.Width && y >= r.Y && y <= r.Y + r.Height
}

fn base_field(id: i32, kind: Kind, x: f32, y: f32, w: f32, h: f32) -> Field {
    Field {
        id,
        kind,
        rect: RectF { X: x, Y: y, Width: w, Height: h },
        text: String::new(),
        placeholder: String::new(),
        items: Vec::new(),
        sel: 0,
        checked: false,
        face: F_BODY,
        size: 13.5,
        color: C_INK,
        align: 0,
        accent: 0,
        primary: false,
        row_h: 22.0,
        max_len: 0,
        show_icons: false,
    }
}

pub struct Form {
    decor: Vec<Decor>,
    fields: Vec<Field>,
    w: f32,
    h: f32,
    hover: Option<usize>,
    pressed: Option<usize>,
    focus: Option<usize>,
    caret: usize,
    select_all: bool,
    open_combo: Option<usize>,
    open_hover: Option<usize>,
    list_hover: Option<usize>,
    scroll: HashMap<i32, usize>,
}

impl Form {
    pub fn new() -> Self {
        Form {
            decor: Vec::new(),
            fields: Vec::new(),
            w: 800.0,
            h: 600.0,
            hover: None,
            pressed: None,
            focus: None,
            caret: 0,
            select_all: false,
            open_combo: None,
            open_hover: None,
            list_hover: None,
            scroll: HashMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.decor.clear();
        self.fields.clear();
        self.hover = None;
        self.pressed = None;
        self.focus = None;
        self.caret = 0;
        self.select_all = false;
        self.open_combo = None;
        self.open_hover = None;
        self.list_hover = None;
        self.scroll.clear();
    }

    pub fn set_size(&mut self, w: f32, h: f32) {
        self.w = w;
        self.h = h;
    }

    // ---- builders ----

    pub fn card(&mut self, x: f32, y: f32, w: f32, h: f32, accent: u8, title: &str) {
        self.decor.push(Decor::Card {
            rect: RectF { X: x, Y: y, Width: w, Height: h },
            accent,
            title: title.to_string(),
        });
    }

    pub fn note_box(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.decor.push(Decor::NoteBox { rect: RectF { X: x, Y: y, Width: w, Height: h } });
    }

    pub fn swatch(&mut self, x: f32, y: f32, w: f32, h: f32, field: i32) {
        self.decor.push(Decor::Swatch { rect: RectF { X: x, Y: y, Width: w, Height: h }, field });
    }

    pub fn logo(&mut self, x: f32, y: f32, size: f32) {
        self.decor.push(Decor::Logo { x, y, size });
    }

    pub fn shapes(&mut self, x: f32, y: f32, k: f32) {
        self.decor.push(Decor::Shapes { x, y, k });
    }

    pub fn rule(&mut self, x1: f32, y1: f32, x2: f32, y2: f32) {
        self.decor.push(Decor::Rule { x1, y1, x2, y2 });
    }

    pub fn label(&mut self, id: i32, x: f32, y: f32, w: f32, h: f32, text: &str, face: u8, size: f32, color: u8, align: u8) {
        let mut f = base_field(id, Kind::Label, x, y, w, h);
        f.text = text.to_string();
        f.face = face;
        f.size = size;
        f.color = color;
        f.align = align;
        self.fields.push(f);
    }

    pub fn text_field(&mut self, id: i32, x: f32, y: f32, w: f32, h: f32, value: &str, placeholder: &str) {
        let mut f = base_field(id, Kind::Text, x, y, w, h);
        f.text = value.to_string();
        f.placeholder = placeholder.to_string();
        f.max_len = 80;
        self.fields.push(f);
    }

    pub fn check(&mut self, id: i32, x: f32, y: f32, w: f32, h: f32, label: &str, checked: bool) {
        let mut f = base_field(id, Kind::Check, x, y, w, h);
        f.text = label.to_string();
        f.checked = checked;
        f.size = 11.8;
        self.fields.push(f);
    }

    pub fn combo(&mut self, id: i32, x: f32, y: f32, w: f32, h: f32, items: &[&str], sel: usize) {
        let mut f = base_field(id, Kind::Combo, x, y, w, h);
        f.items = items.iter().map(|s| s.to_string()).collect();
        f.sel = sel.min(items.len().saturating_sub(1));
        f.size = 12.5;
        self.fields.push(f);
    }

    pub fn list(&mut self, id: i32, x: f32, y: f32, w: f32, h: f32, items: Vec<String>, sel: usize, row_h: f32, size: f32) {
        let mut f = base_field(id, Kind::List, x, y, w, h);
        f.items = items;
        f.sel = sel;
        f.row_h = row_h;
        f.size = size;
        self.fields.push(f);
        self.clamp_scroll_by_id(id);
        self.ensure_visible(id);
    }

    pub fn list_icons(&mut self, id: i32, x: f32, y: f32, w: f32, h: f32, items: Vec<String>, sel: usize, row_h: f32, size: f32) {
        self.list(id, x, y, w, h, items, sel, row_h, size);
        if let Some(i) = self.field_index(id) {
            self.fields[i].show_icons = true;
            self.fields[i].placeholder = "No icons match".to_string();
        }
    }

    pub fn button(&mut self, id: i32, x: f32, y: f32, w: f32, h: f32, label: &str, primary: bool, accent: u8) {
        let mut f = base_field(id, Kind::Button, x, y, w, h);
        f.text = label.to_string();
        f.primary = primary;
        f.accent = accent;
        f.size = 12.0;
        f.align = 1;
        self.fields.push(f);
    }

    pub fn set_align(&mut self, id: i32, align: u8) {
        if let Some(i) = self.field_index(id) {
            self.fields[i].align = align;
        }
    }

    pub fn chrome(&mut self, w: f32) {
        let mut min = base_field(ID_MIN, Kind::Chrome, w - 94.0, 12.0, 34.0, 30.0);
        min.size = 14.0;
        let mut close = base_field(ID_CLOSE, Kind::Chrome, w - 52.0, 12.0, 34.0, 30.0);
        close.size = 14.0;
        self.fields.push(min);
        self.fields.push(close);
    }

    // ---- accessors ----

    pub fn field_index(&self, id: i32) -> Option<usize> {
        self.fields.iter().position(|f| f.id == id && id != 0)
    }

    pub fn text_value(&self, id: i32) -> String {
        self.field_index(id).map(|i| self.fields[i].text.clone()).unwrap_or_default()
    }

    pub fn set_text(&mut self, id: i32, value: &str) -> bool {
        let Some(i) = self.field_index(id) else { return false; };
        self.fields[i].text = value.to_string();
        if self.focus == Some(i) {
            self.caret = value.chars().count();
            self.select_all = false;
        }
        true
    }

    pub fn checked(&self, id: i32) -> bool {
        self.field_index(id).map(|i| self.fields[i].checked).unwrap_or(false)
    }

    pub fn set_font(&mut self, id: i32, face: u8, size: f32) {
        if let Some(i) = self.field_index(id) {
            self.fields[i].face = face;
            self.fields[i].size = size;
        }
    }

    pub fn set_checked(&mut self, id: i32, value: bool) {
        if let Some(i) = self.field_index(id) {
            self.fields[i].checked = value;
        }
    }

    pub fn sel(&self, id: i32) -> usize {
        self.field_index(id).map(|i| self.fields[i].sel).unwrap_or(0)
    }

    pub fn set_sel(&mut self, id: i32, sel: usize) {
        if let Some(i) = self.field_index(id) {
            let max = self.fields[i].items.len().saturating_sub(1);
            self.fields[i].sel = sel.min(max);
            self.clamp_scroll(i);
            self.ensure_visible_idx(i);
        }
    }


    pub fn set_list(&mut self, id: i32, items: Vec<String>, sel: usize) {
        if let Some(i) = self.field_index(id) {
            self.fields[i].items = items;
            let max = self.fields[i].items.len().saturating_sub(1);
            self.fields[i].sel = if sel == usize::MAX { usize::MAX } else { sel.min(max) };
            self.clamp_scroll(i);
            self.ensure_visible_idx(i);
        }
    }

    fn visible_rows_idx(&self, i: usize) -> usize {
        let f = &self.fields[i];
        (((f.rect.Height - 8.0) / f.row_h.max(1.0)).floor() as usize).max(1)
    }

    fn max_scroll_idx(&self, i: usize) -> usize {
        let total = self.fields[i].items.len();
        total.saturating_sub(self.visible_rows_idx(i))
    }

    fn clamp_scroll(&mut self, i: usize) {
        let id = self.fields[i].id;
        let max = self.max_scroll_idx(i);
        let cur = *self.scroll.get(&id).unwrap_or(&0);
        let clamped = cur.min(max);
        if clamped != cur || !self.scroll.contains_key(&id) {
            self.scroll.insert(id, clamped);
        }
    }

    fn clamp_scroll_by_id(&mut self, id: i32) {
        if let Some(i) = self.field_index(id) {
            self.clamp_scroll(i);
        }
    }

    pub fn ensure_visible(&mut self, id: i32) {
        if let Some(i) = self.field_index(id) {
            self.clamp_scroll(i);
            self.ensure_visible_idx(i);
        }
    }

    fn ensure_visible_idx(&mut self, i: usize) {
        let id = self.fields[i].id;
        let total = self.fields[i].items.len();
        let sel = self.fields[i].sel;
        if sel == usize::MAX || sel >= total {
            return;
        }
        let visible = self.visible_rows_idx(i);
        let max = self.max_scroll_idx(i);
        let cur = (*self.scroll.get(&id).unwrap_or(&0)).min(max);
        let next = if sel < cur {
            sel
        } else if sel >= cur + visible {
            sel + 1 - visible
        } else {
            cur
        };
        self.scroll.insert(id, next.min(max));
    }

    // ---- geometry helpers ----

    fn field_at(&self, x: f32, y: f32) -> Option<usize> {
        for (i, f) in self.fields.iter().enumerate().rev() {
            if f.kind == Kind::Label {
                continue;
            }
            if inside(&f.rect, x, y) {
                return Some(i);
            }
        }
        None
    }

    fn popup_rect(&self, ci: usize) -> (RectF, f32) {
        let f = &self.fields[ci];
        let ih = 30.0f32;
        let ph = 8.0 + ih * f.items.len() as f32;
        let mut py = f.rect.Y + f.rect.Height + 5.0;
        if py + ph > self.h - 8.0 {
            py = (f.rect.Y - ph - 5.0).max(8.0);
        }
        (RectF { X: f.rect.X, Y: py, Width: f.rect.Width, Height: ph }, ih)
    }

    pub fn is_draggable(&self, x: f32, y: f32) -> bool {
        y >= 0.0 && y < 120.0 && x >= 0.0 && x < self.w - 110.0
    }

    pub fn wants_ibeam(&self, x: f32, y: f32) -> bool {
        self.field_at(x, y).map(|i| self.fields[i].kind == Kind::Text).unwrap_or(false)
    }

    // ---- events ----

    pub fn on_mouse_move(&mut self, x: f32, y: f32) -> bool {
        let old_hover = self.hover;
        let old_lh = self.list_hover;
        let old_oh = self.open_hover;
        if let Some(ci) = self.open_combo {
            let (pr, ih) = self.popup_rect(ci);
            if inside(&pr, x, y) {
                let k = ((y - pr.Y - 4.0) / ih).floor();
                self.open_hover = if k >= 0.0 { Some(k as usize) } else { None };
            } else {
                self.open_hover = None;
            }
            self.hover = None;
            self.list_hover = None;
        } else {
            self.hover = None;
            self.list_hover = None;
            if let Some(fi) = self.field_at(x, y) {
                self.hover = Some(fi);
                if self.fields[fi].kind == Kind::List {
                    let r = self.fields[fi].rect.clone();
                    let off = *self.scroll.get(&self.fields[fi].id).unwrap_or(&0);
                    let rel = y - r.Y - 4.0;
                    if rel >= 0.0 {
                        let row = off + (rel / self.fields[fi].row_h).floor() as usize;
                        if row < self.fields[fi].items.len() {
                            self.list_hover = Some(row);
                        }
                    }
                }
            }
        }
        self.hover != old_hover || self.list_hover != old_lh || self.open_hover != old_oh
    }

    pub fn on_mouse_leave(&mut self) -> bool {
        let changed = self.hover.is_some() || self.list_hover.is_some() || self.open_hover.is_some();
        self.hover = None;
        self.list_hover = None;
        self.open_hover = None;
        changed
    }

    pub fn on_mouse_down(&mut self, x: f32, y: f32) -> Option<Event> {
        if let Some(ci) = self.open_combo {
            let (pr, ih) = self.popup_rect(ci);
            if inside(&pr, x, y) {
                let k = ((y - pr.Y - 4.0) / ih).floor();
                let len = self.fields[ci].items.len();
                if k >= 0.0 && (k as usize) < len {
                    let k = k as usize;
                    let id = self.fields[ci].id;
                    self.fields[ci].sel = k;
                    self.open_combo = None;
                    self.open_hover = None;
                    return Some(Event::Combo(id));
                }
            }
            self.open_combo = None;
            self.open_hover = None;
        }
        let Some(fi) = self.field_at(x, y) else {
            self.focus = None;
            self.select_all = false;
            self.pressed = None;
            return None;
        };
        match self.fields[fi].kind {
            Kind::Chrome | Kind::Button | Kind::Check => {
                self.pressed = Some(fi);
                self.focus = None;
                self.select_all = false;
                None
            }
            Kind::Text => {
                self.focus = Some(fi);
                self.pressed = None;
                self.select_all = false;
                let f = &self.fields[fi];
                let len = f.text.chars().count();
                let inner_x = f.rect.X + 10.0;
                let rel = (x - inner_x).max(0.0);
                let approx = (len as f32 * f.size * 0.56).max(1.0);
                let frac = (rel / approx).clamp(0.0, 1.0);
                self.caret = (frac * len as f32).round().clamp(0.0, len as f32) as usize;
                None
            }
            Kind::Combo => {
                self.focus = None;
                self.select_all = false;
                self.open_combo = Some(fi);
                self.open_hover = None;
                None
            }
            Kind::List => {
                self.focus = None;
                self.select_all = false;
                let r = self.fields[fi].rect.clone();
                let id = self.fields[fi].id;
                let off = *self.scroll.get(&id).unwrap_or(&0);
                let rel = y - r.Y - 4.0;
                if rel >= 0.0 && x <= r.X + r.Width - 12.0 {
                    let row = off + (rel / self.fields[fi].row_h).floor() as usize;
                    if row < self.fields[fi].items.len() {
                        self.fields[fi].sel = row;
                        return Some(Event::List(id, row));
                    }
                }
                None
            }
            Kind::Label => None,
        }
    }

    pub fn on_mouse_up(&mut self, x: f32, y: f32) -> Option<Event> {
        let pi = self.pressed.take()?;
        let f = self.fields.get(pi)?;
        if !inside(&f.rect, x, y) {
            return None;
        }
        let id = f.id;
        match f.kind {
            Kind::Button | Kind::Chrome => Some(Event::Click(id)),
            Kind::Check => {
                let v = !self.fields[pi].checked;
                self.fields[pi].checked = v;
                Some(Event::Click(id))
            }
            _ => None,
        }
    }

    pub fn on_capture_lost(&mut self) -> bool {
        let had = self.pressed.is_some();
        self.pressed = None;
        had
    }

    pub fn on_wheel(&mut self, x: f32, y: f32, delta: i32) -> bool {
        let Some(fi) = self.field_at(x, y) else { return false; };
        if self.fields[fi].kind != Kind::List {
            return false;
        }
        let notches = (delta as f32 / 120.0).round() as i32;
        if notches == 0 {
            return false;
        }
        let id = self.fields[fi].id;
        let max = self.max_scroll_idx(fi);
        let cur = (*self.scroll.get(&id).unwrap_or(&0)).min(max) as i32;
        let next = (cur - notches).clamp(0, max as i32) as usize;
        if next != cur as usize {
            self.scroll.insert(id, next);
            true
        } else {
            false
        }
    }

    pub fn on_char(&mut self, ch: u16) -> bool {
        let Some(fi) = self.focus else { return false; };
        if self.fields[fi].kind != Kind::Text {
            return false;
        }
        let Some(c) = char::from_u32(ch as u32) else { return false; };
        if c.is_control() {
            return false;
        }
        let max_len = if self.fields[fi].max_len == 0 { 128 } else { self.fields[fi].max_len };
        let mut chars: Vec<char> = self.fields[fi].text.chars().collect();
        if self.select_all {
            chars.clear();
            self.caret = 0;
            self.select_all = false;
        }
        if chars.len() >= max_len {
            return false;
        }
        let mut caret = self.caret.min(chars.len());
        chars.insert(caret, c);
        caret += 1;
        self.fields[fi].text = chars.into_iter().collect();
        self.caret = caret;
        true
    }

    pub fn on_key(&mut self, vk: u32, ctrl: bool) -> bool {
        const VK_BACK: u32 = 0x08;
        const VK_TAB: u32 = 0x09;
        const VK_ESCAPE: u32 = 0x1B;
        const VK_END: u32 = 0x23;
        const VK_HOME: u32 = 0x24;
        const VK_LEFT: u32 = 0x25;
        const VK_RIGHT: u32 = 0x27;
        const VK_DELETE: u32 = 0x2E;
        const VK_A: u32 = 0x41;
        let Some(fi) = self.focus else { return false; };
        if self.fields[fi].kind != Kind::Text {
            self.focus = None;
            return false;
        }
        let mut chars: Vec<char> = self.fields[fi].text.chars().collect();
        let len = chars.len();
        if vk == VK_ESCAPE || vk == VK_TAB {
            self.focus = None;
            self.select_all = false;
            return true;
        }
        if ctrl && vk == VK_A {
            self.select_all = true;
            self.caret = len;
            return true;
        }
        let caret = self.caret.min(len);
        let mut changed = false;
        match vk {
            VK_BACK => {
                if self.select_all {
                    chars.clear();
                    self.caret = 0;
                } else if caret > 0 {
                    chars.remove(caret - 1);
                    self.caret = caret - 1;
                }
                self.select_all = false;
                changed = true;
            }
            VK_DELETE => {
                if self.select_all {
                    chars.clear();
                    self.caret = 0;
                } else if caret < len {
                    chars.remove(caret);
                }
                self.select_all = false;
                changed = true;
            }
            VK_LEFT => {
                self.caret = if self.select_all { 0 } else { caret.saturating_sub(1) };
                self.select_all = false;
            }
            VK_RIGHT => {
                self.caret = if self.select_all { len } else { (caret + 1).min(len) };
                self.select_all = false;
            }
            VK_HOME => {
                self.caret = 0;
                self.select_all = false;
            }
            VK_END => {
                self.caret = len;
                self.select_all = false;
            }
            _ => {}
        }
        if changed {
            self.fields[fi].text = chars.into_iter().collect();
            // Let the caller repaint even when the text did not change (caret moved / selection cleared).
            return true;
        }
        // Backspace/Delete always request repaint.
        vk == VK_BACK || vk == VK_DELETE
    }

    pub fn on_blur(&mut self) -> bool {
        let had = self.pressed.is_some() || self.open_combo.is_some() || self.hover.is_some() || self.list_hover.is_some();
        self.pressed = None;
        self.open_combo = None;
        self.open_hover = None;
        self.list_hover = None;
        self.hover = None;
        had
    }

    // ---- painting ----

    pub unsafe fn paint(&self, hwnd: Hwnd, dark: bool) {
        paint_window(hwnd, |g, ctx, w, h| self.paint_inner(g, ctx, dark, w, h));
    }

    unsafe fn paint_inner(&self, g: *mut GpGraphics, ctx: &mut GpCtx, dark: bool, w: f32, h: f32) {
        let pal = palette(dark);
        fill_rect(g, 0.0, 0.0, w, h, pal.bg, 255);
        // Top four-colour strip with a slow sliding notch.
        let bars = [pal.red, pal.yellow, pal.blue, if dark { pal.bg } else { pal.cream }];
        for (i, c) in bars.iter().enumerate() {
            let x0 = w * i as f32 / 4.0;
            let x1 = w * (i + 1) as f32 / 4.0;
            fill_rect(g, x0, 0.0, x1 - x0 + 0.5, 8.0, *c, 255);
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let notch = ((now * 0.10).fract() * (w as f64 + 80.0) - 40.0) as f32;
        fill_rect(g, notch, 0.0, 26.0, 8.0, pal.bg, 255);
        // Outer hairline.
        stroke_round(g, 0.5, 0.5, w - 1.0, h - 1.0, 10.0, pal.border, 1.0, 220);

        for d in &self.decor {
            match d {
                Decor::Card { rect: r, accent, title } => {
                    fill_round(g, r.X, r.Y, r.Width, r.Height, 14.0, pal.card, 255);
                    stroke_round(g, r.X, r.Y, r.Width, r.Height, 14.0, pal.border, 1.0, 255);
                    if !title.is_empty() {
                        let tx = r.X + 24.0;
                        let ty = r.Y + 14.0;
                        let tw = r.Width - 48.0;
                        draw_text(g, ctx, F_BOLD, 18.0, pal.ink, 255, title, tx, ty, tw, 26.0, 0, false);
                        if dark && *accent > 0 {
                            let title_w = text_width(g, ctx, F_BOLD, 18.0, title);
                            let bx = tx + title_w + 14.0;
                            let bend = r.X + r.Width - 24.0;
                            if bend - bx > 14.0 {
                                let c = match accent {
                                    1 => pal.red,
                                    2 => pal.yellow,
                                    3 => pal.blue,
                                    _ => pal.ink,
                                };
                                fill_round(g, bx, r.Y + 26.0, bend - bx, 3.5, 1.75, c, 235);
                            }
                        }
                    }
                }
                Decor::NoteBox { rect: r } => {
                    fill_round(g, r.X, r.Y, r.Width, r.Height, 8.0, pal.input_bg, 255);
                    stroke_round(g, r.X, r.Y, r.Width, r.Height, 8.0, pal.input_border, 1.0, 255);
                }
                Decor::Swatch { rect: r, field } => {
                    let mut c = 0x6E_7A88u32;
                    if let Some(fi) = self.field_index(*field) {
                        let hex = oled_core::normalize_color(&self.fields[fi].text, "#6E7A88");
                        if let std::result::Result::Ok(v) = u32::from_str_radix(hex.trim_start_matches('#'), 16) {
                            c = v & 0x00FF_FFFF;
                        }
                    }
                    fill_round(g, r.X, r.Y, r.Width, r.Height, 5.0, c, 255);
                    stroke_round(g, r.X, r.Y, r.Width, r.Height, 5.0, mix(c, 0x000000, 0.28), 1.0, 255);
                }
                Decor::Logo { x, y, size } => {
                    let s = *size;
                    let half = s * 0.46;
                    let gap = s * 0.08;
                    fill_round(g, *x, *y, half, half, 2.0, pal.red, 255);
                    fill_circle(g, x + half + gap + half * 0.5, y + half * 0.5, half * 0.5, pal.cream, 255);
                    fill_round(g, *x, y + half + gap, half, half, 2.0, pal.blue, 255);
                    let qx = x + half + gap;
                    let qy = y + half + gap;
                    fill_pie(g, qx + half * 0.5, qy + half * 0.5, half * 0.5, 0.0, 90.0, pal.yellow, 255);
                }
                Decor::Shapes { x, y, k } => {
                    let k = *k;
                    for row in 0..4 {
                        for col in 0..5 {
                            fill_circle(g, x + col as f32 * 11.0 * k, y + 8.0 * k + row as f32 * 11.0 * k, 1.9 * k, pal.muted, 190);
                        }
                    }
                    let dome_x = x + 66.0 * k;
                    let dome_y = y + 62.0 * k;
                    fill_pie(g, dome_x, dome_y, 30.0 * k, 180.0, 180.0, pal.yellow, 255);
                    fill_round(g, x + 88.0 * k, y + 4.0 * k, 28.0 * k, 28.0 * k, 1.5, pal.red, 255);
                    fill_round(g, x + 106.0 * k, y + 36.0 * k, 24.0 * k, 24.0 * k, 1.5, pal.blue, 255);
                }
                Decor::Rule { x1, y1, x2, y2 } => {
                    stroke_line(g, *x1, *y1, *x2, *y2, pal.border, 1.0, 200);
                }
            }
        }

        for (idx, f) in self.fields.iter().enumerate() {
            let hovered = self.hover == Some(idx);
            let pressed = self.pressed == Some(idx);
            let focused = self.focus == Some(idx);
            let r = &f.rect;
            match f.kind {
                Kind::Label => {
                    let c = role_color(&pal, f.color);
                    draw_text(g, ctx, f.face, f.size, c, 255, &f.text, r.X, r.Y, r.Width, r.Height, f.align, f.id != 0);
                }
                Kind::Text => {
                    let bg = pal.input_bg;
                    let mut border = pal.input_border;
                    let mut bw = 1.0;
                    if focused {
                        border = pal.blue;
                        bw = 1.6;
                    } else if hovered {
                        border = pal.border_hi;
                    }
                    fill_round(g, r.X, r.Y, r.Width, r.Height, 8.0, bg, 255);
                    stroke_round(g, r.X, r.Y, r.Width, r.Height, 8.0, border, bw, 255);
                    let chars: Vec<char> = f.text.chars().collect();
                    let len = chars.len();
                    let caret = self.caret.min(len);
                    let avail = (r.Width - 20.0).max(8.0);
                    let scroll = if focused {
                        let prefix: String = chars[..caret].iter().collect();
                        let w_prefix = text_width(g, ctx, F_BODY, f.size, &prefix);
                        if w_prefix > avail - 2.0 {
                            -(w_prefix - (avail - 2.0))
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    };
                    let _ = GdipSetClipRect(g, r.X + 6.0, r.Y + 1.0, r.Width - 12.0, r.Height - 2.0, CombineModeIntersect);
                    let tx = r.X + 10.0 + scroll;
                    if focused && self.select_all && !f.text.is_empty() {
                        let tw = text_width(g, ctx, F_BODY, f.size, &f.text);
                        let vx = if scroll < 0.0 { r.X + 8.0 } else { tx - 2.0 };
                        fill_round(g, vx, r.Y + 5.0, (tw + 4.0).min(r.Width - 12.0), r.Height - 10.0, 3.0, pal.blue, 110);
                    }
                    if f.text.is_empty() && !focused && !f.placeholder.is_empty() {
                        draw_text(g, ctx, F_BODY, f.size, pal.muted, 220, &f.placeholder, tx, r.Y, r.Width, r.Height, 0, true);
                    } else {
                        draw_text(g, ctx, F_BODY, f.size, pal.ink, 255, &f.text, tx, r.Y, r.Width + scroll.abs() + 20.0, r.Height, 0, false);
                    }
                    if focused && !self.select_all {
                        let blink = (now * 1.8).fract() < 0.58;
                        if blink {
                            let prefix: String = chars[..caret].iter().collect();
                            let cxp = tx + text_width(g, ctx, F_BODY, f.size, &prefix);
                            let vx = cxp.clamp(r.X + 7.0, r.X + r.Width - 8.0);
                            fill_rect(g, vx, r.Y + 7.0, 1.6, r.Height - 14.0, pal.ink, 255);
                        }
                    }
                    let _ = GdipResetClip(g);
                }
                Kind::Check => {
                    let box_s = 18.0f32;
                    let bx = r.X;
                    let by = r.Y + (r.Height - box_s) * 0.5;
                    let (fill_c, border_c) = if f.checked {
                        (pal.ink, pal.ink)
                    } else {
                        (pal.input_bg, if hovered || pressed { pal.ink } else { pal.border_hi })
                    };
                    fill_round(g, bx, by, box_s, box_s, 4.5, fill_c, 255);
                    stroke_round(g, bx, by, box_s, box_s, 4.5, border_c, 1.4, 255);
                    if f.checked {
                        let p1 = PointF { X: bx + 4.2, Y: by + 9.2 };
                        let p2 = PointF { X: bx + 7.8, Y: by + 12.8 };
                        let p3 = PointF { X: bx + 13.8, Y: by + 5.6 };
                        let pts = [p1, p2, p3];
                        let c = 0xFF00_0000 | (pal.bg & 0x00FF_FFFF);
                        let pen = cached_pen(c, 255, 2.2, true);
                        if !pen.is_null() {
                            let _ = GdipDrawLines(g, pen, pts.as_ptr(), 3);
                        }
                    }
                    draw_text(g, ctx, F_BOLD, f.size, pal.ink, 255, &f.text, r.X + 27.0, r.Y, r.Width - 27.0, r.Height, 0, true);
                }
                Kind::Combo => {
                    let open = self.open_combo == Some(idx);
                    let border = if open {
                        pal.blue
                    } else if hovered {
                        pal.border_hi
                    } else {
                        pal.input_border
                    };
                    let bw = if open { 1.6 } else { 1.0 };
                    fill_round(g, r.X, r.Y, r.Width, r.Height, 8.0, pal.input_bg, 255);
                    stroke_round(g, r.X, r.Y, r.Width, r.Height, 8.0, border, bw, 255);
                    let label = f.items.get(f.sel).cloned().unwrap_or_default();
                    draw_text(g, ctx, F_BODY, f.size, pal.ink, 255, &label, r.X + 11.0, r.Y, r.Width - 34.0, r.Height, 0, true);
                    let cx = r.X + r.Width - 18.0;
                    let cy = r.Y + r.Height * 0.5 - 1.0;
                    stroke_line(g, cx - 4.5, cy - 2.2, cx, cy + 2.2, pal.ink, 1.6, 255);
                    stroke_line(g, cx, cy + 2.2, cx + 4.5, cy - 2.2, pal.ink, 1.6, 255);
                }
                Kind::List => {
                    let border = if hovered { pal.border_hi } else { pal.input_border };
                    fill_round(g, r.X, r.Y, r.Width, r.Height, 8.0, pal.input_bg, 255);
                    stroke_round(g, r.X, r.Y, r.Width, r.Height, 8.0, border, 1.0, 255);
                    let visible = self.visible_rows_idx(idx);
                    let max_off = f.items.len().saturating_sub(visible);
                    let off = (*self.scroll.get(&f.id).unwrap_or(&0)).min(max_off);
                    let _ = GdipSetClipRect(g, r.X + 4.0, r.Y + 3.0, r.Width - 8.0, r.Height - 6.0, CombineModeIntersect);
                    if f.items.is_empty() {
                        let empty = if f.placeholder.is_empty() { "No items" } else { &f.placeholder };
                        draw_text(g, ctx, F_BODY, f.size, pal.muted, 230, empty, r.X + 14.0, r.Y, r.Width - 28.0, r.Height, 0, false);
                    }
                    for vi in 0..visible {
                        let row = off + vi;
                        if row >= f.items.len() {
                            break;
                        }
                        let y0 = r.Y + 4.0 + vi as f32 * f.row_h;
                        let selected = f.sel == row;
                        if selected {
                            fill_round(g, r.X + 4.0, y0, r.Width - 8.0, f.row_h, 5.0, pal.blue, if dark { 120 } else { 60 });
                        } else if hovered && self.list_hover == Some(row) {
                            fill_round(g, r.X + 4.0, y0, r.Width - 8.0, f.row_h, 5.0, pal.track, if dark { 110 } else { 140 });
                        }
                        let item = &f.items[row];
                        let is_catalog = f.show_icons;
                        if is_catalog {
                            let bmp = icon_bitmap(ctx, item, if selected { pal.ink } else { mix(pal.ink, pal.bg, 0.12) });
                            if !bmp.is_null() {
                                let isz = (f.row_h - 5.0).min(18.0);
                                let _ = GdipDrawImageRect(g, bmp as *mut GpImage, r.X + 10.0, y0 + (f.row_h - isz) * 0.5, isz, isz);
                            }
                        }
                        let tx = if is_catalog { r.X + 32.0 } else { r.X + 12.0 };
                        let face = if selected { F_BOLD } else { F_BODY };
                        draw_text(g, ctx, face, f.size, pal.ink, 255, item, tx, y0, r.X + r.Width - tx - 14.0, f.row_h, 0, true);
                    }
                    let _ = GdipResetClip(g);
                    if f.items.len() > visible {
                        let track_x = r.X + r.Width - 9.0;
                        let track_y = r.Y + 8.0;
                        let track_h = r.Height - 16.0;
                        fill_round(g, track_x, track_y, 3.0, track_h, 1.5, pal.track, 180);
                        let thumb_h = (track_h * visible as f32 / f.items.len() as f32).max(22.0).min(track_h);
                        let denom = max_off.max(1) as f32;
                        let ty = track_y + (track_h - thumb_h) * off as f32 / denom;
                        fill_round(g, track_x, ty, 3.0, thumb_h, 1.5, pal.muted, 230);
                    }
                }
                Kind::Button => {
                    draw_button(g, ctx, &pal, dark, r, &f.text, f.primary, f.accent, f.size, hovered, pressed, f.align);
                }
                Kind::Chrome => {
                    let is_close = f.id == ID_CLOSE;
                    if hovered || pressed {
                        let bg = if is_close {
                            if pressed { mix(pal.red, 0x000000, 0.18) } else { pal.red }
                        } else if pressed {
                            mix(pal.card_hover, pal.ink, 0.10)
                        } else {
                            pal.card_hover
                        };
                        fill_round(g, r.X, r.Y, r.Width, r.Height, 7.0, bg, 255);
                    }
                    let glyph = if is_close && (hovered || pressed) { pal.cream } else { pal.ink };
                    let cx = r.X + r.Width * 0.5;
                    let cy = r.Y + r.Height * 0.5;
                    if is_close {
                        stroke_line(g, cx - 5.2, cy - 5.2, cx + 5.2, cy + 5.2, glyph, 1.7, 255);
                        stroke_line(g, cx + 5.2, cy - 5.2, cx - 5.2, cy + 5.2, glyph, 1.7, 255);
                    } else {
                        stroke_line(g, cx - 6.0, cy, cx + 6.0, cy, glyph, 1.8, 255);
                    }
                }
            }
        }

        // Dropdown popup drawn above everything else.
        if let Some(ci) = self.open_combo {
            if let Some(f) = self.fields.get(ci) {
                let (pr, ih) = self.popup_rect(ci);
                fill_round(g, pr.X + 1.0, pr.Y + 3.0, pr.Width, pr.Height, 9.0, 0x000000, if dark { 80 } else { 28 });
                fill_round(g, pr.X, pr.Y, pr.Width, pr.Height, 8.0, pal.popup_bg, 255);
                stroke_round(g, pr.X, pr.Y, pr.Width, pr.Height, 8.0, pal.border_hi, 1.1, 255);
                for (k, item) in f.items.iter().enumerate() {
                    let ir = RectF { X: pr.X + 4.0, Y: pr.Y + 4.0 + k as f32 * ih, Width: pr.Width - 8.0, Height: ih };
                    if self.open_hover == Some(k) {
                        fill_round(g, ir.X, ir.Y, ir.Width, ir.Height, 5.0, pal.track, if dark { 200 } else { 160 });
                    }
                    let selected = k == f.sel;
                    draw_text(g, ctx, if selected { F_BOLD } else { F_BODY }, 12.5, pal.ink, 255, item, ir.X + 10.0, ir.Y, ir.Width - 20.0, ir.Height, 0, true);
                    if selected {
                        fill_circle(g, ir.X + ir.Width - 12.0, ir.Y + ir.Height * 0.5, 3.0, pal.blue, 255);
                    }
                }
            }
        }
    }
}

unsafe fn draw_button(
    g: *mut GpGraphics,
    ctx: &mut GpCtx,
    pal: &Palette,
    dark: bool,
    r: &RectF,
    label: &str,
    primary: bool,
    accent: u8,
    size: f32,
    hovered: bool,
    pressed: bool,
    align: u8,
) {
    let accent_color = if primary {
        pal.red
    } else {
        match accent {
            C_RED => pal.red,
            C_YELLOW => pal.yellow,
            C_BLUE => pal.blue,
            _ => 0,
        }
    };
    if dark && primary {
        let base = if pressed {
            mix(pal.red, 0x000000, 0.16)
        } else if hovered {
            mix(pal.red, 0xFFFFFF, 0.12)
        } else {
            pal.red
        };
        fill_round(g, r.X, r.Y, r.Width, r.Height, 8.0, base, 255);
        stroke_round(g, r.X, r.Y, r.Width, r.Height, 8.0, mix(pal.red, 0x000000, 0.22), 1.0, 255);
        draw_text(g, ctx, F_BOLD, size, pal.cream, 255, label, r.X + 8.0, r.Y, r.Width - 16.0, r.Height, align, true);
        return;
    }
    // Outline / light-theme / accent buttons.
    let (fill_c, border_c) = if dark {
        let f = if pressed {
            mix(pal.card, pal.ink, 0.12)
        } else if hovered {
            pal.hover_bg
        } else {
            mix(pal.card, pal.ink, 0.035)
        };
        (f, if hovered { pal.border_hi } else { pal.border })
    } else {
        let f = if pressed {
            mix(pal.input_bg, 0x000000, 0.08)
        } else if hovered {
            0xFBF9F3
        } else {
            pal.input_bg
        };
        (f, if hovered { pal.border_hi } else { pal.input_border })
    };
    fill_round(g, r.X, r.Y, r.Width, r.Height, 8.0, fill_c, 255);
    stroke_round(g, r.X, r.Y, r.Width, r.Height, 8.0, border_c, 1.0, 255);
    if accent_color != 0 {
        if dark {
            fill_round(g, r.X + 2.5, r.Y + 6.0, 4.0, r.Height - 12.0, 2.0, accent_color, 255);
        } else {
            fill_round(g, r.X + 2.5, r.Y + 5.0, 4.0, r.Height - 10.0, 2.0, accent_color, 255);
            fill_tri(g, (r.X + 1.0, r.Y + r.Height - 1.0), (r.X + 1.0, r.Y + r.Height - 10.0), (r.X + 10.0, r.Y + r.Height - 1.0), accent_color, 255);
        }
    }
    let left_pad = if accent_color != 0 { 14.0 } else { 10.0 };
    let (tx, tw) = if align == 1 {
        (r.X + 8.0, r.Width - 16.0)
    } else {
        (r.X + left_pad, r.Width - left_pad - 8.0)
    };
    draw_text(g, ctx, F_BOLD, size, pal.ink, 255, label, tx, r.Y, tw, r.Height, align, true);
}

// ---------------------------------------------------------------------------
// Public GDI+ canvas helpers (for OSD, Identify card and other custom surfaces)
// ---------------------------------------------------------------------------

/// Paints `hwnd`'s client area into the reusable UI-thread back buffer and
/// blits it to the window. `draw` receives the offscreen HDC and client size.
pub unsafe fn paint_backbuffer(hwnd: Hwnd, draw: impl FnOnce(HDC, i32, i32)) {
    let hwnd_w = windows::Win32::Foundation::HWND(hwnd as *mut c_void);
    let mut ps = windows::Win32::Graphics::Gdi::PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd_w, &mut ps);
    let mut rc = RECT::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd_w, &mut rc);
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    BACKBUFFER.with(|cell| {
        let mut slot = cell.borrow_mut();
        let need_new = match slot.as_ref() {
            Some(b) => b.w < w || b.h < h,
            None => true,
        };
        if need_new {
            if let Some(old) = slot.take() {
                let _ = DeleteDC(old.dc);
                let _ = DeleteObject(old.bitmap);
            }
            let dc = CreateCompatibleDC(hdc);
            let bitmap = CreateCompatibleBitmap(hdc, w, h);
            if !dc.0.is_null() && !bitmap.0.is_null() {
                *slot = Some(BackBuffer { dc, bitmap, w, h });
            }
        }
        if let Some(b) = slot.as_ref() {
            let old = SelectObject(b.dc, b.bitmap);
            draw(b.dc, w, h);
            let _ = BitBlt(hdc, 0, 0, w, h, b.dc, 0, 0, SRCCOPY);
            SelectObject(b.dc, old);
        }
    });
    let _ = EndPaint(hwnd_w, &ps);
}

/// True when the window is minimized (used to skip animation repaints).
pub unsafe fn is_minimized(hwnd: Hwnd) -> bool {
    windows::Win32::UI::WindowsAndMessaging::IsIconic(windows::Win32::Foundation::HWND(hwnd as *mut c_void)).as_bool()
}

/// Paints `hwnd`'s client area on an anti-aliased, double-buffered GDI+ canvas.
pub unsafe fn paint_window(hwnd: Hwnd, draw: impl FnOnce(*mut GpGraphics, &mut GpCtx, f32, f32)) {
    paint_backbuffer(hwnd, |mem_dc, w, h| {
        with_gp(|_| ());
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        if GdipCreateFromHDC(mem_dc, &mut g).0 == 0 && !g.is_null() {
            let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            let _ = GdipSetPixelOffsetMode(g, PixelOffsetModeHighQuality);
            let _ = GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
            let _ = GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
            let _ = GdipSetCompositingQuality(g, CompositingQualityHighQuality);
            with_gp(|ctx| draw(g, ctx, w as f32, h as f32));
            let _ = GdipFlush(g, FlushIntentionSync);
            let _ = GdipDeleteGraphics(g);
        }
    });
}

pub unsafe fn gp_text(
    g: *mut GpGraphics,
    ctx: &mut GpCtx,
    face: u8,
    size: f32,
    color: u32,
    alpha: u8,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    align: u8,
    trim: bool,
) {
    draw_text(g, ctx, face, size, color, alpha, text, x, y, w, h, align, trim);
}

pub unsafe fn measure_text(face: u8, size: f32, text: &str) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let hdc = GetDC(0);
    let mut g: *mut GpGraphics = std::ptr::null_mut();
    let mut width = 0.0f32;
    if GdipCreateFromHDC(windows::Win32::Graphics::Gdi::HDC(hdc as *mut c_void), &mut g).0 == 0 && !g.is_null() {
        with_gp(|ctx| {
            let _ = GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
            width = text_width(g, ctx, face, size, text);
        });
        let _ = GdipDeleteGraphics(g);
    }
    let _ = ReleaseDC(0, hdc);
    width
}

pub unsafe fn gp_fill(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, color: u32, alpha: u8) {
    fill_rect(g, x, y, w, h, color, alpha);
}

pub unsafe fn gp_fill_round(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32, alpha: u8) {
    fill_round(g, x, y, w, h, r, color, alpha);
}

pub unsafe fn gp_stroke_round(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32, width: f32, alpha: u8) {
    stroke_round(g, x, y, w, h, r, color, width, alpha);
}

pub unsafe fn gp_circle(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32, alpha: u8) {
    fill_circle(g, cx, cy, r, color, alpha);
}

pub unsafe fn gp_pie(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, start: f32, sweep: f32, color: u32, alpha: u8) {
    fill_pie(g, cx, cy, r, start, sweep, color, alpha);
}

pub unsafe fn clip_round_window(hwnd: Hwnd, w: i32, h: i32, r: i32) {
    // GDI region for rounded borderless overlay windows.
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> isize;
        fn SetWindowRgn(hwnd: isize, rgn: isize, redraw: i32) -> i32;
    }
    let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, r, r);
    if rgn != 0 {
        let _ = SetWindowRgn(hwnd, rgn, 1);
    }
}

// ---------------------------------------------------------------------------
// Window helpers
// ---------------------------------------------------------------------------

pub unsafe fn redraw(hwnd: Hwnd) {
    let _ = windows::Win32::Graphics::Gdi::InvalidateRect(windows::Win32::Foundation::HWND(hwnd as *mut c_void), None, false);
}

pub unsafe fn apply_titlebar(hwnd: Hwnd, dark: bool) {
    let flag: i32 = if dark { 1 } else { 0 };
    let _ = DwmSetWindowAttribute(hwnd, 20, &flag as *const i32 as *const c_void, 4);
    let _ = DwmSetWindowAttribute(hwnd, 19, &flag as *const i32 as *const c_void, 4);
    let pref: i32 = 2; // DWMWCP_ROUND
    let _ = DwmSetWindowAttribute(hwnd, 33, &pref as *const i32 as *const c_void, 4);
}

pub fn mouse_xy(lparam: isize) -> (f32, f32) {
    let x = (lparam & 0xffff) as i16 as f32;
    let y = ((lparam >> 16) & 0xffff) as i16 as f32;
    (x, y)
}

pub unsafe fn cursor_xy(hwnd: Hwnd) -> (f32, f32) {
    let mut pt = PointRaw { x: 0, y: 0 };
    let _ = GetCursorPos(&mut pt);
    let _ = ScreenToClient(hwnd, &mut pt);
    (pt.x as f32, pt.y as f32)
}

pub unsafe fn capture_mouse(hwnd: Hwnd) {
    let _ = SetCapture(hwnd);
}

pub unsafe fn release_mouse() {
    let _ = ReleaseCapture();
}

pub unsafe fn track_leave(hwnd: Hwnd) {
    let mut tme = TrackMouseEventRaw { cb_size: std::mem::size_of::<TrackMouseEventRaw>() as u32, flags: 0x0000_0002, hwnd_track: hwnd, hover_time: 0 };
    let _ = TrackMouseEvent(&mut tme);
}

pub fn wheel_delta(wparam: usize) -> i32 {
    ((wparam >> 16) & 0xffff) as i16 as i32
}

pub unsafe fn ctrl_down() -> bool {
    GetKeyState(0x11) < 0
}

pub unsafe fn update_cursor(form: &Form, hwnd: Hwnd) {
    let (x, y) = cursor_xy(hwnd);
    let id: usize = if form.wants_ibeam(x, y) { 32513 } else { 32512 };
    let cur = LoadCursorW(0, id as *const u16);
    if cur != 0 {
        SetCursor(cur);
    }
}

pub unsafe fn hit_test(form: &Form, hwnd: Hwnd, lparam: isize) -> Option<isize> {
    let mut pt = PointRaw { x: (lparam & 0xffff) as i16 as i32, y: ((lparam >> 16) & 0xffff) as i16 as i32 };
    let _ = ScreenToClient(hwnd, &mut pt);
    if form.is_draggable(pt.x as f32, pt.y as f32) {
        Some(2) // HTCAPTION
    } else {
        None
    }
}

impl Default for Form {
    fn default() -> Self {
        Self::new()
    }
}
