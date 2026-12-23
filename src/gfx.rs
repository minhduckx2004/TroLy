//! Vẽ bằng Direct2D lên DirectComposition: nền trong suốt thật, khung hình theo nhịp màn hình, không tốn CPU khi đứng yên.
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::WaitForSingleObject;
use windows_numerics::{Matrix3x2, Vector2};

pub struct Gfx {
    dxgi: IDXGIDevice1,
    d2d: ID2D1Device,
    factory: IDXGIFactory2,
    comp: IDCompositionDevice,
    pub dc: ID2D1DeviceContext,
    pub dw: IDWriteFactory,
    brush: ID2D1SolidColorBrush,
}

pub struct Surface {
    chain: IDXGISwapChain1,
    ready: HANDLE, // báo khi được vẽ khung kế tiếp
    bitmap: Option<ID2D1Bitmap1>,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
}

pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

pub const fn rect(l: f32, t: f32, r: f32, b: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: l, top: t, right: r, bottom: b }
}

fn props(options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: options,
        ..Default::default()
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.ready) };
    }
}

impl Gfx {
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            // card đang giữ màn hình chính: khỏi chép hình giữa hai card, chỉ nạp một driver
            let adapter = factory.EnumAdapters1(0)?;
            let mut device = None;
            D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), 
                              D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS, None,
                              D3D11_SDK_VERSION, Some(&mut device), None, None)?;
            let dxgi: IDXGIDevice1 = device.unwrap().cast()?;
            dxgi.SetMaximumFrameLatency(1)?; // hình bám sát chuột
            let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = d2d.CreateDevice(&dxgi)?;
            let dc = d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = dc.CreateSolidColorBrush(&rgba(1.0, 1.0, 1.0, 1.0), None)?;
            Ok(Self {
                comp: DCompositionCreateDevice(&dxgi)?,
                dw: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                dxgi, d2d, factory, dc, brush,
            })
        }
    }

    /// Trả lại bộ nhớ đồ hoạ tạm (ảnh nền gốc, Launchpad vừa đóng).
    pub fn trim(&self) {
        unsafe {
            self.d2d.ClearResources(0);
            if let Ok(d) = self.dxgi.cast::<IDXGIDevice3>() {
                d.Trim();
            }
        }
    }

    pub fn surface(&self, hwnd: HWND, w: u32, h: u32) -> Result<Surface> {
        unsafe {
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32,
                ..Default::default()
            };
            let chain = self.factory.CreateSwapChainForComposition(&self.dxgi, &desc, None)?;
            let paced: IDXGISwapChain2 = chain.cast()?;
            paced.SetMaximumFrameLatency(1)?;
            let ready = paced.GetFrameLatencyWaitableObject();
            let target = self.comp.CreateTargetForHwnd(hwnd, true)?;
            let visual = self.comp.CreateVisual()?;
            visual.SetContent(&chain)?;
            target.SetRoot(&visual)?;
            self.comp.Commit()?;
            let bitmap = Some(self.target(&chain)?);
            Ok(Surface { chain, ready, bitmap, _target: target, _visual: visual })
        }
    }

    /// Đổi cỡ trên chuỗi khung đang có: mỗi cửa sổ chỉ nhận một target nên không tạo mới được.
    pub fn resize(&self, s: &mut Surface, w: u32, h: u32) -> Result<()> {
        unsafe {
            self.dc.SetTarget(None);
            s.bitmap = None;
            s.chain.ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT)?;
            s.bitmap = Some(self.target(&s.chain)?);
            Ok(())
        }
    }

    fn target(&self, chain: &IDXGISwapChain1) -> Result<ID2D1Bitmap1> {
        unsafe {
            let buffer: IDXGISurface = chain.GetBuffer(0)?;
            self.dc.CreateBitmapFromDxgiSurface(&buffer, Some(&props(D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW)))
        }
    }

    /// Vẽ một khung rồi chờ nhịp màn hình. Lỗi = mất GPU (đổi card, cập nhật driver): nơi gọi khởi động lại.
    pub fn frame(&self, s: &Surface, paint: impl FnOnce(&Self)) -> Result<()> {
        let Some(target) = &s.bitmap else { return Err(windows::Win32::Foundation::E_FAIL.into()) };
        unsafe {
            WaitForSingleObject(s.ready, 100);
            self.dc.SetTarget(target);
            self.dc.BeginDraw();
            self.dc.SetTransform(&Matrix3x2::identity());
            self.dc.Clear(Some(&rgba(0.0, 0.0, 0.0, 0.0)));
            paint(self);
            let drawn = self.dc.EndDraw(None, None);
            self.dc.SetTarget(None);
            drawn?;
            s.chain.Present(1, DXGI_PRESENT(0)).ok()
        }
    }

    pub fn color(&self, c: D2D1_COLOR_F) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&c) };
        &self.brush
    }

    pub fn round(&self, r: D2D_RECT_F, radius: f32, c: D2D1_COLOR_F) {
        let shape = D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius };
        unsafe { self.dc.FillRoundedRectangle(&shape, self.color(c)) };
    }

    pub fn outline(&self, r: D2D_RECT_F, radius: f32, width: f32, c: D2D1_COLOR_F) {
        let shape = D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius };
        unsafe { self.dc.DrawRoundedRectangle(&shape, self.color(c), width, None) };
    }

    pub fn dot(&self, x: f32, y: f32, r: f32, c: D2D1_COLOR_F) {
        let e = D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: r, radiusY: r };
        unsafe { self.dc.FillEllipse(&e, self.color(c)) };
    }

    pub fn image(&self, b: &ID2D1Bitmap1, r: D2D_RECT_F, opacity: f32) {
        unsafe { self.dc.DrawBitmap(b, Some(&r), opacity, D2D1_INTERPOLATION_MODE_MULTI_SAMPLE_LINEAR, None, None) };
    }

    /// Phần nền đã làm mờ nằm đúng dưới `r` (toạ độ cửa sổ; `origin` = góc cửa sổ trên màn hình).
    pub fn glass(&self, blurred: &ID2D1Bitmap1, screen: (f32, f32), origin: (f32, f32), r: D2D_RECT_F, radius: f32) {
        unsafe {
            let size = blurred.GetSize();
            let Ok(brush) = self.dc.CreateBitmapBrush(blurred, None, None) else { return };
            brush.SetInterpolationMode1(D2D1_INTERPOLATION_MODE_LINEAR);
            brush.SetExtendModeX(D2D1_EXTEND_MODE_CLAMP);
            brush.SetExtendModeY(D2D1_EXTEND_MODE_CLAMP);
            brush.SetTransform(&Matrix3x2 {
                m11: screen.0 / size.width, m12: 0.0, m21: 0.0, m22: screen.1 / size.height, m31: -origin.0, m32: -origin.1,
            });
            self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius }, &brush);
        }
    }

    pub fn font(&self, family: PCWSTR, size: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT) -> Result<IDWriteTextFormat> {
        unsafe {
            let f = self.dw.CreateTextFormat(family, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("vi-VN"))?;
            f.SetTextAlignment(align)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
            let sign = self.dw.CreateEllipsisTrimmingSign(&f)?;
            f.SetTrimming(&trim, &sign)?;
            Ok(f)
        }
    }

    pub fn text(&self, s: &str, f: &IDWriteTextFormat, r: D2D_RECT_F, c: D2D1_COLOR_F) {
        let wide: Vec<u16> = s.encode_utf16().collect();
        unsafe { self.dc.DrawText(&wide, f, &r, self.color(c), D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL) };
    }

    pub fn width(&self, s: &str, f: &IDWriteTextFormat) -> f32 {
        let wide: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let mut m = DWRITE_TEXT_METRICS::default();
            match self.dw.CreateTextLayout(&wide, f, 4000.0, 100.0) {
                Ok(l) if l.GetMetrics(&mut m).is_ok() => m.widthIncludingTrailingWhitespace.ceil(),
                _ => 0.0,
            }
        }
    }

    /// Ảnh BGRA (alpha nhân sẵn) lên GPU.
    pub fn upload(&self, px: &[u8], size: u32) -> Result<ID2D1Bitmap1> {
        assert_eq!(px.len(), (size * size * 4) as usize);
        let area = D2D_SIZE_U { width: size, height: size };
        unsafe { self.dc.CreateBitmap(area, Some(px.as_ptr().cast()), size * 4, &props(D2D1_BITMAP_OPTIONS_NONE)) }
    }

    /// Hình nền cắt đầy màn hình như Windows, thu nhỏ 4 lần, làm mờ và tăng màu một lần duy nhất.
    pub fn blurred_wallpaper(&self, path: &str, sw: f32, sh: f32) -> Result<ID2D1Bitmap1> {
        unsafe {
            let (w, h) = ((sw / 4.0).ceil(), (sh / 4.0).ceil());
            let size = D2D_SIZE_U { width: w as u32, height: h as u32 };
            let out = self.dc.CreateBitmap(size, None, 0, &props(D2D1_BITMAP_OPTIONS_TARGET))?;
            let source = self.load(path);
            self.dc.SetTarget(&out);
            self.dc.BeginDraw();
            self.dc.SetTransform(&Matrix3x2::identity());
            self.dc.Clear(Some(&rgba(0.16, 0.18, 0.27, 1.0)));
            if let Ok(picture) = source {
                let small = self.dc.CreateBitmap(size, None, 0, &props(D2D1_BITMAP_OPTIONS_TARGET))?;
                let p = picture.GetSize();
                let k = (w / p.width).max(h / p.height);
                let (dw, dh) = (p.width * k, p.height * k);
                self.dc.SetTarget(&small);
                self.image(&picture, rect((w - dw) / 2.0, (h - dh) / 2.0, (w + dw) / 2.0, (h + dh) / 2.0), 1.0);
                self.dc.SetTarget(&out);
                let blur = self.dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
                blur.SetInput(0, &small, true);
                blur.SetValue(D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &10f32.to_ne_bytes())?;
                blur.SetValue(D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &D2D1_BORDER_MODE_HARD.0.to_ne_bytes())?;
                let vivid = self.dc.CreateEffect(&CLSID_D2D1Saturation)?;
                vivid.SetInput(0, &blur.GetOutput()?, true);
                vivid.SetValue(D2D1_SATURATION_PROP_SATURATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &1.5f32.to_ne_bytes())?;
                self.dc.DrawImage(&vivid.GetOutput()?, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
            }
            let drawn = self.dc.EndDraw(None, None);
            self.dc.SetTarget(None);
            drawn?;
            Ok(out)
        }
    }

    fn load(&self, path: &str) -> Result<ID2D1Bitmap1> {
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let file = wic.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
            let convert = wic.CreateFormatConverter()?;
            convert.Initialize(&file.GetFrame(0)?, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0,
                               WICBitmapPaletteTypeCustom)?;
            self.dc.CreateBitmapFromWicBitmap(&convert, None)
        }
    }
}
