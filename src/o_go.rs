//! Ô gõ một dòng: con trỏ, bôi chọn, chép, dán. Bộ gõ (UniKey, bộ gõ Windows) gửi chữ qua WM_CHAR nên dùng được luôn.
use crate::gfx::Gfx;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::CF_UNICODETEXT;

#[derive(Default)]
pub struct OGo {
    c: Vec<char>,
    tro: usize,
    neo: usize, // đầu kia của vùng chọn
    nua: Option<u16>, // nửa đầu của ký tự ngoài BMP (emoji)
    pub cu: Vec<String>,
    lui: usize,
}

impl OGo {
    pub fn trong(&self) -> bool { self.c.is_empty() }
    pub fn xoa(&mut self) { *self = OGo { cu: std::mem::take(&mut self.cu), ..Default::default() }; }
    pub fn chu(&self) -> String { self.c.iter().collect() }
    fn doan(&self) -> (usize, usize) { (self.tro.min(self.neo), self.tro.max(self.neo)) }
    pub fn chon(&self) -> String { let (a, b) = self.doan(); self.c[a..b].iter().collect() }

    pub fn dat(&mut self, i: usize, giu: bool) {
        self.tro = i.min(self.c.len());
        if !giu { self.neo = self.tro; }
    }

    pub fn bo_chon(&mut self) {
        let (a, b) = self.doan();
        self.c.drain(a..b);
        self.dat(a, false);
    }

    pub fn them(&mut self, s: &str) {
        self.bo_chon();
        let moi: Vec<char> = s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(4000usize.saturating_sub(self.c.len())).collect();
        let n = moi.len();
        self.c.splice(self.tro..self.tro, moi);
        self.dat(self.tro + n, false);
    }

    pub fn them_ma(&mut self, u: u16) {
        if (0xD800..0xDC00).contains(&u) { self.nua = Some(u); return; }
        let ma: Vec<u16> = self.nua.take().into_iter().chain([u]).collect();
        self.them(&String::from_utf16_lossy(&ma));
    }

    pub fn xoa_lui(&mut self, _tu: bool) {
        if self.tro == self.neo { self.neo = self.tro.saturating_sub(1); }
        self.bo_chon();
    }

    pub fn xoa_toi(&mut self) {
        if self.tro == self.neo { self.neo = (self.tro + 1).min(self.c.len()); }
        self.bo_chon();
    }

    pub fn sang(&mut self, d: isize, giu: bool, tu: bool) {
        if self.tro != self.neo && !giu { let (a, b) = self.doan(); return self.dat(if d < 0 { a } else { b }, false); }
        let mut i = self.tro.saturating_add_signed(d).min(self.c.len());
        if tu {
            while i > 0 && i < self.c.len() && !(self.c[i - 1].is_whitespace() && !self.c[i].is_whitespace()) { i = i.saturating_add_signed(d); }
        }
        self.dat(i, giu);
    }

    /// Mũi tên lên: gọi lại câu đã gửi.
    pub fn truoc(&mut self) {
        if self.lui < self.cu.len() {
            self.lui += 1;
            self.c = self.cu[self.cu.len() - self.lui].chars().collect();
            self.dat(usize::MAX, false);
        }
    }

    pub fn lay(&mut self) -> String {
        let s = self.chu().trim().to_string();
        if !s.is_empty() && self.cu.last() != Some(&s) { self.cu.push(s.clone()); }
        self.c.clear();
        self.lui = 0;
        self.dat(0, false);
        s
    }

    fn rong(&self, g: &Gfx, f: &IDWriteTextFormat, n: usize) -> f32 {
        if n == 0 { 0.0 } else { g.width(&self.c[..n].iter().collect::<String>(), f) }
    }

    /// (độ trượt ngang, x đầu neo, x con trỏ)
    pub fn vi_tri(&self, g: &Gfx, f: &IDWriteTextFormat, rong: f32) -> (f32, f32, f32) {
        let (a, b) = (self.rong(g, f, self.neo), self.rong(g, f, self.tro));
        ((b - rong + 4.0).max(0.0), a, b)
    }

    /// Vị trí chữ gần `x` nhất.
    pub fn tai(&self, g: &Gfx, f: &IDWriteTextFormat, rong: f32, x: f32) -> usize {
        let x = x + self.vi_tri(g, f, rong).0;
        let (mut a, mut b) = (0, self.c.len());
        while a < b {
            let m = (a + b) / 2;
            if (self.rong(g, f, m) + self.rong(g, f, m + 1)) / 2.0 < x { a = m + 1 } else { b = m }
        }
        a
    }
}

pub fn dan(h: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(h)).ok()?;
        let s = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|d| {
            let m = HGLOBAL(d.0);
            let p = GlobalLock(m) as *const u16;
            if p.is_null() { return None; }
            let toi_da = GlobalSize(m) / 2;
            let v = std::slice::from_raw_parts(p, toi_da);
            let s = String::from_utf16_lossy(&v[..v.iter().position(|c| *c == 0).unwrap_or(toi_da)]);
            let _ = GlobalUnlock(m);
            Some(s)
        });
        let _ = CloseClipboard();
        s
    }
}

pub fn chep(h: HWND, s: &str) {
    let w: Vec<u16> = s.replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(Some(h)).is_err() { return; }
        let _ = EmptyClipboard();
        if let Ok(m) = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2) {
            let p = GlobalLock(m) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
                let _ = GlobalUnlock(m);
                let _ = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(m.0)));
            }
        }
        let _ = CloseClipboard();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn go_nhu_unikey() {
        let mut o = OGo::default();
        for u in "vao".encode_utf16() { o.them_ma(u); }
        o.xoa_lui(false); // UniKey: xoá rồi gửi lại chữ có dấu
        o.xoa_lui(false);
        for u in "ào".encode_utf16() { o.them_ma(u); }
        assert_eq!(o.chu(), "vào");
        o.dat(0, false);
        o.dat(usize::MAX, true);
        assert_eq!(o.chon(), "vào");
        o.them("mở\nword");
        assert_eq!(o.lay(), "mở word");
        assert!(o.trong());
        o.truoc();
        assert_eq!(o.chu(), "mở word");
        o.sang(-1, false, true);
        o.xoa_lui(false);
        assert_eq!(o.chu(), "mởword");
        for u in "😀".encode_utf16() { o.them_ma(u); }
        assert_eq!(o.chu().chars().count(), 7);
    }
}
