use oled_core::{HardwareMetrics, HardwareMonitorSettings};
use crate::icon_masks;
use oled_platform::LiveSnapshot;
use std::collections::HashMap;
use std::time::Instant;
use windows::core::{w, Interface, Result};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Brush, ID2D1Device, ID2D1Factory, ID2D1Factory1, ID2D1PathGeometry,
    ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle, ID2D1GeometrySink,
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_BITMAP_PROPERTIES1,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_LIGHT, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1, DXGI_PRESENT,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::System::SystemInformation::GetLocalTime;

#[derive(Clone, Copy, Debug)]
struct Color {
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}

impl Color {
    const BLACK: Color = Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    const WHITE: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };

    fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
    }
    fn alpha(self, a: f32) -> Self {
        Self { a: a.clamp(0.0, 1.0), ..self }
    }
    fn blend(self, other: Color, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }
    fn from_hex(hex: &str, fallback: Color) -> Self {
        let raw = hex.trim().trim_start_matches('#');
        if raw.len() == 6 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&raw[0..2], 16),
                u8::from_str_radix(&raw[2..4], 16),
                u8::from_str_radix(&raw[4..6], 16),
            ) {
                return Color::rgb(r, g, b);
            }
        }
        fallback
    }
    fn to_d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F { r: self.r, g: self.g, b: self.b, a: self.a }
    }
    fn key(self) -> u32 {
        let r = (self.r * 255.0) as u32 & 0xff;
        let g = (self.g * 255.0) as u32 & 0xff;
        let b = (self.b * 255.0) as u32 & 0xff;
        let a = (self.a * 255.0) as u32 & 0xff;
        (r << 24) | (g << 16) | (b << 8) | a
    }
}

struct Formats {
    label: IDWriteTextFormat,
    value: IDWriteTextFormat,
    detail: IDWriteTextFormat,
    clock: IDWriteTextFormat,
    date: IDWriteTextFormat,
    uptime: IDWriteTextFormat,
}

#[derive(Clone, Copy)]
struct Star {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    radius: f32,
    base_alpha: f32,
    twinkle_speed: f32,
    phase: f32,
}

const FLOAT_TYPE_COUNT: u8 = 8;

/// A Bauhaus geometric shape drifting across the overlay plane. Objects enter
/// from a random edge, float away from where they spawned, and are replaced by
/// a brand new object (random type / colour / size) once they leave the plane.
#[derive(Clone, Copy)]
struct FloatObject {
    kind: u8,  // 0 dot, 1 ring, 2 square, 3 square frame, 4 triangle, 5 quarter circle, 6 half circle, 7 bar
    color: u8, // 0 accent, 1 yellow, 2 blue, 3 ink, 4 muted
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    radius: f32,
    angle: f32,
    spin: f32,
    alpha: f32,
    phase: f32,
    entered: bool,
}

fn rand01(state: &mut u64) -> f32 {
    *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    ((*state >> 33) as u32 as f32) / (u32::MAX as f32)
}

fn spawn_floating_object(rng: &mut u64, w: f32, h: f32, scale: f32, animate: bool) -> FloatObject {
    let kind = ((rand01(rng) * FLOAT_TYPE_COUNT as f32) as u8) % FLOAT_TYPE_COUNT;
    let color = ((rand01(rng) * 5.0) as u8) % 5;
    let min_dim = w.min(h).max(240.0);
    let size_roll = rand01(rng);
    let (radius, base_alpha) = if size_roll < 0.30 {
        (min_dim * (0.040 + rand01(rng) * 0.032), 0.13)
    } else if size_roll < 0.68 {
        (min_dim * (0.021 + rand01(rng) * 0.015), 0.20)
    } else {
        (min_dim * (0.011 + rand01(rng) * 0.008), 0.27)
    };
    let alpha = base_alpha + rand01(rng) * 0.07;
    let spin = (rand01(rng) * 2.0 - 1.0) * 0.75;
    let phase = rand01(rng) * std::f32::consts::TAU;
    let speed = (26.0 + rand01(rng) * 34.0) * scale.max(0.75);
    let x;
    let y;
    let dir;
    let entered;
    if animate {
        // Enter from just outside a random edge, heading into the plane.
        let margin = radius + 12.0 * scale;
        let edge = (rand01(rng) * 4.0) as u8 % 4;
        match edge {
            0 => {
                x = -margin;
                y = rand01(rng) * h;
                dir = (rand01(rng) - 0.5) * 1.5;
            }
            1 => {
                x = w + margin;
                y = rand01(rng) * h;
                dir = std::f32::consts::PI + (rand01(rng) - 0.5) * 1.5;
            }
            2 => {
                x = rand01(rng) * w;
                y = -margin;
                dir = std::f32::consts::FRAC_PI_2 + (rand01(rng) - 0.5) * 1.5;
            }
            _ => {
                x = rand01(rng) * w;
                y = h + margin;
                dir = -std::f32::consts::FRAC_PI_2 + (rand01(rng) - 0.5) * 1.5;
            }
        }
        entered = false;
    } else {
        // Frozen-time preview: scatter across the plane.
        x = radius + rand01(rng) * (w - radius * 2.0).max(1.0);
        y = radius + rand01(rng) * (h - radius * 2.0).max(1.0);
        dir = rand01(rng) * std::f32::consts::TAU;
        entered = true;
    }
    FloatObject {
        kind,
        color,
        x,
        y,
        vx: dir.cos() * speed,
        vy: dir.sin() * speed,
        radius,
        angle: rand01(rng) * std::f32::consts::TAU,
        spin,
        alpha,
        phase,
        entered,
    }
}

fn update_floating_objects(
    objects: &mut Vec<FloatObject>,
    rng: &mut u64,
    max: usize,
    w: f32,
    h: f32,
    scale: f32,
    dt: f32,
    animate: bool,
) {
    while objects.len() > max {
        objects.pop();
    }
    while objects.len() < max {
        let obj = spawn_floating_object(rng, w, h, scale, animate);
        objects.push(obj);
    }
    if dt <= 0.0 {
        return;
    }
    let exit_margin = 36.0 * scale.max(0.75);
    for i in 0..objects.len() {
        let o = &mut objects[i];
        o.x += o.vx * dt;
        o.y += o.vy * dt;
        o.angle += o.spin * dt;
        o.phase += dt;
        if o.x > 0.0 && o.x < w && o.y > 0.0 && o.y < h {
            o.entered = true;
        }
        let gone = o.entered
            && (o.x < -o.radius - exit_margin
                || o.x > w + o.radius + exit_margin
                || o.y < -o.radius - exit_margin
                || o.y > h + o.radius + exit_margin);
        if gone {
            objects[i] = spawn_floating_object(rng, w, h, scale, true);
        }
    }
}

#[derive(Clone, Copy)]
struct SkinStyle {
    bauhaus: bool,
    dark: bool,
    bg: Color,
    ink: Color,
    muted: Color,
    line: Color,
    accent: Color,
    yellow: Color,
    blue: Color,
}

fn color_from_rgb24(rgb: u32) -> Color {
    Color::rgb(((rgb >> 16) & 0xFF) as u8, ((rgb >> 8) & 0xFF) as u8, (rgb & 0xFF) as u8)
}

fn skin_for(settings: &HardwareMonitorSettings, _dark: bool) -> (SkinStyle, [Color; 4]) {
    if settings.skin.eq_ignore_ascii_case("neon") {
        let style = SkinStyle {
            bauhaus: false,
            dark: true,
            bg: Color::BLACK,
            ink: Color::rgb(238, 238, 238),
            muted: Color::rgb(150, 150, 150),
            line: Color::rgb(40, 40, 40),
            accent: Color::rgb(0, 229, 255),
            yellow: Color::rgb(255, 176, 0),
            blue: Color::rgb(255, 59, 212),
        };
        let palette = [
            Color::from_hex(&settings.cpu_color, Color::rgb(0, 229, 255)),
            Color::from_hex(&settings.gpu_color, Color::rgb(255, 59, 212)),
            Color::from_hex(&settings.memory_color, Color::rgb(255, 176, 0)),
            Color::from_hex(&settings.gpu_memory_color, Color::rgb(141, 255, 79)),
        ];
        (style, palette)
    } else {
        // The hardware monitor always sits on a pitch-black plane; content uses
        // the dark Bauhaus palette so light/dark app themes stay readable on it.
        let p = crate::form::palette(true);
        let bg = Color::BLACK;
        let ink = color_from_rgb24(p.ink);
        let muted = color_from_rgb24(p.muted);
        let line = color_from_rgb24(p.border);
        let accent = color_from_rgb24(p.red);
        let yellow = color_from_rgb24(p.yellow);
        let blue = color_from_rgb24(p.blue);
        let style = SkinStyle { bauhaus: true, dark: true, bg, ink, muted, line, accent, yellow, blue };
        (style, [accent, blue, yellow, ink])
    }
}
pub struct OverlayRenderer {
    swap_chain: IDXGISwapChain1,
    d2d_context: windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
    _target: windows::Win32::Graphics::Direct2D::ID2D1Bitmap1,
    factory: ID2D1Factory,
    width: f32,
    height: f32,
    scale: f32,
    formats: Formats,
    brushes: HashMap<u32, ID2D1SolidColorBrush>,
    start: Instant,
    stars: Vec<Star>,
    last_star_time: f32,
    objects: Vec<FloatObject>,
    last_object_time: f32,
    object_rng: u64,
    last_generation: u64,
    icons: [ID2D1Bitmap; 4],
}

impl OverlayRenderer {
    pub unsafe fn new(hwnd: HWND, width: u32, height: u32, hw_settings: &HardwareMonitorSettings, dark: bool) -> Result<Self> {
        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;
        D3D11CreateDevice(
            None,
            windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            windows::Win32::Foundation::HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
        let device = device.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
        let dxgi_device: IDXGIDevice = device.cast().map_err(|e| { rlog(&format!("cast dxgi: {e:?}")); e })?;
        let adapter = dxgi_device.GetAdapter().map_err(|e| { rlog(&format!("get adapter: {e:?}")); e })?;
        let factory: IDXGIFactory2 = adapter.GetParent().map_err(|e| { rlog(&format!("get parent: {e:?}")); e })?;
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            Flags: 0,
        };
        let swap_chain: IDXGISwapChain1 = factory.CreateSwapChainForHwnd(&device, hwnd, &desc, None, None).map_err(|e| { rlog(&format!("create swapchain: {e:?}")); e })?;
        let d2d_factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).map_err(|e| { rlog(&format!("d2d factory: {e:?}")); e })?;
        let d2d_device: ID2D1Device = d2d_factory.CreateDevice(&dxgi_device).map_err(|e| { rlog(&format!("d2d device: {e:?}")); e })?;
        let device_factory: ID2D1Factory = d2d_device.GetFactory().map_err(|e| { rlog(&format!("device factory: {e:?}")); e })?;
        let d2d_context = d2d_device.CreateDeviceContext(windows::Win32::Graphics::Direct2D::D2D1_DEVICE_CONTEXT_OPTIONS_NONE).map_err(|e| { rlog(&format!("d2d context: {e:?}")); e })?;
        let icon_rt: &ID2D1RenderTarget = &d2d_context;
        let keys = [&hw_settings.cpu_icon, &hw_settings.gpu_icon, &hw_settings.memory_icon, &hw_settings.gpu_memory_icon];
        let default_keys = ["lucide:cpu", "phosphor:graphics-card", "tabler:memory", "iconoir:electronics-chip"];
        let (_skin, skin_palette) = skin_for(hw_settings, dark);
        let colors = if hw_settings.skin.eq_ignore_ascii_case("neon") {
            [
                Color::from_hex(&hw_settings.cpu_color, Color::rgb(0, 229, 255)),
                Color::from_hex(&hw_settings.gpu_color, Color::rgb(255, 59, 212)),
                Color::from_hex(&hw_settings.memory_color, Color::rgb(255, 176, 0)),
                Color::from_hex(&hw_settings.gpu_memory_color, Color::rgb(141, 255, 79)),
            ]
        } else {
            skin_palette
        };
        let masks = [
            icon_masks::mask_for(keys[0]).or_else(|| icon_masks::mask_for(default_keys[0])).unwrap(),
            icon_masks::mask_for(keys[1]).or_else(|| icon_masks::mask_for(default_keys[1])).unwrap(),
            icon_masks::mask_for(keys[2]).or_else(|| icon_masks::mask_for(default_keys[2])).unwrap(),
            icon_masks::mask_for(keys[3]).or_else(|| icon_masks::mask_for(default_keys[3])).unwrap(),
        ];
        let icons = [
            create_icon_bitmap(icon_rt, masks[0], colors[0]).map_err(|e| { rlog(&format!("icon cpu bitmap: {e:?}")); e })?,
            create_icon_bitmap(icon_rt, masks[1], colors[1]).map_err(|e| { rlog(&format!("icon gpu bitmap: {e:?}")); e })?,
            create_icon_bitmap(icon_rt, masks[2], colors[2]).map_err(|e| { rlog(&format!("icon memory bitmap: {e:?}")); e })?,
            create_icon_bitmap(icon_rt, masks[3], colors[3]).map_err(|e| { rlog(&format!("icon vram bitmap: {e:?}")); e })?,
        ];        let surface: IDXGISurface = swap_chain.GetBuffer(0).map_err(|e| { rlog(&format!("getbuffer: {e:?}")); e })?;
        let mut props = D2D1_BITMAP_PROPERTIES1::default();
        props.pixelFormat = D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: windows::Win32::Graphics::Direct2D::Common::D2D1_ALPHA_MODE_PREMULTIPLIED,
        };
        props.dpiX = 96.0;
        props.dpiY = 96.0;
        props.bitmapOptions = D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW;
        let target = d2d_context.CreateBitmapFromDxgiSurface(&surface, Some(&props)).map_err(|e| { rlog(&format!("create bitmap: {e:?}")); e })?;
        d2d_context.SetTarget(&target);
        d2d_context.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        d2d_context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
        let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).map_err(|e| { rlog(&format!("dwrite: {e:?}")); e })?;
        let scale = (width.min(height) as f32 / 900.0).clamp(0.72, 2.2);
        let formats = Formats::new(&dwrite, scale).map_err(|e| { rlog(&format!("formats: {e:?}")); e })?;
        let mut renderer = Self {
            swap_chain,
            d2d_context,
            _target: target,
            factory: device_factory,
            width: width as f32,
            height: height as f32,
            scale,
            formats,
            brushes: HashMap::new(),
            start: Instant::now(),
            stars: Vec::new(),
            last_star_time: 0.0,
            objects: Vec::new(),
            last_object_time: 0.0,
            object_rng: 0x9E37_79B9_7F4A_7C15u64 ^ ((width as u64) << 20) ^ (height as u64),
            last_generation: u64::MAX,
            icons,
        };
        renderer.init_stars();
        Ok(renderer)
    }

    pub fn render(&mut self, snapshot: &LiveSnapshot, settings: &HardwareMonitorSettings, dark: bool) -> Result<()> {
        // With motion frozen the scene is static: skip redrawing until new data arrives.
        if !settings.motion_enabled && self.last_generation == snapshot.generation {
            return Ok(());
        }
        let time = if settings.motion_enabled { self.start.elapsed().as_secs_f32() } else { 0.0 };
        // Bauhaus floating object population: at most `max_floating_objects` (default 12).
        // Objects enter from outside the plane; once one leaves, a new object spawns.
        let max_objects = settings.max_floating_objects.min(32) as usize;
        if settings.show_stars {
            let animate = settings.motion_enabled;
            let dt = if animate { (time - self.last_object_time).clamp(0.001, 0.25) } else { 0.0 };
            if animate {
                self.last_object_time = time;
            }
            update_floating_objects(
                &mut self.objects,
                &mut self.object_rng,
                max_objects,
                self.width,
                self.height,
                self.scale,
                dt,
                animate,
            );
        } else {
            self.objects.clear();
        }
        let (skin, palette) = skin_for(settings, dark);
        let mut brushes = std::mem::take(&mut self.brushes);
        let rt: &ID2D1RenderTarget = &self.d2d_context;
        unsafe {
            rt.BeginDraw();
            rt.Clear(Some(&skin.bg.to_d2d()));
            draw_scene(
                rt,
                &self.factory,
                &self.formats,
                &mut brushes,
                &self.width,
                &self.height,
                self.scale,
                time,
                settings,
                snapshot,
                &mut self.stars,
                &mut self.last_star_time,
                &self.objects,
                &self.icons,
                &skin,
                &palette,
            );
            self.d2d_context.EndDraw(None, None)?;
            let _ = self.swap_chain.Present(1, DXGI_PRESENT(0));
            self.last_generation = snapshot.generation;
        }
        self.brushes = brushes;
        Ok(())
    }

    fn init_stars(&mut self) {
        let area = self.width * self.height;
        let count = ((area / (18000.0 * self.scale * self.scale)) as usize).clamp(32, 140);
        let margin = 12.0 * self.scale;
        let gap = 5.0 * self.scale;
        let mut state = 1977u64 ^ ((self.width as u64) << 16) ^ (self.height as u64);
        let mut next = || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((state >> 33) as f32) / (u32::MAX as f32)
        };
        for _ in 0..count {
            for _attempt in 0..800 {
                let radius = (0.55 + next() * 0.85) * self.scale;
                let x = margin + next() * (self.width - 2.0 * margin).max(1.0);
                let y = margin + next() * (self.height - 2.0 * margin).max(1.0);
                let ok = self.stars.iter().all(|s: &Star| {
                    let dx = x - s.x;
                    let dy = y - s.y;
                    let min = radius + s.radius + gap;
                    dx * dx + dy * dy >= min * min
                });
                if ok {
                    let angle = next() * std::f32::consts::TAU;
                    let speed = (2.2 + next() * 3.8) * self.scale;
                    self.stars.push(Star {
                        x,
                        y,
                        vx: angle.cos() * speed,
                        vy: angle.sin() * speed,
                        radius,
                        base_alpha: 17.0 + next() * 33.0,
                        twinkle_speed: 0.45 + next() * 1.3,
                        phase: next() * std::f32::consts::TAU,
                    });
                    break;
                }
            }
        }
    }
}

impl Formats {
    unsafe fn new(dwrite: &IDWriteFactory, scale: f32) -> Result<Self> {
        Ok(Self {
            label: make_format(dwrite, 10.0 * scale, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
            value: make_format(dwrite, 27.0 * scale, DWRITE_FONT_WEIGHT_LIGHT)?,
            detail: make_format(dwrite, 8.4 * scale, DWRITE_FONT_WEIGHT_NORMAL)?,
            clock: make_format(dwrite, 18.5 * scale, DWRITE_FONT_WEIGHT_LIGHT)?,
            date: make_format(dwrite, 7.6 * scale, DWRITE_FONT_WEIGHT_NORMAL)?,
            uptime: make_format(dwrite, 8.0 * scale, DWRITE_FONT_WEIGHT_NORMAL)?,
        })
    }
}

unsafe fn make_format(dwrite: &IDWriteFactory, size: f32, weight: DWRITE_FONT_WEIGHT) -> Result<IDWriteTextFormat> {
    let fmt = dwrite.CreateTextFormat(
        w!("Segoe UI"),
        None,
        weight,
        DWRITE_FONT_STYLE_NORMAL,
        DWRITE_FONT_STRETCH_NORMAL,
        size,
        w!("en-us"),
    )?;
    fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
    fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
    Ok(fmt)
}

type BrushCache = HashMap<u32, ID2D1SolidColorBrush>;

unsafe fn brush(rt: &ID2D1RenderTarget, cache: &mut BrushCache, color: Color) -> ID2D1SolidColorBrush {
    let key = color.key();
    if let Some(existing) = cache.get(&key) {
        return existing.clone();
    }
    let created = rt.CreateSolidColorBrush(&color.to_d2d(), None)
        .unwrap_or_else(|_| panic!("solid brush creation failed"));
    cache.insert(key, created.clone());
    created
}

fn rlog(message: &str) {
    use std::io::Write;
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from("."));
    let dir = base.join("OledSaver").join("logs");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("rust-app.log")) {
        let _ = writeln!(file, "{message}");
    }
}
fn polar(cx: f32, cy: f32, r: f32, angle_deg: f32) -> D2D_POINT_2F {
    let rad = (angle_deg - 90.0).to_radians();
    D2D_POINT_2F { x: cx + r * rad.cos(), y: cy + r * rad.sin() }
}

unsafe fn fill_ellipse(_factory: &ID2D1Factory, rt: &ID2D1RenderTarget, cache: &mut BrushCache, color: Color, cx: f32, cy: f32, rx: f32, ry: f32) {
    let b = brush(rt, cache, color);
    let ellipse = D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: rx, radiusY: ry };
    rt.FillEllipse(&ellipse, &b);
}

unsafe fn draw_line(_factory: &ID2D1Factory, rt: &ID2D1RenderTarget, cache: &mut BrushCache, color: Color, x1: f32, y1: f32, x2: f32, y2: f32, width: f32) {
    let b = brush(rt, cache, color);
    let _ = rt.DrawLine(
        D2D_POINT_2F { x: x1, y: y1 },
        D2D_POINT_2F { x: x2, y: y2 },
        &b,
        width,
        None::<&ID2D1StrokeStyle>,
    );
}

unsafe fn draw_arc(factory: &ID2D1Factory, rt: &ID2D1RenderTarget, cache: &mut BrushCache, color: Color, cx: f32, cy: f32, r: f32, start_deg: f32, sweep_deg: f32, width: f32) {
    if r <= 0.5 || sweep_deg.abs() < 0.1 {
        return;
    }
    let Ok(geometry) = factory.CreatePathGeometry() else { return; };
    let Ok(sink): Result<ID2D1GeometrySink> = geometry.Open() else { return; };
    sink.BeginFigure(polar(cx, cy, r, start_deg), D2D1_FIGURE_BEGIN_HOLLOW);
    let arc = D2D1_ARC_SEGMENT {
        point: polar(cx, cy, r, start_deg + sweep_deg),
        size: windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_F { width: r, height: r },
        rotationAngle: 0.0,
        sweepDirection: if sweep_deg >= 0.0 { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
        arcSize: if sweep_deg.abs() > 180.0 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
    };
    sink.AddArc(&arc);
    sink.EndFigure(D2D1_FIGURE_END_OPEN);
    let _ = sink.Close();
    let b = brush(rt, cache, color);
    let _ = rt.DrawGeometry(&geometry, &b, width, None::<&ID2D1StrokeStyle>);
}

unsafe fn draw_geometry_stroke(_factory: &ID2D1Factory, rt: &ID2D1RenderTarget, cache: &mut BrushCache, color: Color, geometry: &ID2D1PathGeometry, width: f32) {
    let b = brush(rt, cache, color);
    let _ = rt.DrawGeometry(geometry, &b, width, None::<&ID2D1StrokeStyle>);
}

unsafe fn draw_geometry_fill(_factory: &ID2D1Factory, rt: &ID2D1RenderTarget, cache: &mut BrushCache, color: Color, geometry: &ID2D1PathGeometry) {
    let b = brush(rt, cache, color);
    let _ = rt.FillGeometry(geometry, &b, None::<&ID2D1Brush>);
}

fn text_utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

unsafe fn draw_text_centered(
    rt: &ID2D1RenderTarget,
    _factory: &ID2D1Factory,
    cache: &mut BrushCache,
    format: &IDWriteTextFormat,
    text: &str,
    cx: f32,
    cy: f32,
    max_width: f32,
    max_height: f32,
    color: Color,
) {
    let wide = text_utf16(text);
    let rect = D2D_RECT_F {
        left: cx - max_width / 2.0,
        top: cy - max_height / 2.0,
        right: cx + max_width / 2.0,
        bottom: cy + max_height / 2.0,
    };
    let b = brush(rt, cache, color);
    let _ = rt.DrawText(&wide, format, &rect, &b, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
}

fn build_polyline(factory: &ID2D1Factory, points: &[D2D_POINT_2F], closed: bool, filled: bool) -> Option<ID2D1PathGeometry> {
    if points.len() < 2 {
        return None;
    }
    unsafe {
        let geometry = factory.CreatePathGeometry().ok()?;
        let sink = geometry.Open().ok()?;
        sink.BeginFigure(points[0], if filled { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
        for point in &points[1..] {
            sink.AddLine(*point);
        }
        sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
        let _ = sink.Close();
        Some(geometry)
    }
}

#[derive(Default)]
struct MetricsView {
    cpu: f32,
    gpu: Option<f32>,
    memory: f32,
    gpu_mem: Option<f32>,
}

fn metrics_of(snapshot: &LiveSnapshot) -> MetricsView {
    MetricsView {
        cpu: snapshot.metrics.cpu_load_percent.clamp(0.0, 100.0),
        gpu: snapshot.metrics.gpu_load_percent.map(|v| v.clamp(0.0, 100.0)),
        memory: snapshot.metrics.memory_load_percent.clamp(0.0, 100.0),
        gpu_mem: snapshot.metrics.gpu_memory_used_gb,
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_scene(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    formats: &Formats,
    brushes: &mut BrushCache,
    width: &f32,
    height: &f32,
    scale: f32,
    time: f32,
    settings: &HardwareMonitorSettings,
    snapshot: &LiveSnapshot,
    stars: &mut Vec<Star>,
    last_star_time: &mut f32,
    objects: &[FloatObject],
    icons: &[ID2D1Bitmap; 4],
    skin: &SkinStyle,
    palette: &[Color; 4],
) {
    let w = *width;
    let h = *height;
    let cx = w / 2.0;
    let cy = h / 2.0;
    let radius = w.min(h) * 0.385;
    if skin.bauhaus {
        draw_bauhaus_backdrop(rt, factory, brushes, w, h, cx, cy, radius, scale, time, settings, skin, objects);
    } else {
        draw_stars(rt, factory, brushes, width, height, time, scale, settings, stars, last_star_time);
        if settings.show_background_grid {
            draw_rays(rt, factory, brushes, w, h, cx, cy, radius, time, scale, palette[0], palette[1]);
        }
    }
    let ring_rotation = if settings.motion_enabled { time * 2.0 } else { 0.0 };
    draw_ring(rt, factory, formats, brushes, cx, cy, radius, scale, time, ring_rotation, settings, snapshot, palette, icons, skin);
    draw_game_hud(rt, factory, formats, brushes, w, h, cx, cy, radius, scale, time, snapshot, skin);
}

unsafe fn fill_triangle(
    factory: &ID2D1Factory,
    rt: &ID2D1RenderTarget,
    cache: &mut BrushCache,
    color: Color,
    a: D2D_POINT_2F,
    b: D2D_POINT_2F,
    c: D2D_POINT_2F,
) {
    let Ok(geometry) = factory.CreatePathGeometry() else { return; };
    let Ok(sink) = geometry.Open() else { return; };
    sink.BeginFigure(a, D2D1_FIGURE_BEGIN_FILLED);
    sink.AddLine(b);
    sink.AddLine(c);
    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
    let _ = sink.Close();
    draw_geometry_fill(factory, rt, cache, color, &geometry);
}

#[allow(clippy::too_many_arguments)]
unsafe fn fill_quad(
    factory: &ID2D1Factory,
    rt: &ID2D1RenderTarget,
    cache: &mut BrushCache,
    color: Color,
    pts: [D2D_POINT_2F; 4],
) {
    let Ok(geometry) = factory.CreatePathGeometry() else { return; };
    let Ok(sink) = geometry.Open() else { return; };
    sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_FILLED);
    sink.AddLine(pts[1]);
    sink.AddLine(pts[2]);
    sink.AddLine(pts[3]);
    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
    let _ = sink.Close();
    draw_geometry_fill(factory, rt, cache, color, &geometry);
}

fn rotate_point(cx: f32, cy: f32, dx: f32, dy: f32, angle: f32) -> D2D_POINT_2F {
    let (s, c) = angle.sin_cos();
    D2D_POINT_2F { x: cx + dx * c - dy * s, y: cy + dx * s + dy * c }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_bauhaus_backdrop(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    brushes: &mut BrushCache,
    w: f32,
    h: f32,
    cx: f32,
    _cy: f32,
    radius: f32,
    scale: f32,
    time: f32,
    settings: &HardwareMonitorSettings,
    skin: &SkinStyle,
    objects: &[FloatObject],
) {
    let dim = if skin.dark { 0.55 } else { 0.42 };
    // Diagonal-scrolling 45-degree grid: translating both axes by the same
    // offset moves the whole grid down-right at 45 degrees so no grid line
    // stays parked on the same pixels (burn-in protection).
    if settings.show_background_grid {
        let step = 72.0 * scale;
        let shift = (time * 11.0 * scale).rem_euclid(step);
        let line = brush(rt, brushes, skin.line.alpha(dim * 0.78));
        let mut x = shift - step;
        while x < w + step {
            let _ = rt.DrawLine(D2D_POINT_2F { x, y: 0.0 }, D2D_POINT_2F { x, y: h }, &line, (1.1 * scale).max(1.0), None::<&ID2D1StrokeStyle>);
            x += step;
        }
        let mut y = shift - step;
        while y < h + step {
            let _ = rt.DrawLine(D2D_POINT_2F { x: 0.0, y }, D2D_POINT_2F { x: w, y }, &line, (1.1 * scale).max(1.0), None::<&ID2D1StrokeStyle>);
            y += step;
        }
        // Small moving intersection markers reinforce the diagonal motion.
        let dot_r = 1.8 * scale;
        let mut gx = shift;
        while gx < w + step {
            let mut gy = shift;
            while gy < h + step {
                if gx >= 0.0 && gx <= w && gy >= 0.0 && gy <= h {
                    fill_ellipse(factory, rt, brushes, skin.muted.alpha(dim * 0.5), gx, gy, dot_r, dot_r);
                }
                gy += step * 2.0;
            }
            gx += step * 2.0;
        }
    }

    // Slowly rotating quarter-circle stripe fan in the top-left corner.
    let fan_r = (radius * 0.62).min(w * 0.36).min(h * 0.30);
    let rings = 7;
    let fan_start = (time * 6.0).rem_euclid(360.0);
    for k in 1..=rings {
        let r = fan_r * (k as f32 + 0.12 * (time * 0.9 + k as f32 * 0.5).sin()) / rings as f32;
        draw_arc(factory, rt, brushes, skin.accent.alpha(dim * 0.72), 0.0, 0.0, r, fan_start, 90.0, (4.2 * scale).max(2.0));
    }

    // Floating Bauhaus objects drifting across the plane (count capped by
    // settings.max_floating_objects; each exiting object is replaced by a new one).
    draw_floating_objects(rt, factory, brushes, w, h, scale, skin, objects);

    // Dot grid with a travelling wave near the top centre.
    let dot_r = 4.2 * scale;
    let cols = 9;
    let rows = 4;
    let grid_x = cx - (cols as f32 * 22.0 * scale) * 0.5 + (time * 0.32).sin() * 8.0 * scale;
    let grid_y = (h * 0.045).max(18.0 * scale) + (time * 0.25).cos() * 5.0 * scale;
    for r in 0..rows {
        for c in 0..cols {
            let wave = time * 1.2 + c as f32 * 0.42 - r as f32 * 0.35;
            let px = grid_x + c as f32 * 22.0 * scale + wave.sin() * 3.4 * scale;
            let py = grid_y + r as f32 * 22.0 * scale + wave.cos() * 3.4 * scale;
            let rr = dot_r * (0.8 + 0.25 * (time * 1.6 + (c + r) as f32 * 0.6).sin());
            fill_ellipse(factory, rt, brushes, skin.ink.alpha(dim * 0.62), px, py, rr, rr);
        }
    }
}
unsafe fn fill_polygon(
    factory: &ID2D1Factory,
    rt: &ID2D1RenderTarget,
    cache: &mut BrushCache,
    color: Color,
    pts: &[D2D_POINT_2F],
) {
    if pts.len() < 3 {
        return;
    }
    let Ok(geometry) = factory.CreatePathGeometry() else { return; };
    let Ok(sink) = geometry.Open() else { return; };
    sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_FILLED);
    for p in &pts[1..] {
        sink.AddLine(*p);
    }
    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
    let _ = sink.Close();
    draw_geometry_fill(factory, rt, cache, color, &geometry);
}

/// Draws the current population of floating Bauhaus shapes. Each object fades
/// in/out near the plane edges so arriving and departing shapes never pop.
unsafe fn draw_floating_objects(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    brushes: &mut BrushCache,
    w: f32,
    h: f32,
    scale: f32,
    skin: &SkinStyle,
    objects: &[FloatObject],
) {
    let colors = [skin.accent, skin.yellow, skin.blue, skin.ink, skin.muted];
    let stroke_min = (2.0 * scale).max(1.5);
    for obj in objects {
        let r = obj.radius;
        if r <= 0.0 {
            continue;
        }
        if obj.x < -r || obj.x > w + r || obj.y < -r || obj.y > h + r {
            continue;
        }
        let edge = obj.x.min(w - obj.x).min(obj.y).min(h - obj.y);
        let fade = (edge / (r * 1.4 + 26.0 * scale)).clamp(0.0, 1.0);
        if fade <= 0.01 {
            continue;
        }
        let pulse = 0.88 + 0.12 * (obj.phase * 1.15 + r * 0.03).sin();
        let a = (obj.alpha * fade * pulse * (if skin.dark { 1.0 } else { 0.92 })).clamp(0.0, 0.6);
        let c = colors[(obj.color as usize).min(colors.len() - 1)].alpha(a);
        let ang = obj.angle;
        match obj.kind % FLOAT_TYPE_COUNT {
            0 => {
                // Filled dot.
                fill_ellipse(factory, rt, brushes, c, obj.x, obj.y, r * 0.52, r * 0.52);
            }
            1 => {
                // Ring.
                let b = brush(rt, brushes, c);
                let _ = rt.DrawEllipse(
                    &D2D1_ELLIPSE { point: D2D_POINT_2F { x: obj.x, y: obj.y }, radiusX: r * 0.78, radiusY: r * 0.78 },
                    &b,
                    (r * 0.24).max(stroke_min),
                    None::<&ID2D1StrokeStyle>,
                );
            }
            2 => {
                // Filled rotated square.
                let hs = r * 0.72;
                fill_quad(
                    factory,
                    rt,
                    brushes,
                    c,
                    [
                        rotate_point(obj.x, obj.y, -hs, -hs, ang),
                        rotate_point(obj.x, obj.y, hs, -hs, ang),
                        rotate_point(obj.x, obj.y, hs, hs, ang),
                        rotate_point(obj.x, obj.y, -hs, hs, ang),
                    ],
                );
            }
            3 => {
                // Rotated square frame.
                let hs = r * 0.74;
                let p = [
                    rotate_point(obj.x, obj.y, -hs, -hs, ang),
                    rotate_point(obj.x, obj.y, hs, -hs, ang),
                    rotate_point(obj.x, obj.y, hs, hs, ang),
                    rotate_point(obj.x, obj.y, -hs, hs, ang),
                ];
                let b = brush(rt, brushes, c);
                let sw = (r * 0.16).max(stroke_min);
                for k in 0..4 {
                    let _ = rt.DrawLine(p[k], p[(k + 1) % 4], &b, sw, None::<&ID2D1StrokeStyle>);
                }
            }
            4 => {
                // Triangle.
                fill_triangle(
                    factory,
                    rt,
                    brushes,
                    c,
                    rotate_point(obj.x, obj.y, 0.0, -r * 0.92, ang),
                    rotate_point(obj.x, obj.y, r * 0.84, r * 0.72, ang),
                    rotate_point(obj.x, obj.y, -r * 0.84, r * 0.72, ang),
                );
            }
            5 => {
                // Quarter-circle fan.
                let mut pts = Vec::with_capacity(10);
                pts.push(D2D_POINT_2F { x: obj.x, y: obj.y });
                for k in 0..=8 {
                    let a2 = ang + k as f32 / 8.0 * std::f32::consts::FRAC_PI_2;
                    pts.push(D2D_POINT_2F { x: obj.x + a2.cos() * r, y: obj.y + a2.sin() * r });
                }
                fill_polygon(factory, rt, brushes, c, &pts);
            }
            6 => {
                // Half-circle dome.
                let mut pts = Vec::with_capacity(15);
                for k in 0..=14 {
                    let a2 = ang + k as f32 / 14.0 * std::f32::consts::PI;
                    pts.push(D2D_POINT_2F { x: obj.x + a2.cos() * r, y: obj.y + a2.sin() * r });
                }
                fill_polygon(factory, rt, brushes, c, &pts);
            }
            _ => {
                // Capsule-like bar.
                let hl = r * 1.12;
                let ht = r * 0.24;
                fill_quad(
                    factory,
                    rt,
                    brushes,
                    c,
                    [
                        rotate_point(obj.x, obj.y, -hl, -ht, ang),
                        rotate_point(obj.x, obj.y, hl, -ht, ang),
                        rotate_point(obj.x, obj.y, hl, ht, ang),
                        rotate_point(obj.x, obj.y, -hl, ht, ang),
                    ],
                );
            }
        }
    }
}

unsafe fn draw_stars(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    brushes: &mut BrushCache,
    width: &f32,
    height: &f32,
    time: f32,
    scale: f32,
    settings: &HardwareMonitorSettings,
    stars: &mut Vec<Star>,
    last_star_time: &mut f32,
) {
    if !settings.show_stars {
        return;
    }
    if settings.motion_enabled {
        let dt = (time - *last_star_time).clamp(0.001, 0.25);
        *last_star_time = time;
        update_stars(stars, *width, *height, dt, time, scale);
    }
    for star in stars.iter() {
        let tw = 0.5 + 0.5 * (time * star.twinkle_speed + star.phase).sin();
        let alpha = (star.base_alpha * (0.18 + 0.82 * tw * tw)).clamp(4.0, 54.0) / 255.0;
        let c = Color::WHITE.alpha(alpha);
        if star.radius > 1.05 * scale {
            fill_ellipse(factory, rt, brushes, c.alpha(alpha * 0.16), star.x, star.y, star.radius * 2.4, star.radius * 2.4);
        }
        fill_ellipse(factory, rt, brushes, c, star.x, star.y, star.radius, star.radius);
    }
}

fn update_stars(stars: &mut [Star], width: f32, height: f32, dt: f32, time: f32, scale: f32) {
    let margin = 12.0 * scale;
    for (i, star) in stars.iter_mut().enumerate() {
        let turn = (time * 0.19 + star.phase * 3.1 + i as f32 * 1.7).sin() * 0.11;
        let (s, c) = (turn * dt).sin_cos();
        let vx = star.vx * c - star.vy * s;
        let vy = star.vx * s + star.vy * c;
        star.vx = vx;
        star.vy = vy;
        star.x += vx * dt;
        star.y += vy * dt;
        let lo = margin + star.radius;
        if star.x < lo { star.x = lo; star.vx = star.vx.abs(); }
        if star.x > width - lo { star.x = width - lo; star.vx = -star.vx.abs(); }
        if star.y < lo { star.y = lo; star.vy = star.vy.abs(); }
        if star.y > height - lo { star.y = height - lo; star.vy = -star.vy.abs(); }
    }
    let gap = 5.0 * scale;
    for _ in 0..2 {
        for i in 0..stars.len() {
            for j in (i + 1)..stars.len() {
                let dx = stars[j].x - stars[i].x;
                let dy = stars[j].y - stars[i].y;
                let min = stars[i].radius + stars[j].radius + gap;
                let dist2 = dx * dx + dy * dy;
                if dist2 < min * min {
                    let dist = dist2.sqrt().max(0.01);
                    let nx = dx / dist;
                    let ny = dy / dist;
                    let push = (min - dist) * 0.5;
                    stars[i].x -= nx * push;
                    stars[i].y -= ny * push;
                    stars[j].x += nx * push;
                    stars[j].y += ny * push;
                    let rvx = stars[j].vx - stars[i].vx;
                    let rvy = stars[j].vy - stars[i].vy;
                    let vn = rvx * nx + rvy * ny;
                    if vn < 0.0 {
                        let impulse = -vn * 0.5;
                        stars[i].vx -= nx * impulse;
                        stars[i].vy -= ny * impulse;
                        stars[j].vx += nx * impulse;
                        stars[j].vy += ny * impulse;
                    }
                }
            }
        }
    }
}

unsafe fn draw_rays(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    brushes: &mut BrushCache,
    w: f32,
    h: f32,
    cx: f32,
    cy: f32,
    radius: f32,
    time: f32,
    scale: f32,
    color_a: Color,
    color_b: Color,
) {
    let origin_y = cy + radius * 0.03;
    if origin_y >= h - 10.0 {
        return;
    }
    let ray_count = 20;
    for k in 0..=ray_count {
        let fraction = k as f32 / ray_count as f32;
        let sway = (time * 0.12 + k as f32 * 0.55).sin() * w * 0.012;
        let bottom_x = (fraction - 0.5) * w * 2.6 + w / 2.0 + sway;
        let top_x = cx + (fraction - 0.5) * w * 0.22 + sway * 0.25;
        let color = if k % 2 == 0 { color_a } else { color_b };
        let pulse = 0.7 + 0.3 * (time * 0.55 + k as f32 * 0.85).sin();
        let alpha = ((18.0 + 8.0 * pulse) * pulse).clamp(4.0, 34.0) / 255.0;
        draw_line(factory, rt, brushes, color.alpha(alpha), top_x, origin_y, bottom_x, h, (0.9 * scale).max(0.8));
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_ring(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    formats: &Formats,
    brushes: &mut BrushCache,
    cx: f32,
    cy: f32,
    radius: f32,
    scale: f32,
    time: f32,
    ring_rotation: f32,
    _settings: &HardwareMonitorSettings,
    snapshot: &LiveSnapshot,
    palette: &[Color; 4],
    icons: &[ID2D1Bitmap; 4],
    skin: &SkinStyle,
) {
    // Base ring.
    let (base_color, base_width) = if skin.bauhaus {
        (skin.line.alpha(0.95), 3.0 * scale)
    } else {
        (Color::rgb(32, 32, 32), 1.3 * scale)
    };
    let base = brush(rt, brushes, base_color);
    let _ = rt.DrawEllipse(
        &D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: radius, radiusY: radius },
        &base,
        base_width,
        None::<&ID2D1StrokeStyle>,
    );
    // Rotating tick ring.
    for i in 0..90 {
        let angle = i as f32 * 4.0 + ring_rotation + time * 1.2;
        let norm = angle.rem_euclid(360.0);
        let section = ((norm / 90.0) as usize).min(3);
        let major = i % 3 == 0;
        let r_in = radius - (17.0 + if major { 4.0 } else { 0.0 }) * scale;
        let r_out = radius - 11.0 * scale;
        let p1 = polar(cx, cy, r_in, angle);
        let p2 = polar(cx, cy, r_out, angle);
        let alpha = if major { 100.0 } else { 48.0 } / 255.0;
        let tick_color = if skin.bauhaus { skin.ink.alpha(if major { 0.78 } else { 0.34 }) } else { palette[section].alpha(alpha) };
        draw_line(factory, rt, brushes, tick_color, p1.x, p1.y, p2.x, p2.y, if major { 1.3 * scale } else { 0.9 * scale }.max(0.7));
    }

    let m = metrics_of(snapshot);
    let history = &snapshot.history;
    let gpu_mem_max = {
        let max_seen = history
            .iter()
            .filter_map(|s| s.gpu_memory_used_gb)
            .fold(0.0f32, f32::max);
        (max_seen * 1.25 * 2.0).ceil() / 2.0
    }
    .max(0.5);
    let gpu_mem_latest = m.gpu_mem.unwrap_or(0.0);
    let activities = [
        (m.cpu / 100.0).clamp(0.0, 1.0),
        (m.gpu.unwrap_or(0.0) / 100.0).clamp(0.0, 1.0),
        (m.memory / 100.0).clamp(0.0, 1.0),
        (gpu_mem_latest / gpu_mem_max).clamp(0.0, 1.0),
    ];

    for section in 0..4 {
        let start = section as f32 * 90.0 + ring_rotation;
        draw_section_arc(rt, factory, brushes, cx, cy, radius, start, activities[section], palette[section], scale, skin);
        draw_section_chart(rt, factory, brushes, cx, cy, radius, start, section, palette[section], scale, time, history, &m, gpu_mem_max);
    }

    let labels = ["CPU LOAD", "GPU LOAD", "MEMORY", "GPU MEMORY"];
    let values = [
        format!("{:.0}%", m.cpu),
        match m.gpu { Some(v) => format!("{:.0}%", v), None => "--".into() },
        format!("{:.0}%", m.memory),
        match m.gpu_mem { Some(v) => format!("{:.1} GB", v), None => "--".into() },
    ];
    let details = [
        format_range(history.iter().filter_map(|s| Some(s.cpu_load_percent as f64)), "%", 0),
        format_range(history.iter().filter_map(|s| s.gpu_load_percent.map(|v| v as f64)), "%", 0),
        if history.is_empty() {
            "physical memory".to_string()
        } else {
            format!("{:.1} / {:.1} GB", snapshot.metrics.memory_used_gb, snapshot.metrics.memory_total_gb)
        },
        format_range(history.iter().filter_map(|s| s.gpu_memory_used_gb.map(|v| v as f64)), " GB", 1),
    ];
    let temp_texts = [
        format!("TEMP {}", format_temperature(snapshot.metrics.cpu_temperature_c)),
        format!("TEMP {}", format_temperature(snapshot.metrics.gpu_temperature_c)),
        String::new(),
        String::new(),
    ];
    for section in 0..4 {
        let start = section as f32 * 90.0 + ring_rotation;
        let mid = start + 45.0;
        let anchor = polar(cx, cy, radius * 0.32, mid);
        let (label_color, value_color, detail_color) = if skin.bauhaus {
            (skin.ink.alpha(0.94), palette[section].alpha(0.98), skin.muted.alpha(0.94))
        } else {
            (
                palette[section].blend(Color::WHITE, 0.2).alpha(0.93),
                palette[section].blend(Color::rgb(238, 238, 238), 0.68),
                palette[section].blend(Color::rgb(160, 160, 160), 0.45).alpha(0.82),
            )
        };
        let label_h = 15.0 * scale;
        let value_h = 34.0 * scale;
        let detail_h = 12.0 * scale;
        let temp_h = 13.0 * scale;
        let has_temp = section < 2;
        let gap = 2.0 * scale;
        let total = label_h
            + gap
            + value_h
            + detail_h
            + if has_temp { 2.0 * scale + temp_h } else { 0.0 };
        let top = anchor.y - total / 2.0;
        draw_text_centered(rt, factory, brushes, &formats.label, labels[section], anchor.x, top + label_h / 2.0, radius * 0.5, label_h, label_color);
        draw_text_centered(rt, factory, brushes, &formats.value, &values[section], anchor.x, top + label_h + gap + value_h / 2.0, radius * 0.5, value_h, value_color);
        draw_text_centered(rt, factory, brushes, &formats.detail, &details[section], anchor.x, top + label_h + gap + value_h + detail_h / 2.0, radius * 0.55, detail_h, detail_color);
        if has_temp {
            let temp_y = top + label_h + gap + value_h + detail_h + 2.0 * scale + temp_h / 2.0;
            draw_text_centered(rt, factory, brushes, &formats.label, &temp_texts[section], anchor.x, temp_y, radius * 0.5, temp_h, value_color);
        }
        draw_icon_badge(rt, factory, brushes, cx, cy, radius, start, section, palette[section], scale, time, &icons[section], skin);
    }
    draw_core(rt, factory, formats, brushes, cx, cy, radius, scale, time, palette, skin);
}

unsafe fn draw_section_arc(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    brushes: &mut BrushCache,
    cx: f32,
    cy: f32,
    radius: f32,
    start: f32,
    activity: f32,
    color: Color,
    scale: f32,
    skin: &SkinStyle,
) {
    let chart_start = start + 6.0;
    let span = 78.0;
    if skin.bauhaus {
        draw_arc(factory, rt, brushes, skin.line.alpha(0.95), cx, cy, radius, chart_start, span, 4.0 * scale);
        let progress = activity.clamp(0.0, 1.0) * span;
        if progress > 0.4 {
            draw_arc(factory, rt, brushes, color.alpha(0.96), cx, cy, radius, chart_start, progress, 10.0 * scale);
        }
        return;
    }
    draw_arc(factory, rt, brushes, color.alpha(0.19), cx, cy, radius, chart_start, span, 6.0 * scale);
    let progress = activity.clamp(0.0, 1.0) * span;
    if progress > 0.4 {
        draw_arc(factory, rt, brushes, color.alpha(0.14), cx, cy, radius, chart_start, progress, 13.0 * scale);
        draw_arc(factory, rt, brushes, color.alpha(0.30), cx, cy, radius, chart_start, progress, 7.5 * scale);
        draw_arc(factory, rt, brushes, color.blend(Color::WHITE, 0.28).alpha(0.96), cx, cy, radius, chart_start, progress, 2.1 * scale);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_section_chart(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    brushes: &mut BrushCache,
    cx: f32,
    cy: f32,
    radius: f32,
    start: f32,
    index: usize,
    color: Color,
    scale: f32,
    time: f32,
    history: &[HardwareMetrics],
    _metrics: &MetricsView,
    gpu_mem_max: f32,
) {
    let chart_start = start + 6.5;
    let chart_span = 77.0;
    let chart_end = chart_start + chart_span;
    let r_base = radius * 0.56;
    let height = radius * 0.28;
    let depth = radius * 0.065;
    let inner_floor = r_base - depth;
    let outer_max = r_base + height;

    // Wireframe arcs.
    for i in 0..=4 {
        let r = r_base + height * i as f32 / 4.0;
        let alpha = (22.0 + if i == 0 { 18.0 } else { 0.0 }) / 255.0;
        draw_arc(factory, rt, brushes, color.alpha(alpha), cx, cy, r, chart_start, chart_span, (if i == 0 { 1.3 } else { 0.9 }) * scale);
    }
    draw_arc(factory, rt, brushes, color.alpha(0.086), cx, cy, inner_floor, chart_start, chart_span, 0.9 * scale);
    draw_arc(factory, rt, brushes, color.alpha(0.086), cx, cy, r_base - depth * 0.5, chart_start, chart_span, 0.9 * scale);

    // Sliding spokes.
    let dir = if index % 2 == 0 { 1.0 } else { -1.0 };
    let spoke_count = 9.0;
    let step = chart_span / spoke_count;
    let offset = (time * 3.2 * dir).rem_euclid(step);
    for k in 0..=9 {
        let angle = chart_start + k as f32 * step + offset - step;
        if angle >= chart_start && angle <= chart_end {
            let p1 = polar(cx, cy, inner_floor, angle);
            let p2 = polar(cx, cy, outer_max, angle);
            draw_line(factory, rt, brushes, color.alpha(0.094), p1.x, p1.y, p2.x, p2.y, 0.85 * scale);
        }
    }

    let (series, max): (Vec<Option<f32>>, f32) = match index {
        0 => (history.iter().map(|s| Some(s.cpu_load_percent)).collect(), 100.0),
        1 => (history.iter().map(|s| s.gpu_load_percent).collect(), 100.0),
        2 => (history.iter().map(|s| Some(s.memory_load_percent)).collect(), 100.0),
        _ => (history.iter().map(|s| s.gpu_memory_used_gb).collect(), gpu_mem_max),
    };
    if series.is_empty() {
        return;
    }
    let total = series.len();
    let capacity = total.max(2);
    let step_angle = chart_span / (capacity - 1) as f32;
    let angle_at = |i: usize| chart_end - (total - 1 - i) as f32 * step_angle;
    let front_r = |i: usize| r_base + height * (series[i].unwrap_or(0.0).clamp(0.0, max) / max);

    let mut idx = 0usize;
    while idx < total {
        while idx < total && series[idx].is_none() { idx += 1; }
        let run_start = idx;
        while idx < total && series[idx].is_some() { idx += 1; }
        if run_start >= idx { continue; }
        let run_end = idx - 1;

        if run_end > run_start {
            let mut fill_points = Vec::with_capacity((run_end - run_start + 1) * 2);
            for i in run_start..=run_end {
                fill_points.push(polar(cx, cy, front_r(i), angle_at(i)));
            }
            for i in (run_start..=run_end).rev() {
                fill_points.push(polar(cx, cy, r_base, angle_at(i)));
            }
            if let Some(fill) = build_polyline(factory, &fill_points, true, true) {
                draw_geometry_fill(factory, rt, brushes, color.alpha(0.10), &fill);
            }
        }
        // Back extruded profile.
        let back_points: Vec<D2D_POINT_2F> = (run_start..=run_end)
            .map(|i| polar(cx, cy, (front_r(i) - depth).max(1.0), angle_at(i)))
            .collect();
        if let Some(back) = build_polyline(factory, &back_points, false, false) {
            draw_geometry_stroke(factory, rt, brushes, color.alpha(0.37), &back, 1.1 * scale);
        }
        // Depth connectors.
        for i in (run_start..=run_end).step_by(5) {
            let p1 = polar(cx, cy, (front_r(i) - depth).max(1.0), angle_at(i));
            let p2 = polar(cx, cy, front_r(i), angle_at(i));
            draw_line(factory, rt, brushes, color.alpha(0.20), p1.x, p1.y, p2.x, p2.y, 0.9 * scale);
        }
        // Front neon profile.
        let front_points: Vec<D2D_POINT_2F> = (run_start..=run_end)
            .map(|i| polar(cx, cy, front_r(i), angle_at(i)))
            .collect();
        if let Some(front) = build_polyline(factory, &front_points, false, false) {
            draw_geometry_stroke(factory, rt, brushes, color.alpha(0.14), &front, 8.0 * scale);
            draw_geometry_stroke(factory, rt, brushes, color.alpha(0.35), &front, 4.2 * scale);
            draw_geometry_stroke(factory, rt, brushes, color.blend(Color::WHITE, 0.35).alpha(0.98), &front, 1.7 * scale);
        }
    }

    let last = total - 1;
    if series[last].is_some() {
        let p = polar(cx, cy, front_r(last), angle_at(last));
        let pulse = 0.5 + 0.5 * (time * 3.0 + index as f32).sin();
        fill_ellipse(factory, rt, brushes, color.alpha((0.28 - 0.18 * pulse) * 1.0), p.x, p.y, (6.0 + 4.0 * pulse) * scale, (6.0 + 4.0 * pulse) * scale);
        fill_ellipse(factory, rt, brushes, color.blend(Color::WHITE, 0.25), p.x, p.y, 3.2 * scale, 3.2 * scale);
    }
}

unsafe fn draw_icon_badge(
    rt: &ID2D1RenderTarget,
    _factory: &ID2D1Factory,
    brushes: &mut BrushCache,
    cx: f32,
    cy: f32,
    radius: f32,
    start: f32,
    index: usize,
    color: Color,
    scale: f32,
    time: f32,
    icon: &ID2D1Bitmap,
    skin: &SkinStyle,
) {
    let center = polar(cx, cy, radius, start);
    let r = 29.0 * scale;
    if skin.bauhaus {
        // Circular Bauhaus badge with a thick section-colour ring.
        fill_ellipse(_factory, rt, brushes, skin.bg.alpha(0.98), center.x, center.y, r, r);
        let border = brush(rt, brushes, color.alpha(0.98));
        let _ = rt.DrawEllipse(
            &D2D1_ELLIPSE { point: center, radiusX: r, radiusY: r },
            &border,
            3.2 * scale,
            None::<&ID2D1StrokeStyle>,
        );
    } else {
        fill_ellipse(_factory, rt, brushes, color.alpha(0.18), center.x, center.y, r, r);
        fill_ellipse(_factory, rt, brushes, Color::BLACK, center.x, center.y, r, r);
        let border = brush(rt, brushes, color.blend(Color::WHITE, 0.15).alpha(0.93));
        let _ = rt.DrawEllipse(
            &D2D1_ELLIPSE { point: center, radiusX: r, radiusY: r },
            &border,
            2.2 * scale,
            None::<&ID2D1StrokeStyle>,
        );
        let dir = if index % 2 == 0 { 1.0 } else { -1.0 };
        draw_arc(_factory, rt, brushes, color.alpha(0.50), center.x, center.y, r * 0.78, dir * time * (46.0 + index as f32 * 11.0), dir * 96.0, 1.3 * scale);
    }
    let icon_size = r * if skin.bauhaus { 1.1 } else { 1.16 };
    let dest = D2D_RECT_F {
        left: center.x - icon_size / 2.0,
        top: center.y - icon_size / 2.0,
        right: center.x + icon_size / 2.0,
        bottom: center.y + icon_size / 2.0,
    };
    let _ = rt.DrawBitmap(icon, Some(&dest), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
}
unsafe fn draw_core(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    formats: &Formats,
    brushes: &mut BrushCache,
    cx: f32,
    cy: f32,
    radius: f32,
    scale: f32,
    time: f32,
    palette: &[Color; 4],
    skin: &SkinStyle,
) {
    let core_r = radius * 0.155;
    if skin.bauhaus {
        fill_ellipse(factory, rt, brushes, skin.bg.alpha(0.98), cx, cy, core_r, core_r);
        let border = brush(rt, brushes, skin.ink.alpha(0.96));
        let _ = rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: core_r, radiusY: core_r }, &border, 3.0 * scale, None::<&ID2D1StrokeStyle>);
        // Solid red/yellow/blue quarter-arc markers slowly orbiting the clock.
        let rot = time * 9.0;
        draw_arc(factory, rt, brushes, skin.accent.alpha(0.98), cx, cy, core_r + 11.0 * scale, 200.0 + rot, 52.0, 4.5 * scale);
        draw_arc(factory, rt, brushes, skin.yellow.alpha(0.98), cx, cy, core_r + 11.0 * scale, 260.0 + rot, 52.0, 4.5 * scale);
        draw_arc(factory, rt, brushes, skin.blue.alpha(0.98), cx, cy, core_r + 11.0 * scale, 320.0 + rot, 52.0, 4.5 * scale);
    } else {
        fill_ellipse(factory, rt, brushes, Color::rgb(2, 2, 2), cx, cy, core_r, core_r);
        let border = brush(rt, brushes, Color::rgb(40, 40, 40));
        let _ = rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: core_r, radiusY: core_r }, &border, 1.4 * scale, None::<&ID2D1StrokeStyle>);
        for i in 0..2 {
            let color = palette[if i == 0 { 0 } else { 1 }];
            let dir = if i == 0 { 1.0 } else { -1.0 };
            let arc_r = core_r + (5.0 + i as f32 * 4.0) * scale;
            draw_arc(factory, rt, brushes, color.alpha(0.74), cx, cy, arc_r, dir * time * (70.0 + i as f32 * 25.0) + i as f32 * 140.0, dir * 74.0, 1.7 * scale);
        }
    }
    let local = GetLocalTime();
    const WEEKDAYS: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
    const MONTHS: [&str; 12] = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
    let wd = WEEKDAYS[(local.wDayOfWeek as usize).min(6)];
    let mo = MONTHS[(local.wMonth as usize).saturating_sub(1).min(11)];
    let date = format!("{}, {:02} {} {}", wd, local.wDay, mo, local.wYear);
    let clock = format!("{:02}:{:02}:{:02}", local.wHour, local.wMinute, local.wSecond);
    let uptime = format!("UP {}", format_uptime(uptime_ms()));
    let stack_h = 12.0 + 34.0 + 11.0 + 2.0;
    let top = cy - stack_h / 2.0;
    let (date_c, clock_c, up_c) = if skin.bauhaus {
        (skin.muted.alpha(0.95), skin.ink.alpha(0.98), skin.muted.alpha(0.95))
    } else {
        (Color::rgb(100, 100, 100), Color::rgb(232, 232, 232), Color::rgb(100, 100, 100))
    };
    draw_text_centered(rt, factory, brushes, &formats.date, &date, cx, top + 6.0, core_r * 2.0, 12.0, date_c);
    draw_text_centered(rt, factory, brushes, &formats.clock, &clock, cx, top + 12.0 + 17.0, core_r * 2.2, 34.0, clock_c);
    draw_text_centered(rt, factory, brushes, &formats.uptime, &uptime, cx, top + 12.0 + 34.0 + 2.0 + 5.5, core_r * 2.0, 11.0, up_c);
}

/// Circular FPS badge (same size and orbit radius as the OBS badge) that
/// circles the ring, always diametrically opposite the OBS badge.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_game_hud(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    formats: &Formats,
    brushes: &mut BrushCache,
    _width: f32,
    _height: f32,
    cx: f32,
    cy: f32,
    radius: f32,
    scale: f32,
    time: f32,
    snapshot: &LiveSnapshot,
    skin: &SkinStyle,
) {
    let fps = &snapshot.fps;
    // The FPS badge only appears while a game is active in the foreground.
    if snapshot.game.active {
        // The OBS badge starts at 150 degrees; the FPS badge stays 180 degrees
        // ahead on the same orbit radius and angular speed so the two badges
        // never collide.
        let orbit_deg = if time > 0.0 { 330.0 + time * 9.0 } else { 330.0 };
        let a = orbit_deg.to_radians();
        let orbit_r = radius + 54.0 * scale;
        let px = cx + a.sin() * orbit_r;
        let py = cy - a.cos() * orbit_r;
        let r = 26.0 * scale;

        // Shadow + dark disc (same diameter as the OBS badge).
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: D2D_POINT_2F { x: px + 1.5 * scale, y: py + 3.5 * scale }, radiusX: r, radiusY: r },
            &brush(rt, brushes, Color::BLACK.alpha(0.55)),
        );
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: D2D_POINT_2F { x: px, y: py }, radiusX: r, radiusY: r },
            &brush(rt, brushes, Color::rgb(22, 24, 29).alpha(0.97)),
        );
        let (ring, label_c, value_c) = if fps.available {
            (skin.blue.blend(Color::WHITE, 0.24).alpha(0.95), skin.muted.alpha(0.95), skin.ink.alpha(0.98))
        } else {
            (skin.muted.alpha(0.85), skin.muted.alpha(0.9), skin.muted.alpha(0.9))
        };
        rt.DrawEllipse(
            &D2D1_ELLIPSE { point: D2D_POINT_2F { x: px, y: py }, radiusX: r + 2.5 * scale, radiusY: r + 2.5 * scale },
            &brush(rt, brushes, ring),
            (3.0 * scale).max(1.8),
            None::<&ID2D1StrokeStyle>,
        );
        draw_text_centered(rt, factory, brushes, &formats.label, "FPS", px, py - 9.5 * scale, r * 1.6, 16.0 * scale, label_c);
        let value = if fps.available { format!("{:.0}", fps.average_fps) } else { "--".to_string() };
        draw_text_centered(rt, factory, brushes, &formats.clock, &value, px, py + 6.0 * scale, r * 1.7, 26.0 * scale, value_c);
    }

    // OBS badge orbiting the ring (visible only while OBS Studio is open).
    draw_obs_widget(rt, factory, brushes, cx, cy, radius, scale, time, snapshot);
}

/// OBS Studio logo badge that circles around the main ring while OBS is open.
/// The highlight ring around the badge encodes the recording state:
/// red = recording, yellow = paused, gray = not recording.
unsafe fn draw_obs_widget(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    brushes: &mut BrushCache,
    cx: f32,
    cy: f32,
    radius: f32,
    scale: f32,
    time: f32,
    snapshot: &LiveSnapshot,
) {
    let obs = &snapshot.obs;
    if !obs.running {
        return;
    }
    let (state_color, recording) = if obs.recording && !obs.paused {
        (Color::rgb(235, 70, 78), true)
    } else if obs.recording && obs.paused {
        (Color::rgb(245, 183, 22), false)
    } else {
        (Color::rgb(139, 147, 161), false)
    };

    // Orbit clockwise around the ring, starting lower-left; the badge stays
    // upright while its centre travels around the ring.
    let orbit_deg = if time > 0.0 { 150.0 + time * 9.0 } else { 150.0 };
    let a = orbit_deg.to_radians();
    let orbit_r = radius + 54.0 * scale;
    let px = cx + a.sin() * orbit_r;
    let py = cy - a.cos() * orbit_r;
    let r = 26.0 * scale;

    // Soft drop shadow + dark disc.
    rt.FillEllipse(
        &D2D1_ELLIPSE { point: D2D_POINT_2F { x: px + 1.5 * scale, y: py + 3.5 * scale }, radiusX: r, radiusY: r },
        &brush(rt, brushes, Color::BLACK.alpha(0.55)),
    );
    rt.FillEllipse(
        &D2D1_ELLIPSE { point: D2D_POINT_2F { x: px, y: py }, radiusX: r, radiusY: r },
        &brush(rt, brushes, Color::rgb(22, 24, 29).alpha(0.97)),
    );

    // Highlight ring around the badge: colour = state, red pulses while recording.
    let pulse = if recording { 0.72 + 0.28 * (time * 4.2).sin() } else { 1.0 };
    if recording {
        rt.DrawEllipse(
            &D2D1_ELLIPSE { point: D2D_POINT_2F { x: px, y: py }, radiusX: r + 7.0 * scale, radiusY: r + 7.0 * scale },
            &brush(rt, brushes, state_color.alpha(0.30 * pulse)),
            (5.0 * scale).max(2.0),
            None::<&ID2D1StrokeStyle>,
        );
    }
    rt.DrawEllipse(
        &D2D1_ELLIPSE { point: D2D_POINT_2F { x: px, y: py }, radiusX: r + 2.5 * scale, radiusY: r + 2.5 * scale },
        &brush(rt, brushes, state_color.alpha(0.95)),
        (3.2 * scale).max(1.8),
        None::<&ID2D1StrokeStyle>,
    );

    // OBS Studio-style pinwheel logo: three curved blades around the centre.
    let logo = Color::rgb(244, 246, 248).alpha(0.97);
    let outer = r * 0.70;
    let inner = r * 0.36;
    for k in 0..3 {
        let base = k as f32 * 120.0 + 8.0;
        let mut pts: Vec<D2D_POINT_2F> = Vec::with_capacity(26);
        // Outer sweep (wide head of the blade).
        for step in 0..=12 {
            let ang = base + step as f32 / 12.0 * 92.0;
            pts.push(polar(px, py, outer, ang));
        }
        // Rounded tip then inner sweep tapering back toward the centre.
        for step in 0..=10 {
            let t = step as f32 / 10.0;
            let ang = base + 92.0 - t * 74.0;
            let rr = outer * (1.0 - t).powf(1.6) * 0.94 + inner * 0.55 * t;
            pts.push(polar(px, py, rr, ang));
        }
        fill_polygon(factory, rt, brushes, logo, &pts);
    }
    // Small dark hub punch keeps the pinwheel reads as the OBS mark.
    rt.FillEllipse(
        &D2D1_ELLIPSE { point: D2D_POINT_2F { x: px, y: py }, radiusX: r * 0.13, radiusY: r * 0.13 },
        &brush(rt, brushes, Color::rgb(22, 24, 29).alpha(0.95)),
    );
}

fn format_temperature(value: Option<f32>) -> String {
    match value {
        Some(temp) => format!("{temp:.0}°C"),
        None => "--".to_string(),
    }
}

fn format_range<I: Iterator<Item = f64>>(values: I, unit: &str, decimals: usize) -> String {
    let values: Vec<f64> = values.collect();
    if values.is_empty() {
        return "avg -- · max --".to_string();
    }
    let avg = values.iter().sum::<f64>() / values.len() as f64;
    let max = values.iter().copied().fold(f64::MIN, f64::max);
    if decimals == 0 {
        format!("avg {:.0}{} · max {:.0}{}", avg, unit, max, unit)
    } else {
        format!("avg {:.1}{} · max {:.1}{}", avg, unit, max, unit)
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn GetTickCount64() -> u64;
}

fn uptime_ms() -> u64 {
    unsafe { GetTickCount64() }
}

fn format_uptime(ms: u64) -> String {
    let secs = ms / 1000;
    let days = secs / 86400;
    let hours = (secs % 86400) / 3600;
    let mins = (secs % 3600) / 60;
    if days >= 1 {
        format!("{}d {}h", days, hours)
    } else if hours >= 1 {
        format!("{}h {}m", hours, mins)
    } else {
        format!("{}m", mins)
    }
}
unsafe fn create_icon_bitmap(rt: &ID2D1RenderTarget, mask: &[u8], color: Color) -> Result<ID2D1Bitmap> {
    let mut pixels = mask.to_vec();
    for chunk in pixels.chunks_exact_mut(4) {
        // Input mask is premultiplied white (B=G=R=A).
        chunk[0] = (chunk[0] as f32 * color.b).min(255.0) as u8;
        chunk[1] = (chunk[1] as f32 * color.g).min(255.0) as u8;
        chunk[2] = (chunk[2] as f32 * color.r).min(255.0) as u8;
    }
    let props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: windows::Win32::Graphics::Direct2D::Common::D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    rt.CreateBitmap(
        D2D_SIZE_U { width: 64, height: 64 },
        Some(pixels.as_ptr() as *const std::ffi::c_void),
        64 * 4,
        &props,
    )
}
