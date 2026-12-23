//! Nhắc việc: hiểu mốc thời gian tiếng Việt, tính lần nhắc kế tiếp, cất vào file để tắt máy không mất.
//! Thời gian là số giây theo giờ máy, đếm từ 1/1/1601. Việt Nam không đổi giờ mùa nên cộng trừ thẳng được.
use serde_json::{json, Value};
use std::path::PathBuf;
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime};

pub const NGAY: i64 = 86_400;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lap { Khong, Ngay, Tuan }

#[derive(Clone, Debug, PartialEq)]
pub struct Nhac { pub moc: i64, pub lap: Lap, pub loi: String }

fn sang_giay(t: &SYSTEMTIME) -> Option<i64> {
    let mut f = FILETIME::default();
    unsafe { SystemTimeToFileTime(t, &mut f) }.ok()?;
    Some(((f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64) / 10_000_000)
}

pub fn nay() -> i64 { sang_giay(&unsafe { GetLocalTime() }).unwrap_or(0) }

pub fn tach(giay: i64) -> SYSTEMTIME {
    let v = giay.max(0) * 10_000_000;
    let mut t = SYSTEMTIME::default();
    let _ = unsafe { FileTimeToSystemTime(&FILETIME { dwLowDateTime: v as u32, dwHighDateTime: (v >> 32) as u32 }, &mut t) };
    t
}

/// 0 giờ của một ngày; None nếu ngày không có thật (31/2).
pub fn ngay(nam: u16, thang: u16, ngay: u16) -> Option<i64> {
    sang_giay(&SYSTEMTIME { wYear: nam, wMonth: thang, wDay: ngay, ..Default::default() })
}

const THU: [&str; 7] = ["chủ nhật", "thứ hai", "thứ ba", "thứ tư", "thứ năm", "thứ sáu", "thứ bảy"];

pub fn bay_gio(nay: i64) -> String {
    let t = tach(nay);
    format!("Bây giờ là {}:{:02}, {}, ngày {}/{}/{}.", t.wHour, t.wMinute, THU[t.wDayOfWeek as usize % 7], t.wDay, t.wMonth, t.wYear)
}

pub fn doc_moc(moc: i64, nay: i64) -> String {
    let (t, n) = (tach(moc), tach(nay));
    let gio = format!("{}:{:02}", t.wHour, t.wMinute);
    match moc.div_euclid(NGAY) - nay.div_euclid(NGAY) {
        0 => format!("{gio} hôm nay"),
        1 => format!("{gio} ngày mai"),
        _ if t.wYear == n.wYear => format!("{gio} {}, {}/{}", THU[t.wDayOfWeek as usize % 7], t.wDay, t.wMonth),
        _ => format!("{gio} {}, {}/{}/{}", THU[t.wDayOfWeek as usize % 7], t.wDay, t.wMonth, t.wYear),
    }
}

impl Nhac {
    pub fn doc(&self, nay: i64) -> String {
        let t = tach(self.moc);
        match self.lap {
            Lap::Khong => doc_moc(self.moc, nay),
            Lap::Ngay => format!("{}:{:02} mỗi ngày", t.wHour, t.wMinute),
            Lap::Tuan => format!("{}:{:02} {} hằng tuần", t.wHour, t.wMinute, THU[t.wDayOfWeek as usize % 7]),
        }
    }
    /// Sau khi nhắc: lần kế tiếp trong tương lai, hoặc None nếu chỉ nhắc một lần.
    pub fn ke_tiep(&self, nay: i64) -> Option<Nhac> {
        let buoc = match self.lap { Lap::Khong => return None, Lap::Ngay => NGAY, Lap::Tuan => 7 * NGAY };
        let lan = ((nay - self.moc).max(0) / buoc) + 1;
        Some(Nhac { moc: self.moc + lan * buoc, ..self.clone() })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Buoi { Sang, Trua, Chieu, Toi, Dem }

type Tu<'a> = (&'a str, String); // (chữ gốc, chữ bỏ dấu)

/// "8h", "8h30", "20:15", "8g" -> (giờ, phút)
fn gio_lien(t: &str) -> Option<(i64, i64)> {
    let i = t.find(['h', 'g', ':'])?;
    let (a, b) = (&t[..i], &t[i + 1..]);
    if t.as_bytes()[i] == b':' && b.is_empty() { return None; }
    let h = a.parse::<i64>().ok()?;
    let m = if b.is_empty() { 0 } else { b.parse::<i64>().ok()? };
    (a.len() <= 2 && b.len() <= 2 && h <= 23 && m <= 59).then_some((h, m))
}

fn thu_may(t: &str) -> Option<i64> {
    ["", "hai", "ba", "tu", "nam", "sau", "bay"].iter().position(|x| *x == t && !x.is_empty()).map(|i| i as i64)
        .or_else(|| t.parse::<i64>().ok().filter(|n| (2..=7).contains(n)).map(|n| n - 1))
}

/// Đọc mốc giờ, ngày và kiểu lặp trong câu; phần chữ còn lại là lời nhắc.
/// None nếu câu không có mốc nào. `moc` có thể đã qua khi người dùng ghi rõ năm cũ.
pub fn doc_cau(tu: &[Tu], nay: i64) -> Option<Nhac> {
    let n = tu.len();
    let f = |i: usize| tu.get(i).map_or("", |t| t.1.trim_end_matches([',', ';']));
    let g = |i: usize| tu.get(i).map_or(String::new(), |t| t.0.to_lowercase().trim_end_matches([',', ';']).to_string());
    let so = |i: usize| f(i).parse::<i64>().ok();
    let mut dung = vec![false; n];
    let (mut gio, mut buoi, mut dau_ngay, mut lap) = (None::<(i64, i64)>, None::<Buoi>, None::<i64>, Lap::Khong);
    let hom_nay = nay.div_euclid(NGAY) * NGAY;
    let thu_nay = (tach(nay).wDayOfWeek as i64 + 6) % 7; // thứ hai = 0
    let mut theo_thu = None::<i64>;
    let lay = |a: usize, b: usize, dung: &mut Vec<bool>| (a..b.min(n)).for_each(|i| dung[i] = true);

    // giờ
    for i in 0..n {
        if gio.is_some() { break; }
        if let Some(x) = gio_lien(f(i)) {
            gio = Some(x);
            lay(i, i + 1, &mut dung);
        } else if let (Some(h @ 0..=23), "gio" | "h") = (so(i), f(i + 1)) {
            let mut j = i + 2;
            let m = if g(j) == "rưỡi" || f(j) == "ruoi" { j += 1; 30 } else if let Some(m @ 0..=59) = so(j).filter(|_| !f(j + 1).starts_with("thang")) { j += 1; if f(j) == "phut" { j += 1; } m } else { 0 };
            gio = Some((h, m));
            lay(i, j, &mut dung);
        }
    }
    // ngày
    for i in 0..n {
        if dung[i] || dau_ngay.is_some() || theo_thu.is_some() { continue; }
        let ngay_thang = |s: &str| -> Option<(i64, i64, Option<i64>)> {
            let p: Vec<&str> = s.split('/').collect();
            if !(2..=3).contains(&p.len()) { return None; }
            Some((p[0].parse().ok()?, p[1].parse().ok()?, match p.get(2) { Some(y) => Some(y.parse::<i64>().ok()?), None => None }))
        };
        let lui = (i > 0 && f(i - 1) == "ngay") as usize;
        let tim_ngay = |d: i64, m: i64, y: Option<i64>| -> Option<i64> {
            let t = tach(nay);
            let (d, m) = (u16::try_from(d).ok()?, u16::try_from(m).ok()?);
            match y {
                Some(y) => ngay(u16::try_from(if y < 100 { y + 2000 } else { y }).ok()?, m, d),
                None => ngay(t.wYear, m, d).filter(|x| *x >= hom_nay).or_else(|| ngay(t.wYear + 1, m, d)),
            }
        };
        match f(i) {
            "hom" if f(i + 1) == "nay" => { dau_ngay = Some(hom_nay); lay(i, i + 2, &mut dung); }
            "nay" if i > 0 && ["sang", "trua", "chieu", "toi", "dem"].contains(&f(i - 1)) => { dau_ngay = Some(hom_nay); lay(i, i + 1, &mut dung); }
            "mai" if g(i) == "mai" && (i == 0 || !tu[i].0.starts_with('M')) => { dau_ngay = Some(hom_nay + NGAY); lay(i - lui, i + 1, &mut dung); }
            "ngay" if matches!(f(i + 1), "kia" | "mot") => { dau_ngay = Some(hom_nay + 2 * NGAY); lay(i, i + 2, &mut dung); }
            "thu" if g(i) != "thu" || so(i + 1).is_some() || gio.is_some() => if let Some(k) = thu_may(f(i + 1)) {
                let mut cach = (k - 1 - thu_nay).rem_euclid(7);
                let mut j = i + 2;
                if f(j) == "tuan" && f(j + 1) == "sau" { cach = 7 - thu_nay + k - 1; j += 2; } else if f(j) == "tuan" && f(j + 1) == "nay" { j += 2; }
                theo_thu = Some(hom_nay + cach * NGAY);
                lay(i, j, &mut dung);
            },
            "chu" if f(i + 1) == "nhat" => { theo_thu = Some(hom_nay + (6 - thu_nay) * NGAY); lay(i, i + 2, &mut dung); }
            "ngay" if so(i + 1).is_some() && !dung[i + 1] && !(i > 0 && matches!(f(i - 1), "moi" | "hang")) => {
                let d = so(i + 1)?;
                if f(i + 2) == "thang" && so(i + 3).is_some() {
                    dau_ngay = Some(tim_ngay(d, so(i + 3)?, None)?);
                    lay(i, i + 4, &mut dung);
                } else {
                    let t = tach(nay);
                    let sau = if t.wMonth == 12 { (t.wYear + 1, 1) } else { (t.wYear, t.wMonth + 1) };
                    let d = u16::try_from(d).ok()?;
                    dau_ngay = Some(ngay(t.wYear, t.wMonth, d).filter(|x| *x >= hom_nay).or_else(|| ngay(sau.0, sau.1, d))?);
                    lay(i, i + 2, &mut dung);
                }
            }
            s => if let Some((d, m, y)) = ngay_thang(s) { dau_ngay = Some(tim_ngay(d, m, y)?); lay(i - lui, i + 1, &mut dung); },
        }
    }
    // lặp lại
    for i in 0..n {
        let hang = matches!(f(i), "moi" | "hang");
        if !hang { continue; }
        if f(i + 1) == "ngay" && !dung[i + 1] { lap = Lap::Ngay; lay(i, i + 2, &mut dung); }
        else if f(i + 1) == "tuan" { lap = Lap::Tuan; lay(i, i + 2, &mut dung); }
        else if ["sang", "trua", "chieu", "toi", "dem"].contains(&f(i + 1)) { lap = Lap::Ngay; lay(i, i + 1, &mut dung); }
        else if theo_thu.is_some() && dung.get(i + 1) == Some(&true) { lap = Lap::Tuan; lay(i, i + 1, &mut dung); }
    }
    // buổi: chỉ tính khi đứng cạnh giờ, ngày hoặc chữ "mỗi" ("mua đồ ăn sáng" thì không phải)
    for i in 0..n {
        if dung[i] { continue; }
        let b = match (f(i), g(i).as_str()) {
            ("sang", "sáng" | "sang") => Buoi::Sang, ("trua", _) => Buoi::Trua, ("chieu", _) => Buoi::Chieu,
            ("toi", "tối" | "toi") => Buoi::Toi, ("dem", "đêm" | "dem") => Buoi::Dem, _ => continue,
        };
        // "nhac toi mai 8 gio" gõ không dấu: "toi" ngay sau "nhac" là "tôi"
        if g(i) == "toi" && i > 0 && f(i - 1) == "nhac" { continue; }
        if (i > 0 && dung[i - 1]) || dung.get(i + 1) == Some(&true) { buoi = Some(b); lay(i, i + 1, &mut dung); break; }
    }
    if gio.is_none() && buoi.is_none() && dau_ngay.is_none() && theo_thu.is_none() && lap == Lap::Khong { return None; }

    let (mut h, m) = gio.unwrap_or((match buoi { Some(Buoi::Trua) => 12, Some(Buoi::Chieu) => 15, Some(Buoi::Toi) => 20, Some(Buoi::Dem) => 22, _ => 8 }, 0));
    if gio.is_some() {
        match buoi {
            Some(Buoi::Chieu | Buoi::Toi) if h < 12 => h += 12,
            Some(Buoi::Trua) if h <= 3 => h += 12,
            Some(Buoi::Dem) if (6..12).contains(&h) => h += 12,
            Some(Buoi::Dem) if h == 12 => h = 24,
            // "nhắc tôi 8 giờ" lúc 5 giờ chiều: ý là 8 giờ tối nay
            None if dau_ngay.is_none() && theo_thu.is_none() && lap == Lap::Khong && (1..12).contains(&h) && hom_nay + h * 3600 + m * 60 <= nay && hom_nay + (h + 12) * 3600 + m * 60 > nay => h += 12,
            _ => {}
        }
    }
    let trong_ngay = h * 3600 + m * 60;
    let moc = match (dau_ngay, theo_thu) {
        (Some(d), _) => { let x = d + trong_ngay; if lap == Lap::Ngay && x <= nay { x + NGAY } else { x } }
        (_, Some(d)) => { let x = d + trong_ngay; if x <= nay { x + 7 * NGAY } else { x } }
        _ => { let x = hom_nay + trong_ngay; if x <= nay { x + NGAY } else { x } }
    };
    Some(Nhac { moc, lap, loi: loi_nhac(tu, &dung) })
}

/// Cắt câu gọi ở đầu ("nhắc tôi", "đặt báo thức"...) và một chữ nối, không đụng tới chữ của lời nhắc ("bảo vệ đồ án", "đặt lịch khám").
pub fn bo_dau_cau<T>(con: &mut Vec<T>, chu: impl Fn(&T) -> &str) {
    for c in ["dat bao thuc", "bao thuc", "hen gio", "dat gio", "dem nguoc", "nhac toi", "nhac minh", "nhac"] {
        let n = c.split(' ').count();
        if con.len() >= n && con[..n].iter().map(|x| chu(x).trim_end_matches(',')).eq(c.split(' ')) { con.drain(..n); break; }
    }
    while con.first().is_some_and(|x| ["vao", "luc", "rang", "la", "viec", "de"].contains(&chu(x).trim_end_matches(','))) { con.remove(0); }
}

/// Phần chữ còn lại sau khi bỏ mốc thời gian và lời đệm.
fn loi_nhac(tu: &[Tu], dung: &[bool]) -> String {
    let mut con: Vec<&Tu> = tu.iter().enumerate().filter(|(i, t)| !dung[*i] && !(matches!(t.1.as_str(), "vao" | "luc") && dung.get(i + 1) == Some(&true))).map(|x| x.1).collect();
    bo_dau_cau(&mut con, |t| t.1.as_str());
    con.iter().map(|t| t.0).collect::<Vec<_>>().join(" ").trim_matches([',', ' ', ':']).to_string()
}

fn noi_cat() -> Option<PathBuf> { Some(std::env::current_exe().ok()?.with_file_name("nhac-viec.json")) }

pub fn doc_chuoi(s: &str) -> Vec<Nhac> {
    let v: Value = serde_json::from_str(s).unwrap_or_default();
    v.as_array().into_iter().flatten().filter_map(|x| Some(Nhac {
        moc: x["moc"].as_i64()?,
        lap: match x["lap"].as_str() { Some("ngay") => Lap::Ngay, Some("tuan") => Lap::Tuan, _ => Lap::Khong },
        loi: x["loi"].as_str()?.to_string(),
    })).collect()
}

pub fn ra_chuoi(ds: &[Nhac]) -> String {
    let v: Vec<Value> = ds.iter().map(|n| json!({ "moc": n.moc, "lap": match n.lap { Lap::Khong => "", Lap::Ngay => "ngay", Lap::Tuan => "tuan" }, "loi": n.loi })).collect();
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

pub fn tai() -> Vec<Nhac> { noi_cat().and_then(|p| std::fs::read_to_string(p).ok()).map(|s| doc_chuoi(&s)).unwrap_or_default() }

/// Ghi ra file tạm rồi đổi tên, để mất điện giữa chừng không hỏng danh sách.
pub fn cat(ds: &[Nhac]) -> std::io::Result<()> {
    let p = noi_cat().ok_or(std::io::ErrorKind::NotFound)?;
    let tam = p.with_extension("tam");
    std::fs::write(&tam, ra_chuoi(ds))?;
    std::fs::rename(tam, p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::he::fold;
    // thứ tư 23/12/2026, 17:50
    fn luc() -> i64 { ngay(2026, 12, 23).unwrap() + 17 * 3600 + 50 * 60 }
    fn d(c: &str) -> (String, Lap, String) {
        let tu: Vec<Tu> = c.split_whitespace().map(|t| (t, fold(t))).collect();
        let n = doc_cau(&tu, luc()).unwrap_or_else(|| panic!("không hiểu: {c}"));
        let t = tach(n.moc);
        (format!("{}/{} {}:{:02}", t.wDay, t.wMonth, t.wHour, t.wMinute), n.lap, n.loi)
    }
    fn mot(c: &str, moc: &str, loi: &str) { assert_eq!(d(c), (moc.into(), Lap::Khong, loi.into()), "{c}"); }

    #[test]
    fn gio_trong_ngay() {
        mot("nhắc tôi 8 giờ tối nộp bài", "23/12 20:00", "nộp bài");
        mot("nhắc tôi 8 giờ nộp bài", "23/12 20:00", "nộp bài");
        mot("nhắc tôi lúc 20h30 gọi cho mẹ", "23/12 20:30", "gọi cho mẹ");
        mot("nhắc mình 7h sáng tập thể dục", "24/12 7:00", "tập thể dục");
        mot("nhắc tôi 9 giờ rưỡi tối uống thuốc", "23/12 21:30", "uống thuốc");
        mot("nhac toi 8 gio toi nop bai", "23/12 20:00", "nop bai");
        mot("nhắc tôi tối nay học bài", "23/12 20:00", "học bài");
        mot("nhắc tôi 12 giờ đêm tắt máy", "24/12 0:00", "tắt máy");
        mot("nhắc tôi 21:15 xem phim", "23/12 21:15", "xem phim");
        mot("nhắc tôi 21h đặt lịch khám", "23/12 21:00", "đặt lịch khám");
    }
    #[test]
    fn ngay_khac() {
        mot("nhắc tôi mai 8 giờ nộp báo cáo", "24/12 8:00", "nộp báo cáo");
        mot("mai nhắc tôi nộp báo cáo", "24/12 8:00", "nộp báo cáo");
        mot("nhac toi mai 8 gio nop bao cao", "24/12 8:00", "nop bao cao");
        mot("nhắc tôi 2 giờ chiều mai họp nhóm", "24/12 14:00", "họp nhóm");
        mot("nhắc tôi sáng mai mua đồ ăn sáng", "24/12 8:00", "mua đồ ăn sáng");
        mot("nhắc tôi thứ sáu 14h30 bảo vệ đồ án", "25/12 14:30", "bảo vệ đồ án");
        mot("nhắc tôi 9h thứ hai tuần sau gặp thầy", "28/12 9:00", "gặp thầy");
        mot("nhắc tôi chủ nhật 9 giờ dọn phòng", "27/12 9:00", "dọn phòng");
        mot("nhắc tôi thứ tư 9 giờ đi khám", "30/12 9:00", "đi khám");
        mot("nhắc tôi ngày 25/12 lúc 9h chúc giáng sinh", "25/12 9:00", "chúc giáng sinh");
        mot("nhắc tôi 5/1 đóng tiền nhà", "5/1 8:00", "đóng tiền nhà");
        mot("nhắc tôi ngày 3 tháng 1 trả sách", "3/1 8:00", "trả sách");
        mot("nhắc tôi ngày 20 đóng học phí", "20/1 8:00", "đóng học phí");
        assert_eq!(tach(doc_cau(&[("5/1", "5/1".into())], luc()).unwrap().moc).wYear, 2027);
    }
    #[test]
    fn lap_lai() {
        assert_eq!(d("nhắc tôi mỗi ngày 7 giờ uống vitamin"), ("24/12 7:00".into(), Lap::Ngay, "uống vitamin".into()));
        assert_eq!(d("nhắc tôi mỗi tối 9 giờ đọc sách"), ("23/12 21:00".into(), Lap::Ngay, "đọc sách".into()));
        assert_eq!(d("nhắc tôi mỗi thứ hai 8h họp nhóm"), ("28/12 8:00".into(), Lap::Tuan, "họp nhóm".into()));
        let n = Nhac { moc: luc(), lap: Lap::Ngay, loi: "x".into() };
        assert_eq!(n.ke_tiep(luc()).unwrap().moc, luc() + NGAY);
        assert_eq!(n.ke_tiep(luc() + 3 * NGAY + 5).unwrap().moc, luc() + 4 * NGAY); // tắt máy ba hôm: không dồn lời nhắc
        assert!(Nhac { lap: Lap::Khong, ..n }.ke_tiep(luc()).is_none());
    }
    #[test]
    fn khong_phai_moc() {
        for c in ["nhắc tôi uống nước", "nhắc tôi gửi mail cho Mai", "nhắc tôi mua 3 quyển vở"] {
            let tu: Vec<Tu> = c.split_whitespace().map(|t| (t, fold(t))).collect();
            assert_eq!(doc_cau(&tu, luc()), None, "{c}");
        }
        assert!(ngay(2026, 2, 31).is_none());
    }
    #[test]
    fn cat_va_doc() {
        let ds = vec![Nhac { moc: luc(), lap: Lap::Tuan, loi: "họp \"nhóm\"".into() }, Nhac { moc: 5, lap: Lap::Khong, loi: "".into() }];
        assert_eq!(doc_chuoi(&ra_chuoi(&ds)), ds);
        assert!(doc_chuoi("hỏng{").is_empty());
        assert_eq!(doc_moc(luc() + 3 * 3600, luc()), "20:50 hôm nay");
        assert_eq!(doc_moc(luc() + 2 * NGAY, luc()), "17:50 thứ sáu, 25/12");
    }
}
