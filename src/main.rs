//! Trợ lý chat nằm giữa màn hình nền. Lệnh quen thuộc xử lý ngay trên máy; câu hỏi thì nhờ Claude Code đã đăng nhập sẵn.
#![cfg_attr(not(test), windows_subsystem = "windows")]
mod dong;
mod gfx;
mod he;
mod nhac;
mod o_go;
mod tep;
mod y_dinh;

use dong::{em, mo_di, tron, Lo, Mau};
use gfx::*;
use o_go::OGo;
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Instant;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_numerics::Vector2;
use y_dinh::{hieu, Viec};

const WM_XONG: u32 = WM_APP + 1; // luồng phụ có kết quả
const WM_TRUOC: u32 = WM_APP + 2; // cửa sổ đang dùng vừa đổi
const WM_PHIM: u32 = WM_APP + 3; // vừa nhận hoặc mất bàn phím
const WM_MOI: u32 = WM_APP + 4; // cuộc trò chuyện mới
const T_NHIP: usize = 1;
const T_NEN: usize = 2;
const T_LAI: usize = 3;
const T_NHAC: usize = 4;
const RONG: f32 = 640.0;
const CAO_TOI_DA: f32 = 540.0;
const LE: f32 = 20.0;
const O: f32 = 52.0; // chiều cao ô gõ
const NUT: f32 = 32.0;
const THU: (f32, f32) = (340.0, 52.0); // cỡ khi thu gọn
const VIEN: f32 = 34.0; // chỗ quanh hộp cho quầng sáng
const DONG: f32 = 50.0; // chiều cao một dòng kết quả tìm file, kể cả khe
const CHU_X: f32 = 50.0; // chữ trong ô gõ bắt đầu sau quả cầu

struct Tin { nguoi: bool, chu: String, luc: Instant, tep: Vec<tep::Tep>, phu: Vec<String> }

impl Tin {
    fn cao_tep(&self) -> f32 { if self.tep.is_empty() { 0.0 } else { self.tep.len() as f32 * DONG + 8.0 } }
}

enum Xong { UngDung(Vec<(String, String)>), Claude(u32, std::result::Result<he::TraLoi, String>),
    Tep { luot: u32, q: String, tom_tat: bool, ds: Vec<tep::Tep> },
    TomTat { luot: u32, duong: PathBuf, chu: String, dai: bool, kq: std::result::Result<he::TraLoi, String> },
}

struct Do_ { g: Gfx, mat: Surface, mau: Mau, kinh: Option<ID2D1Bitmap1>, chu: IDWriteTextFormat, nho: IDWriteTextFormat, dam: IDWriteTextFormat, phu: IDWriteTextFormat }

struct TroLy {
    h: HWND, k: f32, man: (i32, i32),
    rong: Lo, cao: Lo, t: Lo, re: Lo, cuon: Lo, // cỡ hộp, mức bung 0..1, chuột rê, cuộn
    dich_cao: f32, cuon_den: f32, cuon_max: f32,
    mo: bool, dong: bool, bat_dau: Instant, truoc: Instant, dh: f32, nut_luc: Instant, song: bool,
    ve: Option<Do_>, toi: bool, ban: bool,
    go: OGo, tin: Vec<Tin>, nut: Vec<(String, Viec)>, vung: Vec<(D2D_RECT_F, Option<(String, Viec)>)>, // vùng bấm được; None là nút gửi
    tai: Option<(String, String)>, nhac: Vec<nhac::Nhac>, // tài liệu đang hỏi (tên, chữ); việc cần nhắc
    tro: Option<usize>, bao: Option<String>,
    nghi: Option<u32>, luot: u32, focus: bool, noi: bool, keo: bool, cu: HWND,
    apps: Vec<(String, String)>, gui: Sender<Xong>, nhan: Receiver<Xong>,
}

thread_local!(static T: RefCell<Option<TroLy>> = const { RefCell::new(None) });

fn voi<R>(f: impl FnOnce(&mut TroLy) -> R) -> Option<R> {
    T.with(|t| t.try_borrow_mut().ok()?.as_mut().map(f))
}

fn nhat_ky(s: &str) {
    use std::io::Write;
    let Ok(e) = std::env::current_exe() else { return };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(e.with_file_name("troly.log")) { let _ = writeln!(f, "{s}"); }
}

/// Chạy ở luồng phụ có COM rồi báo kết quả về cửa sổ.
fn chay_ngam(h: HWND, gui: &Sender<Xong>, f: impl FnOnce() -> Xong + Send + 'static) {
    let (gui, h) = (gui.clone(), h.0 as isize);
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let _ = gui.send(f());
        let _ = PostMessageW(Some(HWND(h as _)), WM_XONG, WPARAM(0), LPARAM(0));
        CoUninitialize();
    });
}

/// Số giây người dùng chưa chạm chuột phím.
fn nghi_tay() -> f32 {
    let mut l = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { if !GetLastInputInfo(&mut l).as_bool() { return 0.0 } windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(l.dwTime) as f32 / 1000.0 }
}

const LOI_MOI: [&str; 5] = ["Bạn cần làm gì?", "Thử: vào facebook", "Thử: tìm file báo cáo", "Thử: nhắc tôi 8 giờ tối", "Kéo file vào để tóm tắt"];

fn goi_y() -> Vec<(String, Viec)> {
    [("Facebook", "https://www.facebook.com/"), ("YouTube", "https://www.youtube.com/"), ("Gmail", "https://mail.google.com/")].iter()
        .map(|(t, u)| (t.to_string(), Viec::Web(u.to_string())))
        .chain([("Tải xuống".to_string(), Viec::Mo("shell:Downloads".into())), ("Cài đặt".to_string(), Viec::Mo("ms-settings:".into()))]).collect()
}

impl TroLy {
    fn co() -> (f32, f32) { (RONG + 2.0 * VIEN, CAO_TOI_DA + 2.0 * VIEN) }

    /// Góc trái trên của hộp trong cửa sổ. Cửa sổ đứng yên một cỡ, chỉ hộp bên trong co giãn, nên không giật.
    fn goc(&self) -> (f32, f32) { let (w, h) = Self::co(); ((w - self.rong.x) / 2.0, (h - self.cao.x) / 2.0) }

    fn vung_o(&self) -> D2D_RECT_F {
        let y = if self.tin.is_empty() { 56.0 } else { self.cao.x - LE - NUT - 10.0 - O };
        rect(LE, y, self.rong.x - LE, y + O)
    }

    fn khung_chu(&self, d: &Do_, s: &str, rong: f32) -> Option<IDWriteTextLayout> {
        let w: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let l = d.g.dw.CreateTextLayout(&w, &d.chu, rong, 100_000.0).ok()?;
            let _ = l.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            let _ = l.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
            let _ = l.SetTrimming(&DWRITE_TRIMMING::default(), None);
            let _ = l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, 22.0, 17.0);
            Some(l)
        }
    }

    fn cao_chu(l: &IDWriteTextLayout) -> (f32, f32) {
        let mut m = DWRITE_TEXT_METRICS::default();
        let _ = unsafe { l.GetMetrics(&mut m) };
        (m.width.ceil(), m.height.ceil())
    }

    /// Chiều cao cần cho cả cuộc nói chuyện.
    fn cao_tin(&self) -> f32 {
        let Some(d) = &self.ve else { return 0.0 };
        let mut y = 0.0;
        for t in &self.tin {
            let (rong, dem) = if t.nguoi { (RONG - 2.0 * LE - 120.0, 16.0) } else { (RONG - 2.0 * LE - 8.0, 0.0) };
            if let Some(l) = self.khung_chu(d, &t.chu, rong) { y += Self::cao_chu(&l).1 + dem + 14.0; }
            y += t.cao_tep();
        }
        y + if self.nghi.is_some() { 28.0 } else { 0.0 }
    }

    /// Tính cỡ hộp cần tới rồi để lò xo kéo dần.
    fn dat(&mut self) {
        let tin = self.cao_tin();
        self.dich_cao = if self.tin.is_empty() { 56.0 + O + 12.0 + NUT + LE } else { (LE + tin + 6.0 + O + 10.0 + NUT + LE).min(CAO_TOI_DA) };
        self.cuon_max = (tin - (self.dich_cao - (LE + 6.0 + O + 10.0 + NUT + LE))).max(0.0);
        self.cuon_den = self.cuon_max;
        self.bat();
    }

    fn dat_cua_so(&mut self) {
        let (w, h) = Self::co();
        let (w, h) = ((w * self.k).round() as i32, (h * self.k).round() as i32);
        let _ = unsafe { SetWindowPos(self.h, None, (self.man.0 - w) / 2, (self.man.1 as f32 * 0.47) as i32 - h / 2, w, h, SWP_NOACTIVATE | SWP_NOZORDER) };
        self.dat();
    }

    fn dich(&self) -> (f32, f32) { if self.mo { (RONG, self.dich_cao) } else { THU } }

    /// Bắt đầu chuyển động; phần cửa sổ ngoài hộp để chuột lọt xuống dưới.
    fn bat(&mut self) {
        if !self.dong { self.truoc = Instant::now(); }
        self.dong = true;
        self.ban = true;
        let (w, h) = self.dich();
        self.cat(w.max(self.rong.x), h.max(self.cao.x), 30.0);
    }

    fn cat(&self, w: f32, h: f32, le: f32) {
        let (cw, ch) = Self::co();
        let (w, h) = ((w + 2.0 * le).min(cw), (h + 2.0 * le).min(ch));
        let q = |v: f32| (v * self.k).round() as i32;
        unsafe { SetWindowRgn(self.h, Some(CreateRectRgn(q((cw - w) / 2.0), q((ch - h) / 2.0), q((cw + w) / 2.0), q((ch + h) / 2.0))), false) };
    }

    fn buoc(&mut self) {
        let nay = Instant::now();
        let dt = nay.duration_since(self.truoc).as_secs_f32().min(1.0 / 24.0);
        self.truoc = nay;
        self.dh += dt * if self.nghi.is_some() { 3.2 } else { 1.0 };
        let (w, h) = self.dich();
        let re = (self.re_vao() && !self.mo) as u8 as f32;
        let (cung, em) = if self.mo { (250.0, 0.74) } else { (330.0, 1.0) };
        let yen = [
            self.rong.buoc(w + re * 10.0, cung, em, dt, 0.3),
            self.cao.buoc(h + re * 2.0, cung, em, dt, 0.3),
            self.t.buoc(self.mo as u8 as f32, cung, 1.0, dt, 0.004),
            self.re.buoc(re, 300.0, 1.0, dt, 0.01),
            self.cuon.buoc(self.cuon_den, 320.0, 1.0, dt, 0.3),
            self.tin.last().is_none_or(|t| t.luc.elapsed().as_secs_f32() > 0.4),
            self.nut_luc.elapsed().as_secs_f32() > 0.6,
        ];
        let xong = yen.iter().all(|x| *x);
        if self.dong && xong { self.cat(w, h, if self.mo { 24.0 } else { 14.0 }); }
        self.dong = !xong;
    }

    fn re_vao(&self) -> bool { self.tro.is_some() }

    fn dung_ve(&mut self) -> Result<()> {
        let g = Gfx::new()?;
        let (w, h) = Self::co();
        let mat = g.surface(self.h, (w * self.k).round() as u32, (h * self.k).round() as u32)?;
        let mau = Mau::new(&g)?;
        let kinh = g.blurred_wallpaper(&he::hinh_nen(), self.man.0 as f32, self.man.1 as f32).ok();
        g.trim();
        let f = w!("Segoe UI Variable Text");
        let chu = g.font(f, 15.5, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING)?;
        let nho = g.font(f, 13.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER)?;
        let dam = g.font(w!("Segoe UI Variable Display"), 17.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING)?;
        let phu = g.font(f, 12.5, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING)?;
        self.ve = Some(Do_ { g, mat, mau, kinh, chu, nho, dam, phu });
        Ok(())
    }

    fn cac_nut(&self) -> Vec<(String, Viec)> {
        if self.nut.is_empty() && self.tin.is_empty() { goi_y() } else { self.nut.clone() }
    }

    fn ve_khung(&mut self) {
        self.ban = false;
        let Some(d) = &self.ve else { self.dong = false; return };
        let (k, w, h, t) = (self.k, self.rong.x, self.cao.x, self.t.x.clamp(0.0, 1.0));
        let (gx, gy) = self.goc();
        let o = self.vung_o();
        let nut = self.cac_nut();
        let luc = self.bat_dau.elapsed().as_secs_f32();
        let mut goc = RECT::default();
        let _ = unsafe { GetWindowRect(self.h, &mut goc) };
        let (muc, mo, nen, o_nen) = if self.toi {
            (rgba(1.0, 1.0, 1.0, 0.95), rgba(1.0, 1.0, 1.0, 0.60), rgba(0.09, 0.10, 0.14, 0.62), rgba(1.0, 1.0, 1.0, 0.10))
        } else {
            (rgba(0.08, 0.09, 0.12, 0.96), rgba(0.08, 0.09, 0.12, 0.62), rgba(1.0, 1.0, 1.0, 0.66), rgba(1.0, 1.0, 1.0, 0.72))
        };
        let xanh = rgba(0.16, 0.46, 0.96, 1.0);
        let (thu, bung) = ((1.0 - t * 2.4).max(0.0), em((t - 0.25) / 0.7)); // độ rõ của hai mặt: thu gọn, đã bung
        let (mut vung, mut vung_tep) = (Vec::new(), Vec::new());
        let tro = self.tro.and_then(|i| self.vung.get(i.checked_sub(1)?)).and_then(|v| v.1.as_ref()).map(|v| v.1.clone());
        let goi = match &self.tai { Some((ten, _)) => format!("Hỏi tiếp về {ten}"), None if self.tin.is_empty() => "Nhắn việc cần làm, ví dụ: vào facebook".into(), None => "Nhắn tiếp…".into() };
        let kq = d.g.frame(&d.mat, |g| unsafe {
            let bo = tron(THU.1 / 2.0, 24.0, t).min(h / 2.0);
            if let Some(b) = &d.kinh { // toạ độ kính tính theo điểm ảnh thật
                g.glass(b, (self.man.0 as f32, self.man.1 as f32), (goc.left as f32, goc.top as f32), rect(gx * k, gy * k, (gx + w) * k, (gy + h) * k), bo * k);
            }
            g.dc.SetTransform(&windows_numerics::Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: gx * k, m32: gy * k });
            let hop = rect(0.0, 0.0, w, h);
            g.round(hop, bo, nen);
            if self.re.x > 0.01 { g.round(hop, bo, rgba(1.0, 1.0, 1.0, 0.06 * self.re.x)); }
            let nghi = self.nghi.is_some() as u8 as f32;
            let tho = 0.5 + 0.5 * (self.dh * 1.6).sin();
            d.mau.khung(g, hop, bo, self.dh * 0.9, tron(0.42 + 0.3 * self.re.x, 0.9, t), 0.28 + 0.12 * tho + 0.35 * self.re.x * (1.0 - t) + 0.32 * t + 0.4 * nghi);
            g.dc.PushAxisAlignedClip(&hop, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

            if thu > 0.0 {
                let khung = |dy: f32| rect(52.0, dy, w - 74.0, h + dy);
                let (chu, a, dy) = match (&self.bao, self.nghi) {
                    (_, Some(_)) => ("Đang nghĩ…", 1.0, 0.0),
                    (Some(b), _) => (b.as_str(), 1.0, 0.0),
                    _ => {
                        let p = self.dh % 4.5;
                        let (vao, ra) = if self.song { (em(p / 0.45), em((p - 4.1) / 0.4)) } else { (1.0, 0.0) };
                        (LOI_MOI[(self.dh / 4.5) as usize % LOI_MOI.len()], vao * (1.0 - ra), (1.0 - vao) * 9.0 - ra * 9.0)
                    }
                };
                g.text(chu, &d.chu, khung(dy), mo_di(muc, 0.82 * a * thu));
                g.text("Ctrl Alt ↵", &d.nho, rect(w - 84.0, 0.0, w - 12.0, h), mo_di(mo, 0.6 * thu));
            }
            if bung > 0.0 {
                if self.tin.is_empty() {
                    g.text("Bạn cần làm gì?", &d.dam, rect(LE + 4.0, 16.0 + (1.0 - bung) * 8.0, w - LE, 46.0 + (1.0 - bung) * 8.0), mo_di(muc, bung));
                } else {
                    g.dc.PushAxisAlignedClip(&rect(LE, LE - 6.0, w - LE, (o.top - 6.0).max(LE - 6.0)), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    let mut y = LE - self.cuon.x;
                    for m in &self.tin {
                        let r = if m.nguoi { RONG - 2.0 * LE - 120.0 } else { RONG - 2.0 * LE - 8.0 };
                        let Some(l) = self.khung_chu(d, &m.chu, r) else { continue };
                        let (rc, c) = Self::cao_chu(&l);
                        let e = em(m.luc.elapsed().as_secs_f32() / 0.38);
                        let (a, dy) = (e * bung, (1.0 - e) * 16.0);
                        if m.nguoi {
                            let b = rect(w - LE - rc - 28.0, y + dy, w - LE, y + c + 16.0 + dy);
                            g.round(b, 16.0, mo_di(xanh, a));
                            g.dc.DrawTextLayout(Vector2 { x: b.left + 14.0, y: b.top + 8.0 }, &l, g.color(rgba(1.0, 1.0, 1.0, a)), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
                            y += c + 30.0;
                        } else {
                            g.dc.DrawTextLayout(Vector2 { x: LE + 4.0, y: y + dy }, &l, g.color(mo_di(muc, a)), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
                            y += c + 14.0;
                        }
                        let day = o.top - 6.0;
                        for (i, p) in m.tep.iter().enumerate() {
                            let r = rect(LE, y + dy + i as f32 * DONG, w - LE, y + dy + i as f32 * DONG + DONG - 6.0);
                            if r.bottom < LE - 6.0 || r.top > day { continue; }
                            let mo_tep = Viec::MoTep(p.duong.clone());
                            g.round(r, 12.0, mo_di(if tro.as_ref() == Some(&mo_tep) { rgba(xanh.r, xanh.g, xanh.b, 0.34) } else { o_nen }, a));
                            let mut phai = r.right - 8.0;
                            let mut nut_nho = |ten: &str, v: Viec| {
                                let rn = g.width(ten, &d.nho) + 22.0;
                                let b = rect(phai - rn, r.top + 8.0, phai, r.bottom - 8.0);
                                g.round(b, 14.0, mo_di(if tro.as_ref() == Some(&v) { rgba(xanh.r, xanh.g, xanh.b, 0.75) } else { o_nen }, a));
                                g.text(ten, &d.nho, b, mo_di(muc, a));
                                if b.top >= LE - 6.0 && b.bottom <= day { vung_tep.push((b, Some((ten.to_string(), v)))); }
                                phai -= rn + 6.0;
                            };
                            nut_nho("Thư mục", Viec::ChiTep(p.duong.clone()));
                            if p.doc_duoc() { nut_nho("Tóm tắt", Viec::TomTat(p.duong.clone())); }
                            g.text(&p.ten(), &d.chu, rect(r.left + 12.0, r.top + 3.0, phai - 6.0, r.top + 25.0), mo_di(muc, a));
                            g.text(&m.phu[i], &d.phu, rect(r.left + 12.0, r.top + 23.0, phai - 6.0, r.bottom - 3.0), mo_di(mo, a));
                            let b = rect(r.left, r.top.max(LE - 6.0), r.right, r.bottom.min(day));
                            if b.bottom - b.top > 12.0 { vung_tep.push((b, Some((p.ten(), mo_tep)))); }
                        }
                        y += m.cao_tep();
                    }
                    if self.nghi.is_some() {
                        for i in 0..3 {
                            let s = 0.5 + 0.5 * (luc * 6.0 - i as f32 * 0.9).sin();
                            g.dot(LE + 10.0 + i as f32 * 14.0, y + 11.0 - s * 4.0, 3.6, mo_di(muc, (0.35 + 0.6 * s) * bung));
                        }
                    }
                    g.dc.PopAxisAlignedClip();
                }
                g.round(o, 15.0, mo_di(o_nen, bung));
                // ô gõ
                let trong = rect(o.left + CHU_X, o.top, o.right - 52.0, o.bottom);
                if self.go.trong() { g.text(&goi, &d.chu, trong, mo_di(mo, bung)); }
                g.dc.PushAxisAlignedClip(&trong, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                let (tr, a, b) = self.go.vi_tri(&d.g, &d.chu, trong.right - trong.left);
                if a != b { g.dc.FillRectangle(&rect(trong.left + a.min(b) - tr, o.top + 13.0, trong.left + a.max(b) - tr, o.bottom - 13.0), g.color(rgba(0.16, 0.46, 0.96, 0.38))); }
                g.text(&self.go.chu(), &d.chu, rect(trong.left - tr, o.top, trong.left - tr + 20_000.0, o.bottom), mo_di(muc, bung));
                if self.focus {
                    let x = trong.left + b - tr;
                    g.dc.FillRectangle(&rect(x, o.top + 15.0, x + 1.8, o.bottom - 15.0), g.color(mo_di(muc, bung * (0.6 + 0.9 * (luc * 5.6).cos()).clamp(0.0, 1.0))));
                }
                g.dc.PopAxisAlignedClip();
                // nút gửi
                let (sx, sy) = (o.right - 26.0, (o.top + o.bottom) / 2.0);
                g.dot(sx, sy, if self.tro == Some(1) { 17.5 } else { 16.0 }, mo_di(xanh, bung * if self.go.trong() { 0.35 } else { 1.0 }));
                let but = g.color(rgba(1.0, 1.0, 1.0, bung));
                let p = |x: f32, y: f32| Vector2 { x: sx + x, y: sy + y };
                g.dc.DrawLine(p(0.0, 7.0), p(0.0, -6.5), but, 2.2, None);
                g.dc.DrawLine(p(-5.5, -1.5), p(0.0, -7.0), but, 2.2, None);
                g.dc.DrawLine(p(5.5, -1.5), p(0.0, -7.0), but, 2.2, None);
                vung.push((rect(sx - 18.0, sy - 18.0, sx + 18.0, sy + 18.0), None));
                // các nút gợi ý, hiện lần lượt
                let (mut x, y) = (LE, o.bottom + if self.tin.is_empty() { 12.0 } else { 10.0 });
                for (i, (ten, v)) in nut.iter().enumerate() {
                    let rn = (g.width(ten, &d.nho) + 26.0).min(260.0);
                    if x + rn > RONG - LE { break; }
                    let e = em((self.nut_luc.elapsed().as_secs_f32() - 0.08 - i as f32 * 0.05) / 0.3);
                    let (a, dy) = (e * bung, (1.0 - e) * 10.0);
                    let r = rect(x, y + dy, x + rn, y + NUT + dy);
                    g.round(r, 16.0, mo_di(if self.tro == Some(i + 2) { rgba(xanh.r, xanh.g, xanh.b, 0.6) } else { o_nen }, a));
                    g.text(ten, &d.nho, rect(x + 8.0, r.top, x + rn - 8.0, r.bottom), mo_di(muc, a));
                    vung.push((rect(x, y, x + rn, y + NUT), Some((ten.clone(), v.clone()))));
                    x += rn + 8.0;
                }
                if self.nut.is_empty() && !self.tin.is_empty() {
                    g.text("Esc: thu lại · Ctrl+N: cuộc mới · Ctrl+C: chép câu trả lời", &d.nho, rect(LE, y, w - LE, y + NUT), mo_di(mo, bung));
                }
            }
            g.dc.PopAxisAlignedClip();
            // quả cầu đi từ thanh thu gọn vào ô gõ
            let nhip = 1.0 + (0.03 + 0.09 * nghi) * (self.dh * 2.2).sin();
            d.mau.cau(g, tron(28.0, o.left + 26.0, t), tron(h / 2.0, (o.top + o.bottom) / 2.0, t), tron(11.5, 11.0, t) * nhip * (1.0 + 0.08 * self.re.x), self.dh * 1.3);
        });
        vung.append(&mut vung_tep);
        self.vung = if self.mo { vung } else { vec![] };
        if kq.is_err() {
            self.ve = None;
            self.dong = false;
            unsafe { SetTimer(Some(self.h), T_LAI, 800, None) };
        }
    }

    /// Nhịp nền: chỉ chạy khi thanh đang ở trước mắt và người dùng còn ở máy.
    fn nhip(&mut self) {
        let song = self.nghi.is_some() || ((self.noi || self.mo) && nghi_tay() < 45.0);
        if song || self.song { self.ban = true; }
        self.song = song;
        unsafe {
            if song || self.noi { SetTimer(Some(self.h), T_NHIP, if !song { 600 } else if self.mo { 33 } else { 40 }, None); } else { let _ = KillTimer(Some(self.h), T_NHIP); }
        }
    }

    fn mo_ra(&mut self) {
        self.bao = None;
        if !self.mo {
            self.mo = true;
            self.tro = None;
            self.nut_luc = Instant::now();
            self.dat();
        }
        self.nhip();
    }

    /// Thu về thanh nhỏ, giữ nguyên cuộc trò chuyện.
    fn thu_lai(&mut self) {
        if self.mo {
            self.mo = false;
            self.tro = None;
            self.keo = false;
            self.bat();
        }
    }

    fn noi_ra(&mut self, chu: String) {
        self.tin.push(Tin { nguoi: false, chu, luc: Instant::now(), tep: vec![], phu: vec![] });
    }

    fn gui_cau(&mut self) {
        let cau = self.go.lay();
        if cau.is_empty() { return; }
        self.mo_ra();
        self.tin.push(Tin { nguoi: true, chu: cau.clone(), luc: Instant::now(), tep: vec![], phu: vec![] });
        if self.tin.len() > 40 { self.tin.drain(..10); }
        self.nut.clear();
        let d = hieu(&cau, &self.apps, nhac::nay());
        if !d.chu.is_empty() { self.noi_ra(d.chu); }
        self.nut = d.nut;
        self.nut_luc = Instant::now();
        if let Some(v) = d.viec { self.thuc_hien(v); }
        self.dat();
    }

    fn thuc_hien(&mut self, v: Viec) {
        match v {
            Viec::HoiClaude(cau) => {
                let (luot, apps, tai) = (self.dang_nghi(), self.apps.clone(), self.tai.clone());
                let n = self.tin.len().saturating_sub(1);
                let truoc: Vec<(bool, String)> = self.tin[n.saturating_sub(6)..n].iter().map(|t| (t.nguoi, t.chu.clone())).collect();
                chay_ngam(self.h, &self.gui, move || Xong::Claude(luot, he::hoi_claude(&cau, &truoc, &apps, tai.as_ref())));
            }
            Viec::TimTep { q, loai, tom_tat } => {
                let luot = self.dang_nghi();
                chay_ngam(self.h, &self.gui, move || Xong::Tep { luot, ds: tep::tim(&q, loai), q, tom_tat });
            }
            Viec::TomTat(duong) => {
                let ten = tep::ten(&duong);
                self.noi_ra(format!("Đang đọc “{ten}” rồi gửi phần chữ cho Claude tóm tắt."));
                let luot = self.dang_nghi();
                chay_ngam(self.h, &self.gui, move || match tep::doc_chu(&duong) {
                    Ok((chu, dai)) => {
                        let tai = (ten, chu);
                        let kq = he::hoi_claude("Tóm tắt tài liệu này.", &[], &[], Some(&tai));
                        Xong::TomTat { luot, duong, chu: tai.1, dai, kq }
                    }
                    Err(e) => Xong::TomTat { luot, duong, chu: String::new(), dai: false, kq: Err(e) },
                });
            }
            Viec::BoTep => {
                let chu = match self.tai.take() { Some((ten, _)) => format!("Đã thôi hỏi về “{ten}”."), None => "Không có tài liệu nào đang mở ở đây.".into() };
                self.noi_ra(chu);
            }
            Viec::HenGio(giay, loi) => self.them_nhac(nhac::Nhac { moc: nhac::nay() + giay as i64, lap: nhac::Lap::Khong, loi }),
            Viec::Nhac(n) => self.them_nhac(n),
            Viec::DsNhac => {
                let nay = nhac::nay();
                let ds: Vec<String> = self.nhac.iter().enumerate().map(|(i, n)| format!("{}. {}: {}", i + 1, n.doc(nay), if n.loi.is_empty() { "báo giờ" } else { &n.loi })).collect();
                self.noi_ra(if ds.is_empty() { "Chưa có việc nào cần nhắc.".into() } else { ds.join("\n") });
                if !ds.is_empty() { self.nut = vec![("Xoá hết".into(), Viec::XoaNhac(None))]; }
            }
            Viec::XoaNhac(so) => {
                let chu = match so {
                    None => { let n = self.nhac.len(); self.nhac.clear(); format!("Đã xoá {n} lời nhắc.") }
                    Some(i) if i >= 1 && i <= self.nhac.len() => { let n = self.nhac.remove(i - 1); format!("Đã huỷ nhắc{}.", if n.loi.is_empty() { String::new() } else { format!(" “{}”", n.loi) }) }
                    Some(i) => format!("Không có lời nhắc số {i}."),
                };
                self.noi_ra(chu);
                self.cat_nhac();
            }
            v => he::lam(&v),
        }
    }

    fn dang_nghi(&mut self) -> u32 {
        self.luot += 1;
        self.nghi = Some(self.luot);
        self.nut.clear();
        self.nhip();
        self.luot
    }

    fn them_nhac(&mut self, n: nhac::Nhac) {
        self.nhac.push(n.clone());
        self.nhac.sort_by_key(|x| x.moc);
        let so = self.nhac.iter().position(|x| *x == n).map(|i| i + 1);
        self.cat_nhac();
        self.nut = vec![("Huỷ lời nhắc này".into(), Viec::XoaNhac(so)), ("Xem việc cần nhắc".into(), Viec::DsNhac)];
        self.nut_luc = Instant::now();
    }

    fn cat_nhac(&mut self) {
        if let Err(e) = nhac::cat(&self.nhac) { self.noi_ra(format!("Không lưu được lời nhắc xuống ổ đĩa ({e}). Tắt trợ lý là mất.")); }
        self.hen_lan_toi();
    }

    /// Đặt đồng hồ tới lần nhắc gần nhất, tối đa một phút một lần để máy ngủ dậy hay đổi giờ vẫn đúng.
    fn hen_lan_toi(&self) {
        unsafe {
            match self.nhac.iter().map(|n| n.moc).min() {
                Some(m) => { SetTimer(Some(self.h), T_NHAC, ((m - nhac::nay()).clamp(0, 60) * 1000 + 200) as u32, None); }
                None => { let _ = KillTimer(Some(self.h), T_NHAC); }
            }
        }
    }

    fn kiem_nhac(&mut self) {
        let nay = nhac::nay();
        if !self.nhac.iter().any(|n| n.moc <= nay) { return self.hen_lan_toi(); }
        if he::dang_choi() { unsafe { SetTimer(Some(self.h), T_NHAC, 20_000, None) }; return; } // đợi thoát toàn màn hình rồi mới hiện
        let (den, mut con): (Vec<_>, Vec<_>) = std::mem::take(&mut self.nhac).into_iter().partition(|n| n.moc <= nay);
        for n in &den {
            let viec = if n.loi.is_empty() { "đến giờ rồi" } else { &n.loi };
            let tre = if nay - n.moc > 120 { format!(" (hẹn lúc {})", nhac::doc_moc(n.moc, nay)) } else { String::new() };
            self.noi_ra(format!("Nhắc bạn: {viec}{tre}"));
            con.extend(n.ke_tiep(nay));
        }
        con.sort_by_key(|n| n.moc);
        self.nhac = con;
        self.cat_nhac();
        if let Some(n) = den.last() { self.nut = vec![("Nhắc lại sau 10 phút".into(), Viec::HenGio(600, n.loi.clone()))]; }
        let _ = unsafe { MessageBeep(MB_ICONINFORMATION) };
        self.len_tren(false);
        self.mo_ra();
        self.dat();
    }

    /// Thả một file vào ô chat.
    fn nhan_tep(&mut self, p: PathBuf) {
        self.mo_ra();
        let d = y_dinh::cho_tep(p, false);
        self.noi_ra(d.chu);
        self.nut = d.nut;
        self.nut_luc = Instant::now();
        self.dat();
    }

    fn nhan_xong(&mut self) {
        while let Ok(x) = self.nhan.try_recv() {
            match x {
                Xong::UngDung(a) => self.apps = a,
                Xong::Claude(luot, kq) if self.nghi == Some(luot) => {
                    self.nghi = None;
                    self.nut_luc = Instant::now();
                    if !self.mo { self.bao = Some("Đã trả lời, bấm để xem".into()); }
                    match kq {
                        Ok(t) => {
                            self.noi_ra(t.chu);
                            let viec: Vec<_> = t.viec.iter().filter_map(|(l, g)| he::cho_phep(l, g, &self.apps)).collect();
                            // một việc rõ ràng thì làm luôn, nhiều việc thì để người dùng chọn
                            if let [(ten, v)] = &viec[..] {
                                he::lam(v);
                                self.nut = vec![(format!("{ten} lần nữa"), v.clone())];
                            } else {
                                self.nut = viec;
                            }
                            if self.tai.is_some() { self.nut.push(("Thôi hỏi về file này".into(), Viec::BoTep)); }
                        }
                        Err(e) => self.noi_ra(e),
                    }
                }
                Xong::Claude(..) => {}
                Xong::Tep { luot, q, tom_tat, ds } if self.nghi == Some(luot) => {
                    self.nghi = None;
                    self.nut_luc = Instant::now();
                    if !self.mo { self.bao = Some("Đã tìm xong, bấm để xem".into()); }
                    if let Some(p) = tep::chac_chan(&ds).filter(|_| tom_tat) { self.thuc_hien(Viec::TomTat(p)); continue; }
                    self.noi_ra(if ds.is_empty() { format!("Không thấy file nào khớp với “{q}”.") } else if tom_tat { "Bạn muốn tóm tắt file nào?".into() } else { format!("Tìm thấy cho “{q}”:") });
                    if let Some(t) = self.tin.last_mut() { t.phu = ds.iter().map(tep::Tep::phu).collect(); t.tep = ds; }
                    self.nut = vec![("Tìm bằng File Explorer".into(), Viec::Mo(format!("search-ms:query={}", y_dinh::ma_hoa(&q))))];
                }
                Xong::Tep { .. } => {}
                Xong::TomTat { luot, duong, chu, dai, kq } if self.nghi == Some(luot) => {
                    self.nghi = None;
                    self.nut_luc = Instant::now();
                    if !self.mo { self.bao = Some("Đã tóm tắt xong, bấm để xem".into()); }
                    self.nut = vec![("Mở file".into(), Viec::MoTep(duong.clone()))];
                    match kq {
                        Ok(t) => {
                            self.noi_ra(if dai { format!("{}\n(File dài nên tôi mới đọc phần đầu, khoảng {} nghìn ký tự.)", t.chu, tep::TOI_DA_CHU / 1000) } else { t.chu });
                            self.tai = Some((tep::ten(&duong), chu));
                            self.nut.push(("Thôi hỏi về file này".into(), Viec::BoTep));
                        }
                        Err(e) => self.noi_ra(e),
                    }
                }
                Xong::TomTat { .. } => {}
            }
        }
        self.dat();
    }

    fn bam(&mut self, i: usize) {
        if i == 0 { return self.gui_cau(); }
        if let Some((ten, v)) = self.vung.get(i).and_then(|v| v.1.clone()) {
            // mở file trong danh sách thì giữ nguyên danh sách và các nút
            if matches!(v, Viec::MoTep(_) | Viec::ChiTep(_)) { return he::lam(&v); }
            if !self.tin.is_empty() { self.nut.clear(); }
            match &v {
                Viec::HoiClaude(_) => if self.tin.last().is_some_and(|t| !t.nguoi) { self.tin.pop(); },
                Viec::HenGio(..) => self.noi_ra("Được, tôi sẽ nhắc lại sau 10 phút.".into()),
                Viec::TomTat(_) | Viec::DsNhac | Viec::XoaNhac(_) | Viec::BoTep => {}
                _ => if !self.tin.is_empty() { self.noi_ra(format!("{ten}: đã làm.")) },
            }
            self.thuc_hien(v);
            self.dat();
        }
    }

    fn xoa_het(&mut self) {
        self.tin.clear();
        self.nut.clear();
        self.nghi = None;
        self.tai = None;
        self.go = OGo::default();
        self.bao = None;
        self.nut_luc = Instant::now();
        self.dat();
    }

    /// Nằm trên mọi cửa sổ (gọi bằng phím tắt, hoặc khi đang đứng ở màn hình nền).
    fn len_tren(&mut self, lay_phim: bool) {
        self.noi = true;
        unsafe {
            let _ = SetWindowPos(self.h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            if lay_phim {
                let truoc = GetForegroundWindow();
                if truoc != self.h { self.cu = truoc; }
                let _ = SetForegroundWindow(self.h);
            }
        }
        self.nhip();
    }

    fn xuong_day(&mut self) {
        self.noi = false;
        unsafe {
            let _ = SetWindowPos(self.h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            let _ = SetWindowPos(self.h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    /// Cất bằng phím: trả con trỏ về cửa sổ đang làm dở.
    fn cat_di(&mut self) {
        self.thu_lai();
        let cu = std::mem::take(&mut self.cu);
        unsafe {
            if !cu.is_invalid() && IsWindow(Some(cu)).as_bool() && !matches!(lop(cu).as_str(), "Progman" | "WorkerW") { let _ = SetForegroundWindow(cu); }
        }
    }

    /// Điểm chuột trong toạ độ của hộp.
    fn trong_hop(&self, x: f32, y: f32) -> (f32, f32) { let (a, b) = self.goc(); (x / self.k - a, y / self.k - b) }

    /// 0: trong hộp, 1: nút gửi, 2 trở đi: các nút gợi ý và kết quả tìm file.
    fn o_duoi(&self, x: f32, y: f32) -> Option<usize> {
        let (x, y) = self.trong_hop(x, y);
        if let Some(i) = self.vung.iter().position(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom) { return Some(i + 1); }
        (x >= 0.0 && y >= 0.0 && x < self.rong.x && y < self.cao.x).then_some(0)
    }

    fn trong_o(&self, x: f32, y: f32) -> bool {
        let ((_, y), o) = (self.trong_hop(x, y), self.vung_o());
        self.mo && y >= o.top && y <= o.bottom
    }

    fn do_man_hinh(&mut self) {
        unsafe {
            self.man = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            self.k = GetDpiForSystem() as f32 / 96.0;
        }
    }

    fn cho_x(&self, x: f32) -> usize {
        let o = self.vung_o();
        self.ve.as_ref().map_or(0, |d| self.go.tai(&d.g, &d.chu, o.right - o.left - 52.0 - CHU_X, self.trong_hop(x, 0.0).0 - o.left - CHU_X))
    }
}

fn lop(h: HWND) -> String {
    let mut b = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut b) } as usize;
    String::from_utf16_lossy(&b[..n])
}

unsafe extern "system" fn doi_cua_so(_: HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
    let nen = matches!(lop(h).as_str(), "Progman" | "WorkerW");
    if let Some(ta) = voi(|t| t.h) {
        if h != ta { let _ = PostMessageW(Some(ta), WM_TRUOC, WPARAM(nen as usize), LPARAM(0)); }
    }
}

fn menu(h: HWND) {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let tu = he::tu_chay();
        let _ = AppendMenuW(m, MF_STRING, 1, w!("Cuộc trò chuyện mới"));
        let _ = AppendMenuW(m, MF_STRING, 4, w!("Việc cần nhắc"));
        let _ = AppendMenuW(m, MF_STRING | if tu { MF_CHECKED } else { MF_UNCHECKED }, 2, w!("Mở cùng Windows"));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(m, MF_STRING, 3, w!("Thoát trợ lý"));
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(h);
        let c = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, h, None).0;
        let _ = DestroyMenu(m);
        match c {
            1 => { voi(|t| t.xoa_het()); }
            2 => he::dat_tu_chay(!tu),
            4 => { voi(|t| { t.mo_ra(); t.nut.clear(); t.thuc_hien(Viec::DsNhac); t.dat(); }); }
            3 => { let _ = DestroyWindow(h); }
            _ => {}
        }
    }
}

extern "system" fn wndproc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (x, y) = ((l.0 & 0xffff) as i16 as f32, (l.0 >> 16 & 0xffff) as i16 as f32);
    let giu = |p: VIRTUAL_KEY| unsafe { GetKeyState(p.0 as i32) } < 0;
    match msg {
        WM_XONG => { voi(|t| t.nhan_xong()); }
        WM_TRUOC => { voi(|t| if w.0 == 1 { t.len_tren(false) } else { t.thu_lai(); t.xuong_day() }); }
        WM_HOTKEY => { voi(|t| if t.mo && t.focus { t.cat_di() } else { t.len_tren(true); t.mo_ra() }); }
        WM_MOI => { voi(|t| t.xoa_het()); }
        WM_DROPFILES => {
            let (k, mut b) = (HDROP(w.0 as _), vec![0u16; 2048]);
            let n = unsafe { DragQueryFileW(k, 0, Some(&mut b)) } as usize;
            unsafe { DragFinish(k) };
            let p = PathBuf::from(String::from_utf16_lossy(&b[..n]));
            if p.is_file() { voi(|t| t.nhan_tep(p)); }
        }
        WM_TIMER => {
            match w.0 {
                T_NHIP => { voi(|t| t.nhip()); }
                T_NHAC => { voi(|t| t.kiem_nhac()); }
                T_NEN | T_LAI => {
                    let _ = unsafe { KillTimer(Some(h), w.0) };
                    voi(|t| {
                        t.do_man_hinh();
                        t.toi = he::nen_toi();
                        t.ve = None;
                        if t.dung_ve().is_err() { unsafe { SetTimer(Some(h), T_LAI, 1500, None) }; }
                        t.dat_cua_so();
                    });
                }
                _ => {}
            }
        }
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED => { unsafe { SetTimer(Some(h), T_NEN, 500, None) }; }
        // hai tin này có thể đến ngay giữa lúc đang xử lý việc khác nên để lại xử lý sau
        WM_SETFOCUS | WM_KILLFOCUS => { let _ = unsafe { PostMessageW(Some(h), WM_PHIM, WPARAM(0), LPARAM(0)) }; }
        WM_PHIM => {
            voi(|t| {
                let co = unsafe { GetFocus() } == h;
                if t.focus && !co { t.thu_lai(); }
                t.focus = co;
                t.nhip();
                t.ban = true;
            });
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_ACTIVATE as isize),
        WM_LBUTTONDOWN => {
            unsafe { let _ = SetForegroundWindow(h); SetCapture(h); }
            voi(|t| if t.trong_o(x, y) && t.o_duoi(x, y) == Some(0) { let i = t.cho_x(x); t.go.dat(i, giu(VK_SHIFT)); t.keo = true; t.ban = true; });
        }
        WM_MOUSEMOVE => {
            let _ = unsafe { TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }) };
            voi(|t| {
                if t.keo { let i = t.cho_x(x); t.go.dat(i, true); t.ban = true; }
                let i = t.o_duoi(x, y);
                if i != t.tro { t.tro = i; t.bat(); }
            });
        }
        WM_MOUSELEAVE => { voi(|t| { t.tro = None; t.bat(); }); }
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            voi(|t| {
                let keo = std::mem::take(&mut t.keo);
                match t.o_duoi(x, y) {
                    Some(_) if !t.mo => { t.len_tren(true); t.mo_ra() }
                    Some(i) if i > 0 && !keo => t.bam(i - 1),
                    _ => {}
                }
            });
        }
        WM_RBUTTONUP => menu(h),
        WM_MOUSEWHEEL => { voi(|t| { t.cuon_den = (t.cuon_den - (w.0 >> 16) as i16 as f32 * 0.5).clamp(0.0, t.cuon_max); t.bat(); }); }
        WM_CHAR => {
            voi(|t| { t.ban = true; if w.0 >= 32 { t.mo_ra(); } match w.0 as u32 { 13 => t.gui_cau(), 8 => t.go.xoa_lui(false), c if c >= 32 && c != 127 => t.go.them_ma(c as u16), _ => {} } });
        }
        WM_KEYDOWN => {
            let k = VIRTUAL_KEY(w.0 as u16);
            let (c, s) = (giu(VK_CONTROL), giu(VK_SHIFT));
            voi(|t| {
                t.ban = true;
                match k {
                    VK_LEFT => t.go.sang(-1, s, c), VK_RIGHT => t.go.sang(1, s, c),
                    VK_HOME => t.go.dat(0, s), VK_END => t.go.dat(usize::MAX, s),
                    VK_DELETE => t.go.xoa_toi(), VK_UP => t.go.truoc(),
                    VK_ESCAPE => if !t.go.trong() { t.go.xoa() } else { t.cat_di() },
                    VK_N if c => t.xoa_het(),
                    VK_A if c => { t.go.dat(0, false); t.go.dat(usize::MAX, true) }
                    VK_V if c => if let Some(v) = o_go::dan(h) { t.go.them(&v) },
                    VK_C | VK_X if c => {
                        let v = t.go.chon();
                        let v = if v.is_empty() { t.tin.iter().rev().find(|m| !m.nguoi).map(|m| m.chu.clone()).unwrap_or_default() } else { v };
                        if !v.is_empty() { o_go::chep(h, &v); }
                        if k == VK_X { t.go.bo_chon(); }
                    }
                    _ => {}
                }
            });
        }
        WM_SETCURSOR if (l.0 & 0xffff) as u32 == HTCLIENT => unsafe {
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let _ = ScreenToClient(h, &mut p);
            let kieu = voi(|t| {
                let (x, y) = (p.x as f32, p.y as f32);
                match t.o_duoi(x, y) { Some(0) if t.mo => if t.trong_o(x, y) { IDC_IBEAM } else { IDC_ARROW }, Some(_) => IDC_HAND, None => IDC_ARROW }
            }).unwrap_or(IDC_ARROW);
            SetCursor(LoadCursorW(None, kieu).ok());
            return LRESULT(1);
        },
        WM_PAINT => { let _ = unsafe { ValidateRect(Some(h), None) }; voi(|t| t.ban = true); }
        WM_CLOSE => { let _ = unsafe { DestroyWindow(h) }; }
        WM_DESTROY => {
            // trả đồ hoạ trước khi luồng kết thúc, đúng thứ tự; để tới lúc thoát mới trả thì chương trình sập
            if let Some(Do_ { g, mat, mau, kinh, chu, nho, dam, phu }) = T.with(|t| t.try_borrow_mut().ok().and_then(|mut t| t.take())).and_then(|t| t.ve) {
                drop(mat);
                drop((mau, kinh, chu, nho, dam, phu));
                drop(g);
            }
            unsafe { PostQuitMessage(0) };
        }
        _ => return unsafe { DefWindowProcW(h, msg, w, l) },
    }
    LRESULT(0)
}

fn chay() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        if std::env::args().any(|a| a == "--thoat") {
            if let Ok(h) = FindWindowW(w!("TroLy"), None) { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); }
            return Ok(());
        }
        let _mot = CreateMutexW(None, true, w!("TroLy.dang-chay"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS { return Ok(()); }
        let ta: HINSTANCE = GetModuleHandleW(None)?.into();
        let c = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(wndproc), hInstance: ta, lpszClassName: w!("TroLy"), ..Default::default() };
        RegisterClassExW(&c);
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP, w!("TroLy"), w!("Trợ lý"), WS_POPUP, 0, 0, 1, 1, None, None, Some(ta), None)?;
        let (gui, nhan) = channel();
        let mut t = TroLy {
            h, k: 1.0, man: (1, 1), rong: Lo::tai(THU.0), cao: Lo::tai(THU.1), t: Lo::tai(0.0), re: Lo::tai(0.0), cuon: Lo::tai(0.0),
            dich_cao: THU.1, cuon_den: 0.0, cuon_max: 0.0, mo: false, dong: false, bat_dau: Instant::now(), truoc: Instant::now(), dh: 0.0, nut_luc: Instant::now(), song: false,
            ve: None, toi: he::nen_toi(), ban: true, go: OGo::default(), tin: vec![], nut: vec![], vung: vec![], tai: None, nhac: nhac::tai(), tro: None, bao: None,
            nghi: None, luot: 0, focus: false, noi: false, keo: false, cu: HWND::default(), apps: vec![], gui: gui.clone(), nhan,
        };
        t.do_man_hinh();
        t.dung_ve()?;
        t.dat_cua_so();
        T.with(|x| *x.borrow_mut() = Some(t));
        DragAcceptFiles(h, true);
        voi(|t| t.hen_lan_toi());
        let id = h.0 as isize;
        std::thread::spawn(move || {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            let _ = gui.send(Xong::UngDung(he::ung_dung()));
            let _ = PostMessageW(Some(HWND(id as _)), WM_XONG, WPARAM(0), LPARAM(0));
            CoUninitialize();
        });
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(doi_cua_so), 0, 0, WINEVENT_OUTOFCONTEXT);
        if RegisterHotKey(Some(h), 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_RETURN.0 as u32).is_err() { nhat_ky("Ctrl+Alt+Enter đang do chương trình khác dùng"); }
        voi(|t| t.ve_khung());
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        let nen = matches!(lop(GetForegroundWindow()).as_str(), "Progman" | "WorkerW");
        voi(|t| if nen { t.len_tren(false) } else { t.xuong_day() });
        let mut m = MSG::default();
        loop {
            // đang chuyển động: vẽ liên tục theo nhịp màn hình; đứng yên: ngủ tới khi có tin
            if voi(|t| t.dong) == Some(true) {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    if m.message == WM_QUIT { return Ok(()); }
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            } else {
                if GetMessageW(&mut m, None, 0, 0).0 <= 0 { return Ok(()); }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            voi(|t| if t.dong || t.ban { t.buoc(); t.ve_khung(); });
        }
    }
}

fn main() {
    std::panic::set_hook(Box::new(|e| nhat_ky(&format!("Lỗi: {e}"))));
    if let Err(e) = chay() { nhat_ky(&format!("Không chạy được: {e}")); }
}
