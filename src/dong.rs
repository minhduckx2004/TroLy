//! Chuyển động: lò xo cho kích thước, màu chạy quanh viền và quả cầu.
use crate::gfx::*;
use windows::core::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows_numerics::Vector2;

#[derive(Clone, Copy, Default)]
pub struct Lo { pub x: f32, v: f32 }

impl Lo {
    pub fn tai(x: f32) -> Self { Lo { x, v: 0.0 } }

    /// Kéo về `dich`. `nay` = 1 thì dừng êm, nhỏ hơn thì nảy nhẹ. Trả về đã đứng yên chưa.
    pub fn buoc(&mut self, dich: f32, cung: f32, nay: f32, dt: f32, sai: f32) -> bool {
        let can = 2.0 * cung.sqrt() * nay;
        let n = (dt * 240.0).ceil().max(1.0);
        for _ in 0..n as u32 {
            self.v += ((dich - self.x) * cung - self.v * can) * dt / n;
            self.x += self.v * dt / n;
        }
        let yen = (self.x - dich).abs() < sai && self.v.abs() < sai * 12.0;
        if yen { *self = Lo::tai(dich); }
        yen
    }
}

pub fn tron(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
pub fn em(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); 1.0 - (1.0 - t).powi(3) }
pub fn mo_di(c: D2D1_COLOR_F, a: f32) -> D2D1_COLOR_F { rgba(c.r, c.g, c.b, c.a * a) }

const MAU: [(f32, f32, f32); 4] = [(0.27, 0.55, 1.0), (0.62, 0.40, 1.0), (1.0, 0.42, 0.68), (1.0, 0.68, 0.36)];

pub struct Mau { vien: ID2D1LinearGradientBrush, dom: Vec<ID2D1RadialGradientBrush> }

impl Mau {
    pub fn new(g: &Gfx) -> Result<Self> {
        let nut = |p: f32, (r, gr, b): (f32, f32, f32), a: f32| D2D1_GRADIENT_STOP { position: p, color: rgba(r, gr, b, a) };
        let tap = |s: &[D2D1_GRADIENT_STOP]| unsafe {
            g.dc.CreateGradientStopCollection(s, D2D1_COLOR_SPACE_SRGB, D2D1_COLOR_SPACE_SRGB, D2D1_BUFFER_PRECISION_8BPC_UNORM, D2D1_EXTEND_MODE_CLAMP, D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED)
        };
        unsafe {
            let v = tap(&[nut(0.0, MAU[0], 1.0), nut(0.35, MAU[1], 1.0), nut(0.7, MAU[2], 1.0), nut(1.0, MAU[3], 1.0)])?;
            let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: 0.0, y: 0.0 }, endPoint: Vector2 { x: 1.0, y: 0.0 } };
            let vien = g.dc.CreateLinearGradientBrush(&p, None, &v)?;
            let mut dom = vec![];
            for m in MAU {
                let s = tap(&[nut(0.0, m, 1.0), nut(0.45, m, 0.75), nut(1.0, m, 0.0)])?;
                dom.push(g.dc.CreateRadialGradientBrush(&D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { radiusX: 1.0, radiusY: 1.0, ..Default::default() }, None, &s)?);
            }
            Ok(Mau { vien, dom })
        }
    }

    /// Viền màu xoay quanh hộp, `sang` toả ra ngoài thành quầng.
    pub fn khung(&self, g: &Gfx, r: D2D_RECT_F, bo: f32, goc: f32, net: f32, sang: f32) {
        let (cx, cy, d) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0, (r.right - r.left) / 2.0 + 20.0);
        let (s, c) = goc.sin_cos();
        unsafe {
            self.vien.SetStartPoint(Vector2 { x: cx - c * d, y: cy - s * d });
            self.vien.SetEndPoint(Vector2 { x: cx + c * d, y: cy + s * d });
            let ve = |ra: f32, day: f32, a: f32| {
                self.vien.SetOpacity(a.clamp(0.0, 1.0));
                let q = rect(r.left - ra, r.top - ra, r.right + ra, r.bottom + ra);
                g.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: q, radiusX: bo + ra, radiusY: bo + ra }, &self.vien, day, None);
            };
            if sang > 0.01 {
                for i in 0..9 { let i = i as f32; ve(i * 2.2 + 1.0, 3.4, 0.24 * sang * (1.0 - i / 9.0).powi(2)); }
            }
            ve(-0.7, 1.4, net);
        }
    }

    /// Quả cầu màu: bốn đốm trôi trong một hình tròn.
    pub fn cau(&self, g: &Gfx, x: f32, y: f32, r: f32, t: f32) {
        g.dot(x, y, r * 1.45, rgba(0.55, 0.45, 1.0, 0.13));
        g.dot(x, y, r, rgba(0.36, 0.32, 0.92, 1.0));
        for (i, b) in self.dom.iter().enumerate() {
            let a = t * (0.9 + i as f32 * 0.23) + i as f32 * 1.7;
            let c = Vector2 { x: x + a.cos() * r * 0.6, y: y + (a * 0.83 + 0.6).sin() * r * 0.6 };
            unsafe {
                b.SetCenter(c);
                b.SetRadiusX(r * 1.15);
                b.SetRadiusY(r * 1.15);
                g.dc.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: r, radiusY: r }, b);
            }
        }
        g.dot(x - r * 0.3, y - r * 0.36, r * 0.26, rgba(1.0, 1.0, 1.0, 0.42));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lo_xo_ve_dich_va_dung() {
        for (nay, tran) in [(0.72, 30.0), (1.0, 0.6)] {
            for dt in [1.0 / 200.0, 1.0 / 60.0, 1.0 / 30.0] {
                let (mut l, mut cao, mut n) = (Lo::tai(360.0), 0f32, 0);
                while !l.buoc(640.0, 260.0, nay, dt, 0.3) { cao = cao.max(l.x); n += 1; assert!(n as f32 * dt < 1.5, "không dừng"); }
                assert_eq!(l.x, 640.0);
                assert!(cao - 640.0 < tran, "nảy quá: {cao}");
            }
        }
    }
}
