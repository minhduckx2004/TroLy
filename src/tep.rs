//! Tìm file (theo tên, và theo nội dung nhờ chỉ mục có sẵn của Windows) và lấy chữ trong tài liệu. Mọi thứ ở đây chạy trên máy.
use crate::he::fold;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use windows::core::*;
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::Storage::IndexServer::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::PropertiesSystem::IInitializeWithStream;
use windows::Win32::UI::Shell::SHCreateStreamOnFileEx;

const TAI_LIEU: &[&str] = &["docx", "doc", "pdf", "pptx", "ppt", "xlsx", "xls", "txt", "md", "tex", "rtf", "csv"];
const CHU_THUONG: &[&str] = &["txt", "md", "csv", "tex", "log", "json", "srt", "py", "js", "ts", "rs", "c", "cpp", "h", "java", "cs", "sql", "css", "xml", "yaml", "yml", "toml", "ini"];
const QUA_LOC: &[&str] = &["docx", "doc", "docm", "pdf", "pptx", "ppt", "xlsx", "xls", "rtf", "html", "htm", "odt"];
/// Thư mục không bao giờ chứa tài liệu của người dùng, bỏ qua cho nhanh.
const BO_QUA: &[&str] = &["node_modules", "target", "venv", "env", "__pycache__", "site-packages", "dist", "build", "windows", "program files", "program files (x86)",
    "programdata", "appdata", "system volume information", "steamlibrary", "riot games", "ldplayer", "nvidia", "npm-cache", "pip-cache", "rust", "vendor", "boot"];
const LOC_PDF: GUID = GUID::from_u128(0x6C337B26_3E38_4F98_813B_FBA18BAB64F5); // Reader Search Handler, có sẵn từ Windows 8
pub const TOI_DA_CHU: usize = 60_000;

/// Loại file người dùng gọi tên: ("file word ...") -> đuôi.
pub const LOAI: &[(&str, &[&str])] = &[
    ("word", &["docx", "doc", "docm"]), ("docx", &["docx"]), ("pdf", &["pdf"]), ("excel", &["xlsx", "xls", "csv"]), ("powerpoint", &["pptx", "ppt"]), ("slide", &["pptx", "ppt", "pdf"]),
    ("anh", &["jpg", "jpeg", "png", "webp", "heic", "gif", "bmp"]), ("video", &["mp4", "mkv", "mov", "avi", "webm"]), ("nhac", &["mp3", "flac", "wav", "m4a"]), ("nen", &["zip", "rar", "7z"]),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Tep { pub duong: PathBuf, pub trong: bool, thu_muc: bool, diem: i32 }

impl Tep {
    pub fn ten(&self) -> String { ten(&self.duong) }
    /// "Downloads, 21/12/2026" kèm lý do khi tìm thấy nhờ nội dung.
    pub fn phu(&self) -> String {
        let cha = self.duong.parent().map(ten).unwrap_or_default();
        if self.thu_muc { return format!("Thư mục trong {cha}"); }
        let luc = sua_luc(&self.duong).map(|t| format!(", sửa {t}")).unwrap_or_default();
        format!("{cha}{luc}{}", if self.trong { ", có trong nội dung" } else { "" })
    }
    pub fn doc_duoc(&self) -> bool { !self.thu_muc && doc_duoc(&self.duong) }
}

pub fn ten(p: &Path) -> String { p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned()) }

fn duoi(p: &Path) -> String { p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }

pub fn doc_duoc(p: &Path) -> bool { let d = duoi(p); CHU_THUONG.contains(&d.as_str()) || QUA_LOC.contains(&d.as_str()) }

fn sua_luc(p: &Path) -> Option<String> {
    let d = std::fs::metadata(p).ok()?.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs() as i64;
    let t = crate::nhac::tach(d + 11_644_473_600 + 7 * 3600); // từ mốc 1970 (giờ quốc tế) sang mốc 1601 theo giờ Việt Nam
    Some(format!("{}/{}/{}", t.wDay, t.wMonth, t.wYear))
}

fn bo_qua(ten: &str) -> bool { ten.starts_with(['.', '$', '~']) || BO_QUA.contains(&ten.to_lowercase().as_str()) }

/// Điểm khớp giữa tên file và từ cần tìm (đều đã bỏ dấu); 0 là không khớp.
fn diem_ten(ten: &str, can: &str) -> i32 {
    if can.is_empty() { return 0; }
    let sach = |s: &str| s.split(|c: char| !c.is_alphanumeric()).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ");
    let (t, c) = (sach(ten), sach(can));
    if c.is_empty() { 0 } else if t == c { 120 } else if format!(" {t} ").contains(&format!(" {c} ")) { 100 }
    else if c.split(' ').all(|w| t.split(' ').any(|x| x.starts_with(w))) { 80 } else { 0 }
}

fn noi_tim() -> Vec<PathBuf> {
    let mut ra = Vec::new();
    if let Some(nha) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        ra.extend(["Desktop", "Downloads", "Documents", "OneDrive", "Pictures", "Videos", "Music"].iter().map(|x| nha.join(x)).filter(|p| p.is_dir()));
    }
    let win = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()).to_uppercase();
    for c in 'C'..='Z' {
        let goc = format!("{c}:\\");
        if !win.starts_with(c) && unsafe { GetDriveTypeW(&HSTRING::from(&goc)) } == 3 { ra.push(goc.into()); } // 3: ổ gắn trong máy
    }
    ra
}

/// Đi từ nông tới sâu trong `goc`, dừng khi hết giờ.
fn tim_ten(goc: Vec<PathBuf>, can: &str, loai: &[&str], han: Instant) -> Vec<Tep> {
    let can = fold(can);
    let mut cho: VecDeque<(PathBuf, u32)> = goc.into_iter().map(|p| (p, 0)).collect();
    let mut ra: Vec<Tep> = Vec::new();
    while let Some((d, sau)) = cho.pop_front() {
        if Instant::now() > han || ra.len() > 400 { break; }
        let mut con = Vec::new();
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let Ok(k) = e.file_type() else { continue };
            let t = e.file_name().to_string_lossy().into_owned();
            if k.is_symlink() || bo_qua(&t) { continue; }
            if k.is_dir() {
                let diem = if loai.is_empty() { diem_ten(&fold(&t), &can) } else { 0 };
                if diem >= 100 { ra.push(Tep { duong: e.path(), trong: false, thu_muc: true, diem: diem - sau as i32 }); }
                if sau < 9 { con.push((e.path(), sau + 1)); }
                continue;
            }
            let p = e.path();
            let x = duoi(&p);
            if !loai.is_empty() && !loai.contains(&x.as_str()) { continue; }
            let than = fold(&p.file_stem().unwrap_or_default().to_string_lossy());
            let diem = diem_ten(&than, &can).max(diem_ten(&fold(&t), &can));
            if diem > 0 { ra.push(Tep { duong: p, trong: false, thu_muc: false, diem: diem - sau as i32 + if TAI_LIEU.contains(&x.as_str()) { 12 } else { 0 } }); }
        }
        if con.len() <= 1000 { cho.extend(con); } // nhiều hơn thế là kho dữ liệu máy tạo ra, không phải chỗ người ta cất tài liệu
    }
    ra
}

fn goi(d: &IDispatch, ten: &str, kieu: DISPATCH_FLAGS, mut ts: Vec<VARIANT>) -> Result<VARIANT> {
    unsafe {
        let t = HSTRING::from(ten);
        let (mut id, mut ra) = (0, VARIANT::default());
        d.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(t.as_ptr()), 1, 0, &mut id)?;
        ts.reverse();
        let p = DISPPARAMS { rgvarg: ts.as_mut_ptr(), cArgs: ts.len() as u32, ..Default::default() };
        d.Invoke(id, &GUID::zeroed(), 0, kieu, &p, Some(&mut ra), None, None)?;
        Ok(ra)
    }
}

/// Chỉ giữ chữ và số để câu truy vấn không bị chèn lệnh.
fn tu_khoa(q: &str) -> Vec<String> {
    q.split(|c: char| !c.is_alphanumeric()).filter(|x| !x.is_empty()).take(12).map(str::to_string).collect()
}

fn cau_truy_van(tu: &[String], loai: &[&str], lien: bool) -> String {
    let chu = if lien { format!("\"{}\"", tu.join(" ")) } else { tu.iter().map(|t| format!("\"{t}\"")).collect::<Vec<_>>().join(" AND ") };
    let loai = if loai.is_empty() { TAI_LIEU } else { loai };
    let loai: Vec<String> = loai.iter().map(|x| format!("System.FileExtension='.{x}'")).collect();
    format!("SELECT TOP 60 System.ItemPathDisplay FROM SystemIndex WHERE SCOPE='file:' AND ({}) AND CONTAINS(System.Search.Contents,'{chu}') ORDER BY System.Search.Rank DESC", loai.join(" OR "))
}

fn hoi_chi_muc(sql: &str) -> Result<Vec<PathBuf>> {
    unsafe {
        let kn: IDispatch = CoCreateInstance(&CLSIDFromProgID(w!("ADODB.Connection"))?, None, CLSCTX_INPROC_SERVER)?;
        goi(&kn, "Open", DISPATCH_METHOD, vec!["Provider=Search.CollatorDSO;Extended Properties='Application=Windows';".into()])?;
        let bang = IDispatch::try_from(&goi(&kn, "Execute", DISPATCH_METHOD, vec![sql.into()])?)?;
        let mut ra = Vec::new();
        while !bool::try_from(&goi(&bang, "EOF", DISPATCH_PROPERTYGET, vec![])?)? {
            let cot = IDispatch::try_from(&goi(&bang, "Fields", DISPATCH_PROPERTYGET, vec![])?)?;
            let o = IDispatch::try_from(&goi(&cot, "Item", DISPATCH_PROPERTYGET, vec![0i32.into()])?)?;
            if let Ok(s) = BSTR::try_from(&goi(&o, "Value", DISPATCH_PROPERTYGET, vec![])?) { ra.push(PathBuf::from(String::from_utf16_lossy(&s))); }
            goi(&bang, "MoveNext", DISPATCH_METHOD, vec![])?;
        }
        let _ = goi(&kn, "Close", DISPATCH_METHOD, vec![]);
        Ok(ra)
    }
}

fn tim_noi_dung(q: &str, loai: &[&str]) -> Vec<Tep> {
    let tu = tu_khoa(q);
    if tu.is_empty() { return vec![]; }
    let mut ra: Vec<Tep> = Vec::new();
    for (lien, diem) in [(true, 70), (false, 45)] {
        for p in hoi_chi_muc(&cau_truy_van(&tu, loai, lien)).unwrap_or_default() {
            if ra.iter().any(|t| t.duong == p) || p.components().any(|c| bo_qua(&c.as_os_str().to_string_lossy())) { continue; }
            let lui = ra.len() as i32;
            ra.push(Tep { duong: p, trong: true, thu_muc: false, diem: diem - lui.min(20) });
        }
        if tu.len() == 1 || ra.len() >= 4 { break; }
    }
    ra
}

/// Tìm cả theo tên lẫn nội dung, tốt nhất xếp trước. Gọi trong luồng phụ đã mở COM.
pub fn tim(q: &str, loai: &[&str]) -> Vec<Tep> {
    let mut ra = tim_ten(noi_tim(), q, loai, Instant::now() + Duration::from_secs(4));
    for t in tim_noi_dung(q, loai) {
        match ra.iter_mut().find(|x| x.duong == t.duong) { Some(x) => { x.trong = true; x.diem += 10; } None => ra.push(t) }
    }
    let nay = SystemTime::now();
    for t in &mut ra { // cùng độ khớp thì file mới sửa đứng trước
        let tuoi = std::fs::metadata(&t.duong).ok().and_then(|m| m.modified().ok()).and_then(|m| nay.duration_since(m).ok()).map_or(9999, |d| d.as_secs() / 86_400);
        t.diem += match tuoi { 0..=7 => 8, 8..=60 => 4, _ => 0 };
    }
    ra.sort_by_key(|t| std::cmp::Reverse(t.diem));
    ra.dedup_by(|a, b| a.duong == b.duong);
    ra.truncate(5);
    ra
}

/// Câu "tóm tắt file X" chỉ tự chạy khi đúng một file mang tên đó; còn lại để người dùng chọn.
pub fn chac_chan(ds: &[Tep]) -> Option<PathBuf> {
    let ro: Vec<&Tep> = ds.iter().filter(|t| t.diem >= 90 && t.doc_duoc()).collect();
    if let [t] = ro[..] { Some(t.duong.clone()) } else { None }
}

/// File trông như chứa mật khẩu hoặc khoá: không bao giờ gửi đi.
pub fn bi_mat(p: &Path) -> bool {
    let (t, d) = (fold(&ten(p)), duoi(p));
    // "mat-khau", "api_key", "client.secret" đều quy về các từ cách nhau một dấu cách
    let tu = format!(" {} ", t.split(|c: char| !c.is_alphanumeric()).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" "));
    t.starts_with(".env") || t.starts_with("id_rsa") || t.starts_with("id_ed25519") || ["pem", "key", "pfx", "p12", "kdbx", "env", "ppk"].contains(&d.as_str())
        || [" password", " passwd", " mat khau", " matkhau", " mk ", " secret", " credential", " api key", " apikey", " private key", " recovery", " token ", " tokens "].iter().any(|x| tu.contains(x))
}

/// Lấy chữ trong tài liệu: (chữ, có bị cắt bớt không).
pub fn doc_chu(p: &Path) -> std::result::Result<(String, bool), String> {
    if bi_mat(p) { return Err("File này có vẻ chứa mật khẩu hoặc khoá nên tôi không đọc và không gửi đi.".into()); }
    if !p.is_file() { return Err("Không thấy file đó nữa, có thể đã bị đổi chỗ.".into()); }
    let d = duoi(p);
    let chu = if CHU_THUONG.contains(&d.as_str()) {
        if std::fs::metadata(p).is_ok_and(|m| m.len() > 20_000_000) { return Err("File chữ này quá lớn.".into()); }
        giai_ma(&std::fs::read(p).map_err(|e| format!("Không đọc được file: {e}"))?)
    } else if QUA_LOC.contains(&d.as_str()) {
        qua_bo_loc(p).map_err(|e| format!("Không đọc được file này (mã {:08X}). Có thể file bị hỏng, có mật khẩu, hoặc đang bị khoá.", e.code().0))?
    } else { return Err("Tôi mới đọc được Word, PDF, Excel, PowerPoint và file chữ.".into()) };
    let chu = gon(&chu);
    if chu.chars().filter(|c| c.is_alphanumeric()).count() < 20 { return Err("File này gần như không có chữ để đọc. Nếu là bản scan thì tôi chưa đọc được.".into()); }
    let dai = chu.chars().count() > TOI_DA_CHU;
    Ok((if dai { chu.chars().take(TOI_DA_CHU).collect() } else { chu }, dai))
}

fn giai_ma(b: &[u8]) -> String {
    let hai = |f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|x| f([x[0], x[1]])).collect::<Vec<_>>());
    match b {
        [0xff, 0xfe, ..] => hai(u16::from_le_bytes), [0xfe, 0xff, ..] => hai(u16::from_be_bytes),
        _ => String::from_utf8_lossy(b.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(b)).into_owned(),
    }
}

/// Gộp khoảng trắng và dòng trống thừa.
fn gon(s: &str) -> String {
    s.split(['\n', '\r', '\u{2029}']).map(|d| d.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|d| !d.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Bộ lọc chữ có sẵn của Windows (chính thứ mà ô tìm kiếm Windows dùng).
fn qua_bo_loc(p: &Path) -> Result<String> {
    unsafe {
        let loc: IFilter = if duoi(p) == "pdf" { // bộ lọc PDF của Windows chỉ nhận dòng dữ liệu, không nhận đường dẫn
            let loc: IFilter = CoCreateInstance(&LOC_PDF, None, CLSCTX_INPROC_SERVER)?;
            let dong = SHCreateStreamOnFileEx(&HSTRING::from(p.as_os_str()), (STGM_READ | STGM_SHARE_DENY_NONE).0, 0, false, None)?;
            loc.cast::<IInitializeWithStream>()?.Initialize(&dong, STGM_READ.0)?;
            loc
        } else {
            let mut tho = std::ptr::null_mut();
            LoadIFilter(&HSTRING::from(p.as_os_str()), None, &mut tho)?;
            IUnknown::from_raw(tho).cast()?
        };
        let co = (IFILTER_INIT_CANON_PARAGRAPHS.0 | IFILTER_INIT_CANON_SPACES.0 | IFILTER_INIT_CANON_HYPHENS.0) as u32;
        let mut f = 0;
        HRESULT(loc.Init(co, &[], &mut f)).ok()?;
        let (mut ra, mut hong, han) = (String::new(), 0, Instant::now() + Duration::from_secs(25));
        while ra.len() < TOI_DA_CHU * 4 && Instant::now() < han {
            let mut k = STAT_CHUNK::default();
            let h = loc.GetChunk(&mut k);
            if h == 0x80041700u32 as i32 { break; } // hết
            if h < 0 { hong += 1; if hong > 60 { break; } continue; }
            if k.flags.0 & CHUNK_TEXT.0 == 0 { continue; }
            ra.push(if k.breakType.0 >= 2 { '\n' } else if k.breakType.0 == 1 { ' ' } else { '\u{200b}' });
            loop {
                let (mut n, mut b) = (4096u32, vec![0u16; 4100]);
                let h = loc.GetText(&mut n, PWSTR(b.as_mut_ptr()));
                if h < 0 { break; }
                ra.push_str(&String::from_utf16_lossy(&b[..(n as usize).min(4096)]).replace('\0', ""));
                if h == 0x41709 { break; } // mẩu cuối
            }
        }
        Ok(ra.replace('\u{200b}', ""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn thu() -> PathBuf {
        let d = std::env::temp_dir().join(format!("troly-thu-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sau").join("node_modules")).unwrap();
        d
    }
    #[test]
    fn khop_ten() {
        assert_eq!(diem_ten("ha tinh - de", "ha tinh"), 100);
        assert_eq!(diem_ten("ha tinh", "ha tinh"), 120);
        assert_eq!(diem_ten("bao-cao_sentinel", "sentinel bao"), 80);
        assert_eq!(diem_ten("nha thinh", "ha tinh"), 0);
        assert_eq!(diem_ten("abc", ""), 0);
    }
    #[test]
    fn di_tim() {
        let d = thu();
        for f in ["Đề Hà Tĩnh.docx", "sau/ha tinh cu.pdf", "sau/node_modules/hà tĩnh.txt", "khác.txt"] { std::fs::write(d.join(f), "x").unwrap(); }
        let han = Instant::now() + Duration::from_secs(5);
        let mut r: Vec<String> = tim_ten(vec![d.clone()], "hà tĩnh", &[], han).iter().map(Tep::ten).collect();
        r.sort();
        assert_eq!(r, ["ha tinh cu.pdf", "Đề Hà Tĩnh.docx"]);
        assert_eq!(tim_ten(vec![d.clone()], "ha tinh", &["pdf"], han).len(), 1);
    }
    #[test]
    fn cau_hoi_khong_chen_duoc() {
        let s = cau_truy_van(&tu_khoa("a' OR 1=1 --\" \"burn"), &[], true);
        assert!(s.contains("\"a OR 1 1 burn\"") && s.matches('\'').count() % 2 == 0, "{s}");
    }
    #[test]
    fn giu_bi_mat() {
        for t in [".env", "settings.env", "khoa.pem", "Mật khẩu wifi.txt", "mat-khau-thu.txt", "MatKhau.docx", "client_secret.json", "api-key.txt", "github_token.txt", "Passwords.xlsx", "id_rsa"] { assert!(bi_mat(Path::new(t)), "{t}"); }
        assert!(!bi_mat(Path::new("Hà Tĩnh - Đề.docx")) && !bi_mat(Path::new("keynote.pdf")) && !bi_mat(Path::new("tokenizer.pdf")));
        let p = thu().join(".env");
        std::fs::write(&p, "KHOA=abcdefghijklmnopqrstuvwxyz").unwrap();
        assert!(doc_chu(&p).is_err());
    }
    #[test]
    fn doc_file_chu() {
        let p = thu().join("ghi chu.txt");
        std::fs::write(&p, "\u{feff}Dòng một có   nhiều khoảng trắng\r\n\r\n\r\nDòng hai").unwrap();
        assert_eq!(doc_chu(&p).unwrap(), ("Dòng một có nhiều khoảng trắng\nDòng hai".into(), false));
        std::fs::write(&p, "a ".repeat(TOI_DA_CHU)).unwrap();
        let (c, dai) = doc_chu(&p).unwrap();
        assert!(dai && c.chars().count() == TOI_DA_CHU);
        assert!(doc_chu(Path::new("khong-co.txt")).is_err() && doc_chu(&thu().join("x.exe")).is_err());
    }
    /// Đọc file thật do người gọi chỉ định: TROLY_THU="C:\a.docx|C:\b.pdf"
    #[test]
    fn doc_file_that() {
        let Ok(ds) = std::env::var("TROLY_THU") else { return };
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
        for p in ds.split('|') {
            let t = Instant::now();
            let r = doc_chu(Path::new(p));
            println!("{p}: {:?} ms, {}", t.elapsed().as_millis(), match &r { Ok((c, d)) => format!("{} chữ, cắt={d}: {}", c.chars().count(), c.chars().take(160).collect::<String>().replace('\n', " / ")), Err(e) => e.clone() });
            assert!(r.is_ok());
        }
    }
    #[test]
    fn tim_that() {
        let Ok(q) = std::env::var("TROLY_TIM") else { return };
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
        for q in q.split('|') {
            let t = Instant::now();
            let r = tim(q, &[]);
            println!("== {q}: {} ms", t.elapsed().as_millis());
            for x in &r { println!("  {} | {} | {}", x.diem, x.ten(), x.phu()); }
        }
    }
}
