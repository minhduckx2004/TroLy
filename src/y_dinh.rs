//! Hiểu câu lệnh tiếng Việt (có dấu hay không đều được) ngay trên máy: không mạng, không AI.
//! Chỉ quyết định việc cần làm; làm thật nằm ở `he.rs`.
use crate::he::fold;
use crate::{nhac, tep};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum Viec {
    Mo(String),          // ứng dụng, thư mục, trang cài đặt
    Web(String),         // địa chỉ http(s), mở bằng Cốc Cốc
    Phim(Phim, u8),      // bấm phím âm lượng / nhạc, số lần
    KhoaMay,
    Ngu,
    TatMay,
    KhoiDongLai,
    HenGio(u32, String), // giây, lời nhắc
    HoiClaude(String),
    TimTep { q: String, loai: &'static [&'static str], tom_tat: bool },
    MoTep(PathBuf),
    ChiTep(PathBuf),     // mở thư mục chứa file và chọn sẵn file
    TomTat(PathBuf),
    BoTep,               // thôi hỏi về tài liệu đang mở
    Nhac(nhac::Nhac),
    DsNhac,
    XoaNhac(Option<usize>), // số thứ tự từ 1; None là xoá hết
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phim { To, Nho, Cam, PhatDung, BaiSau, BaiTruoc }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dap {
    pub chu: String,
    pub viec: Option<Viec>,
    pub nut: Vec<(String, Viec)>, // các lựa chọn bấm được
}

fn lam(chu: impl Into<String>, viec: Viec) -> Dap {
    Dap { chu: chu.into(), viec: Some(viec), nut: vec![] }
}

/// (tên và cách gọi khác, trang chủ, địa chỉ tìm kiếm trong trang)
const TRANG: &[(&[&str], &str, &str)] = &[
    (&["Facebook", "fb", "face", "phay búc"], "https://www.facebook.com/", "https://www.facebook.com/search/top?q="),
    (&["Messenger", "mess"], "https://www.messenger.com/", ""),
    (&["YouTube", "yt", "youtobe", "du túp"], "https://www.youtube.com/", "https://www.youtube.com/results?search_query="),
    (&["Google", "gg"], "https://www.google.com/", "https://www.google.com/search?q="),
    (&["Gmail", "mail", "email", "hộp thư"], "https://mail.google.com/", "https://mail.google.com/mail/u/0/#search/"),
    (&["Google Drive", "drive"], "https://drive.google.com/", "https://drive.google.com/drive/search?q="),
    (&["Google Docs", "docs"], "https://docs.google.com/document/", ""),
    (&["Google Sheets", "sheets", "trang tính"], "https://docs.google.com/spreadsheets/", ""),
    (&["Google Dịch", "google translate", "translate"], "https://translate.google.com/?sl=auto&tl=vi", "https://translate.google.com/?sl=auto&tl=vi&text="),
    (&["Google Maps", "maps", "bản đồ", "map"], "https://www.google.com/maps", "https://www.google.com/maps/search/"),
    (&["Google Lịch", "lịch", "calendar"], "https://calendar.google.com/", ""),
    (&["Google Classroom", "classroom"], "https://classroom.google.com/", ""),
    (&["Google Meet", "meet"], "https://meet.google.com/", ""),
    (&["Zalo Web", "zalo"], "https://chat.zalo.me/", ""),
    (&["TikTok", "tóp tóp"], "https://www.tiktok.com/", "https://www.tiktok.com/search?q="),
    (&["Instagram", "ig", "insta"], "https://www.instagram.com/", ""),
    (&["Threads"], "https://www.threads.net/", ""),
    (&["ChatGPT", "gpt"], "https://chatgpt.com/", ""),
    (&["Claude", "claude ai"], "https://claude.ai/", ""),
    (&["Gemini"], "https://gemini.google.com/", ""),
    (&["GitHub", "git hub"], "https://github.com/", "https://github.com/search?q="),
    (&["Shopee"], "https://shopee.vn/", "https://shopee.vn/search?keyword="),
    (&["Lazada"], "https://www.lazada.vn/", "https://www.lazada.vn/catalog/?q="),
    (&["Tiki"], "https://tiki.vn/", "https://tiki.vn/search?q="),
    (&["Wikipedia", "wiki"], "https://vi.wikipedia.org/", "https://vi.wikipedia.org/w/index.php?search="),
    (&["VnExpress", "báo", "tin tức"], "https://vnexpress.net/", "https://timkiem.vnexpress.net/?q="),
    (&["Netflix"], "https://www.netflix.com/", "https://www.netflix.com/search?q="),
    (&["Spotify"], "https://open.spotify.com/", "https://open.spotify.com/search/"),
    (&["Canva"], "https://www.canva.com/", ""),
    (&["Overleaf"], "https://www.overleaf.com/project", ""),
    (&["LinkedIn"], "https://www.linkedin.com/", ""),
    (&["Stack Overflow", "stackoverflow"], "https://stackoverflow.com/", "https://stackoverflow.com/search?q="),
];

const THU_MUC: &[(&[&str], &str)] = &[
    (&["Tải xuống", "downloads", "download", "tải về", "thư mục tải"], "shell:Downloads"),
    (&["Tài liệu", "documents", "document"], "shell:Personal"),
    (&["Màn hình nền", "desktop"], "shell:Desktop"),
    (&["Ảnh", "pictures", "thư mục ảnh", "hình ảnh"], "shell:My Pictures"),
    (&["Video", "videos", "thư mục video"], "shell:My Video"),
    (&["Thùng rác", "recycle bin"], "shell:RecycleBinFolder"),
    (&["Máy tính này", "this pc", "my computer", "ổ đĩa"], "shell:MyComputerFolder"),
    (&["Ổ C", "c:"], r"C:\"),
    (&["Ổ D", "d:"], r"D:\"),
];

const CAI_DAT: &[(&[&str], &str)] = &[
    (&["Wi-Fi", "wifi", "mạng", "internet"], "ms-settings:network-wifi"),
    (&["Bluetooth", "tai nghe"], "ms-settings:bluetooth"),
    (&["Màn hình", "độ sáng", "độ phân giải", "tần số quét"], "ms-settings:display"),
    (&["Âm thanh", "loa", "micro"], "ms-settings:sound"),
    (&["Pin và nguồn", "pin", "nguồn"], "ms-settings:powersleep"),
    (&["Cập nhật Windows", "windows update", "cập nhật win"], "ms-settings:windowsupdate"),
    (&["Hình nền", "đổi hình nền"], "ms-settings:personalization-background"),
    (&["Gỡ ứng dụng", "gỡ cài đặt", "gỡ app", "xóa ứng dụng", "xóa app", "ứng dụng đã cài"], "ms-settings:appsfeatures"),
    (&["Bộ nhớ", "dung lượng", "dung lượng ổ đĩa"], "ms-settings:storagesense"),
    (&["Ngày giờ", "múi giờ"], "ms-settings:dateandtime"),
    (&["Máy in"], "ms-settings:printers"),
    (&["Cài đặt", "settings", "cài đặt máy", "cài đặt windows"], "ms-settings:"),
];

/// Cách gọi quen miệng -> tên có trong danh sách ứng dụng.
const GOI_KHAC: &[(&str, &[&str])] = &[
    ("trinh duyet", &["coc coc", "edge", "chrome"]),
    ("vs code", &["visual studio code"]), ("vscode", &["visual studio code"]), ("vsc", &["visual studio code"]),
    ("may tinh bo tui", &["calculator", "may tinh"]), ("may tinh", &["calculator", "may tinh"]),
    ("ghi chu", &["notepad", "sticky notes"]), ("so tay", &["notepad"]),
    ("lr", &["lightroom"]), ("pts", &["photoshop"]), ("ps", &["photoshop"]), ("photoshop", &["photoshop"]),
    ("quan ly file", &["file explorer"]), ("explorer", &["file explorer"]), ("thu muc", &["file explorer"]),
    ("task manager", &["task manager"]), ("quan ly tac vu", &["task manager"]), ("may anh", &["camera"]),
    ("dong ho", &["clock", "dong ho"]), ("bao thuc", &["clock", "dong ho"]), ("cua hang", &["microsoft store"]),
    ("dong lenh", &["terminal", "powershell"]), ("cmd", &["command prompt"]),
];

fn trong_bang<'a, T>(bang: &'a [T], ten: impl Fn(&'a T) -> &'a [&'a str], can: &str) -> Option<&'a T> {
    bang.iter().find(|d| ten(d).iter().any(|t| fold(t) == can))
}

fn trang(can: &str) -> Option<&'static (&'static [&'static str], &'static str, &'static str)> {
    let can = can.strip_prefix("trang web ").or(can.strip_prefix("trang ")).or(can.strip_prefix("web ")).unwrap_or(can);
    trong_bang(TRANG, |t| t.0, can)
}

/// Ứng dụng hợp nhất với `can` (đã bỏ dấu): (điểm, vị trí).
pub fn ung_dung(can: &str, apps: &[(String, String)]) -> Option<(u32, usize)> {
    let can = can.strip_prefix("ung dung ").or(can.strip_prefix("phan mem ")).or(can.strip_prefix("app ")).unwrap_or(can);
    if can.is_empty() {
        return None;
    }
    let cham = |can: &str| {
        let tu: Vec<&str> = can.split_whitespace().collect();
        apps.iter().enumerate().filter_map(|(i, (ten, _))| {
            let ten = fold(ten);
            let chu: Vec<&str> = ten.split(|c: char| !c.is_alphanumeric()).filter(|c| !c.is_empty()).collect();
            let diem = if ten == can { 100 }
                else if chu.windows(tu.len().max(1)).any(|w| w == &tu[..]) { 85 }
                else if can.len() >= 3 && tu.iter().all(|t| chu.iter().any(|c| c.starts_with(t))) { 65 }
                else { 0 };
            (diem > 0).then_some((diem, i, ten.len()))
        }).max_by_key(|&(d, i, dai)| (d, std::cmp::Reverse(dai), std::cmp::Reverse(i))).map(|(d, i, _)| (d, i))
    };
    if let Some((_, ten)) = GOI_KHAC.iter().find(|(g, _)| *g == can) {
        if let Some((_, i)) = ten.iter().find_map(|t| cham(t)) {
            return Some((95, i));
        }
    }
    cham(can)
}

pub fn ma_hoa(s: &str) -> String {
    s.bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
        b => format!("%{b:02X}"),
    }).collect()
}

fn dia_chi(tu: &str) -> Option<String> {
    let duoi = ["com", "vn", "net", "org", "edu", "gov", "io", "ai", "dev", "app", "me", "co", "tv", "info", "xyz", "gg", "be", "shop"];
    let than = tu.strip_prefix("https://").or(tu.strip_prefix("http://")).unwrap_or(tu);
    let may = than.split(['/', '?', '#']).next()?;
    let hop = !may.contains(['@', ' ', ':', '"']) && may.contains('.') && may.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    (hop && may.rsplit('.').next().is_some_and(|d| duoi.contains(&d.to_lowercase().as_str())))
        .then(|| format!("https://{than}").replace('"', "%22"))
}

fn google(q: &str) -> Viec {
    Viec::Web(format!("https://www.google.com/search?q={}", ma_hoa(q)))
}

/// Máy tính nhỏ: + - * / ^ % ( ). Trả None nếu không phải phép tính.
pub fn tinh(s: &str) -> Option<f64> {
    let s: Vec<char> = s.trim_end_matches(['=', '?', ' ']).chars().filter(|c| !c.is_whitespace())
        .map(|c| match c { 'x' | '×' => '*', ':' | '÷' => '/', ',' => '.', '−' => '-', c => c }).collect();
    if !s.iter().any(|c| c.is_ascii_digit()) || !s.iter().skip(1).any(|c| "+-*/^%".contains(*c)) || !s.iter().all(|c| c.is_ascii_digit() || "+-*/^%().".contains(*c)) {
        return None;
    }
    struct M<'a>(&'a [char], usize, u32);
    impl M<'_> {
        fn la(&self, c: char) -> bool { self.0.get(self.1) == Some(&c) }
        fn cong(&mut self) -> Option<f64> {
            let mut a = self.nhan()?;
            loop {
                if self.la('+') { self.1 += 1; a += self.nhan()?; } else if self.la('-') { self.1 += 1; a -= self.nhan()?; } else { return Some(a); }
            }
        }
        fn nhan(&mut self) -> Option<f64> {
            let mut a = self.am()?;
            loop {
                if self.la('*') { self.1 += 1; a *= self.am()?; } else if self.la('/') { self.1 += 1; a /= self.am()?; } else { return Some(a); }
            }
        }
        fn am(&mut self) -> Option<f64> {
            self.2 += 1;
            if self.2 > 200 { return None; }
            if self.la('-') { self.1 += 1; return self.am().map(|x| -x); }
            let mut a = self.so()?;
            if self.la('^') { self.1 += 1; a = a.powf(self.am()?); }
            Some(a)
        }
        fn so(&mut self) -> Option<f64> {
            let mut a = if self.la('(') {
                self.1 += 1;
                let a = self.cong()?;
                if !self.la(')') { return None; }
                self.1 += 1;
                a
            } else {
                let d = self.1;
                while self.0.get(self.1).is_some_and(|c| c.is_ascii_digit() || *c == '.') { self.1 += 1; }
                self.0[d..self.1].iter().collect::<String>().parse().ok()?
            };
            while self.la('%') { self.1 += 1; a /= 100.0; }
            Some(a)
        }
    }
    let mut m = M(&s, 0, 0);
    let a = m.cong()?;
    (m.1 == s.len() && a.is_finite()).then_some(a)
}

pub fn so_viet(a: f64) -> String {
    let s = format!("{:.6}", a);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    let (am, s) = s.strip_prefix('-').map_or(("", s), |x| ("-", x));
    let (n, le) = s.split_once('.').unwrap_or((s, ""));
    let mut ra = String::new();
    for (i, c) in n.chars().enumerate() {
        if i > 0 && (n.len() - i) % 3 == 0 { ra.push('.'); }
        ra.push(c);
    }
    format!("{am}{ra}{}{le}", if le.is_empty() { "" } else { "," })
}

const DAU: &[&str] = &["toi muon", "minh muon", "toi can", "minh can", "ban oi", "hay", "lam on", "giup toi", "giup minh", "giup", "cho toi", "cho minh", "nho ban", "oi", "tro ly oi"];
const CUOI: &[&str] = &["nhe", "nha", "di", "voi", "cho toi", "cho minh", "giup toi", "giup minh", "giup", "ho toi", "ho minh", "luon", "ngay", "a", "len", "cai", "xem", "duoc khong", "dum toi", "dum"];

/// Cắt lời đệm ở hai đầu; giữ nguyên dấu của phần còn lại.
fn got<'a>(mut tu: &'a [(&'a str, String)]) -> &'a [(&'a str, String)] {
    let khop = |t: &[(&str, String)], c: &str| t.iter().map(|x| x.1.as_str()).eq(c.split(' '));
    loop {
        let truoc = tu.len();
        for c in DAU {
            let n = c.split(' ').count();
            if tu.len() > n && khop(&tu[..n], c) { tu = &tu[n..]; }
        }
        for c in CUOI {
            let n = c.split(' ').count();
            if tu.len() > n && khop(&tu[tu.len() - n..], c) { tu = &tu[..tu.len() - n]; }
        }
        if tu.len() == truoc { return tu; }
    }
}

fn ghep(tu: &[(&str, String)], dau: bool) -> String {
    tu.iter().map(|t| if dau { t.0 } else { t.1.as_str() }).collect::<Vec<_>>().join(" ")
}

/// `nay`: giờ máy, để trả lời câu hỏi giờ và tính mốc nhắc việc.
pub fn hieu(cau: &str, apps: &[(String, String)], nay: i64) -> Dap {
    let sach = cau.trim().trim_end_matches(['.', '!', ' ']);
    if let Some(a) = tinh(sach) {
        return Dap { chu: format!("{} = {}", sach.trim_end_matches(['=', '?', ' ']), so_viet(a)), ..Default::default() };
    }
    let tach: Vec<(&str, String)> = sach.split_whitespace().map(|t| (t, fold(t.trim_end_matches([',', '?'])))).filter(|t| !t.1.is_empty()).collect();
    let tu = got(&tach);
    if tu.is_empty() {
        return Dap::default();
    }
    let (s, goc) = (ghep(tu, false), ghep(tu, true));
    let co = |ds: &[&str]| ds.iter().any(|c| format!(" {s} ").contains(&format!(" {c} ")));
    let la = |ds: &[&str]| ds.contains(&s.as_str());

    if co(&["may gio", "ngay may", "ngay bao nhieu", "thu may"]) && tu.len() <= 7 {
        return Dap { chu: nhac::bay_gio(nay), ..Default::default() };
    }
    if let Some(d) = nhac_viec(tu, &s, nay) { return d; }
    if let Some(d) = tai_lieu(cau, tu, &s) { return d; }
    // câu hỏi "làm thế nào" thì trả lời, không đoán thành lệnh
    if sach.ends_with('?') || co(&["the nao", "lam sao", "tai sao", "vi sao", "la gi", "la ai", "huong dan", "nhu nao", "bao nhieu", "chi toi", "goi y"]) || s.starts_with("cach ") {
        return lam("", Viec::HoiClaude(cau.trim().to_string()));
    }

    if la(&["khoa may", "khoa may tinh", "khoa man hinh"]) { return lam("Khoá máy.", Viec::KhoaMay); }
    let hoi = |chu: &str, nut: &str, v: Viec| Dap { chu: chu.into(), viec: None, nut: vec![(nut.into(), v)] };
    if la(&["tat may", "tat may tinh", "shutdown"]) { return hoi("Tắt máy? Nhớ lưu việc đang làm trước.", "Tắt máy", Viec::TatMay); }
    if la(&["khoi dong lai", "khoi dong lai may", "restart", "khoi dong lai may tinh"]) { return hoi("Khởi động lại máy? Nhớ lưu việc đang làm trước.", "Khởi động lại", Viec::KhoiDongLai); }
    if la(&["ngu", "cho may ngu", "may ngu", "sleep"]) { return hoi("Cho máy ngủ?", "Ngủ", Viec::Ngu); }
    if co(&["tang am luong", "tang am", "to tieng", "to hon", "van to", "mo to"]) { return lam("Đã tăng âm lượng.", Viec::Phim(Phim::To, 5)); }
    if co(&["giam am luong", "giam am", "nho tieng", "nho hon", "van nho"]) { return lam("Đã giảm âm lượng.", Viec::Phim(Phim::Nho, 5)); }
    if la(&["tat tieng", "tat am", "bat tieng", "mo tieng", "mute", "im lang"]) { return lam("Đã bật hoặc tắt tiếng.", Viec::Phim(Phim::Cam, 1)); }
    if la(&["dung nhac", "tam dung", "tam dung nhac", "phat tiep", "tiep tuc nhac", "tat nhac", "pause"]) { return lam("Đã tạm dừng hoặc phát tiếp.", Viec::Phim(Phim::PhatDung, 1)); }
    if la(&["bai tiep", "bai tiep theo", "chuyen bai", "bai khac", "next"]) { return lam("Sang bài sau.", Viec::Phim(Phim::BaiSau, 1)); }
    if la(&["bai truoc", "quay lai bai truoc"]) { return lam("Về bài trước.", Viec::Phim(Phim::BaiTruoc, 1)); }
    if la(&["chup man hinh", "cat man hinh", "screenshot"]) { return lam("Kéo chuột để chọn vùng cần chụp.", Viec::Mo("ms-screenclip:".into())); }


    // tìm kiếm
    if let Some(q) = sau(tu, "tim thu muc") {
        return lam(format!("Tìm thư mục “{q}”."), Viec::Mo(format!("search-ms:query=kind:folder%20{}", ma_hoa(&q))));
    }
    for dau in ["tim kiem", "tim", "search", "google", "tra cuu", "tra google", "kiem"] {
        if sau(tu, dau).is_some() {
            let q = &tu[dau.split(' ').count()..];
            let q = if q.len() > 2 && q[0].1 == "tren" { // "tìm trên youtube nhạc lofi"
                if let Some((t, con)) = (1..q.len().min(4)).rev().find_map(|n| Some((trang(&ghep(&q[1..=n], false))?, &q[n + 1..]))) {
                    if !con.is_empty() { return tim_trong(t, &ghep(con, true)); }
                }
                q
            } else { q };
            return tim(q);
        }
    }
    if let Some(q) = sau(tu, "dich") { return lam("Dịch bằng Google Dịch.", Viec::Web(format!("https://translate.google.com/?sl=auto&tl=vi&text={}", ma_hoa(&q)))); }
    for dau in ["chi duong den", "chi duong toi", "duong den", "duong toi", "chi duong"] {
        if let Some(q) = sau(tu, dau) { return lam(format!("Đường tới {q}."), Viec::Web(format!("https://www.google.com/maps/dir/?api=1&destination={}", ma_hoa(&q)))); }
    }
    for dau in ["mo bai", "mo nhac", "nghe bai", "nghe nhac", "nghe", "phat bai", "phat nhac", "xem video", "xem phim", "xem"] {
        if let Some(q) = sau(tu, dau) {
            if trang(&fold(&q)).is_some() { break; }
            let q = if dau.ends_with("nhac") && dau != "nghe" { format!("nhạc {q}") } else { q };
            return tim_trong(trang("youtube").unwrap(), &q);
        }
    }

    // mở
    let mo = ["vao", "truy cap", "len", "mo", "bat", "chay", "khoi dong", "di toi", "di den", "open", "mo trang", "vao trang", "mo ung dung", "mo app", "mo phan mem", "tat", "cai dat", "chinh", "doi"];
    let dau = mo.iter().filter(|d| sau(tu, d).is_some()).max_by_key(|d| d.len()).copied();
    let con = dau.map_or(tu, |d| &tu[d.split(' ').count()..]);
    let (con, them) = match (1..con.len()).find(|&i| ["roi", "va", "de", "tim"].contains(&con[i].1.as_str())) {
        Some(i) => {
            let mut j = i;
            while j < con.len() && ["roi", "va", "de", "tim", "kiem", "search", "xem", "nghe", "bai"].contains(&con[j].1.as_str()) { j += 1; }
            let that = con[i..j].iter().any(|t| ["tim", "search", "xem", "nghe"].contains(&t.1.as_str())) && j < con.len();
            if that { (&con[..i], Some(ghep(&con[j..], true))) } else { (con, None) }
        }
        None => (con, None),
    };
    let ten = ghep(got(con), false);
    let ten_goc = ghep(got(con), true);
    if con.len() == 1 {
        if let Some(u) = dia_chi(con[0].0) { return lam(format!("Mở {}.", con[0].0), Viec::Web(u)); }
    }
    if let (Some(q), Some(t)) = (&them, trang(&ten)) { return tim_trong(t, q); }

    let chinh = matches!(dau, Some("cai dat" | "chinh" | "doi" | "tat" | "bat"));
    let cai = trong_bang(CAI_DAT, |c| c.0, &ten).or_else(|| ten.strip_prefix("cai dat ").and_then(|t| trong_bang(CAI_DAT, |c| c.0, t)))
        .or_else(|| trong_bang(CAI_DAT, |c| c.0, &s));
    if let (Some(c), true) = (cai, chinh || dau.is_some() || la(&["cai dat"]) || cai.is_some_and(|c| c.0.iter().any(|t| fold(t) == s))) {
        return lam(format!("Mở cài đặt: {}.", c.0[0]), Viec::Mo(c.1.into()));
    }
    if dau == Some("tat") { return lam("", Viec::HoiClaude(cau.trim().to_string())); } // không tự tắt chương trình của người dùng
    if let Some(t) = trong_bang(THU_MUC, |t| t.0, ten.strip_prefix("thu muc ").unwrap_or(&ten)) {
        return lam(format!("Mở {}.", t.0[0]), Viec::Mo(t.1.into()));
    }
    let web = trang(&ten).map(|t| lam(format!("Mở {}.", t.0[0]), Viec::Web(t.1.into())));
    let app = ung_dung(&ten, apps);
    let mo_app = |i: usize| lam(format!("Mở {}.", apps[i].0), Viec::Mo(apps[i].1.clone()));
    let thich_web = matches!(dau, Some("vao" | "truy cap" | "len" | "vao trang" | "mo trang"));
    match (web, app) {
        (Some(w), _) if thich_web => return w,
        (_, Some((d, i))) if d >= 85 => return mo_app(i),
        (Some(w), _) => return w,
        (None, Some((_, i))) if dau.is_some() => return mo_app(i),
        _ => {}
    }
    if dau.is_some() && !ten.is_empty() && tu.len() <= 6 {
        return Dap {
            chu: format!("Không thấy “{ten_goc}” trong máy."), viec: None,
            nut: vec![("Tìm trên Google".into(), google(&ten_goc)), ("Hỏi Claude".into(), Viec::HoiClaude(cau.trim().into()))],
        };
    }
    let _ = goc;
    lam("", Viec::HoiClaude(cau.trim().to_string()))
}

fn sau(tu: &[(&str, String)], dau: &str) -> Option<String> {
    let n = dau.split(' ').count();
    (tu.len() > n && tu[..n].iter().map(|t| t.1.as_str()).eq(dau.split(' '))).then(|| ghep(&tu[n..], true))
}

fn tim_trong(t: &(&[&str], &str, &str), q: &str) -> Dap {
    if t.2.is_empty() {
        return lam(format!("{} không cho tìm thẳng, mở trang chủ.", t.0[0]), Viec::Web(t.1.into()));
    }
    lam(format!("Tìm “{q}” trên {}.", t.0[0]), Viec::Web(format!("{}{}", t.2, ma_hoa(q))))
}

/// "nhạc lofi trên youtube"
fn tim(q: &[(&str, String)]) -> Dap {
    if let Some(i) = q.iter().rposition(|t| ["tren", "o", "trong"].contains(&t.1.as_str())) {
        if i > 0 && i + 1 < q.len() {
            if let Some(t) = trang(&ghep(&q[i + 1..], false)) { return tim_trong(t, &ghep(&q[..i], true)); }
        }
    }
    let chu = ghep(q, true);
    lam(format!("Tìm “{chu}” trên Google."), google(&chu))
}

/// "nhắc" chứ không phải "nhạc"; gõ không dấu thì chấp nhận.
fn la_nhac(t: &(&str, String)) -> bool { t.1 == "nhac" && matches!(t.0.to_lowercase().as_str(), "nhắc" | "nhac") }

fn nhac_viec(tu: &[(&str, String)], s: &str, nay: i64) -> Option<Dap> {
    if ["nhac viec", "viec can nhac", "xem nhac viec", "xem loi nhac", "danh sach nhac", "danh sach nhac viec", "cac loi nhac", "loi nhac", "xem viec can nhac", "co nhac gi khong"].contains(&s)
        && tu.iter().any(la_nhac) { return Some(lam("", Viec::DsNhac)); }
    let xoa = ["xoa nhac viec", "xoa loi nhac", "huy loi nhac", "xoa nhac", "huy nhac", "bo nhac"].iter().find(|d| s == **d || s.starts_with(&format!("{d} ")));
    if let (Some(d), true) = (xoa, tu.iter().any(la_nhac)) {
        let con = s[d.len()..].trim().trim_start_matches("so ");
        return Some(match con.parse::<usize>() {
            Ok(n) if n > 0 => lam("", Viec::XoaNhac(Some(n))),
            _ if ["het", "tat ca", "toan bo"].contains(&con) => Dap { chu: "Xoá hết các lời nhắc?".into(), viec: None, nut: vec![("Xoá hết".into(), Viec::XoaNhac(None))] },
            _ => lam("Xoá lời nhắc nào? Gõ “xoá nhắc” kèm số.", Viec::DsNhac),
        });
    }
    let mo_dau = |c: &str| s.starts_with(&format!("{c} "));
    let hen = ["hen gio", "dem nguoc", "dat bao thuc", "bao thuc", "dat gio"].iter().any(|c| mo_dau(c));
    if !hen && !tu.iter().any(la_nhac) { return None; }
    // "sau 30 phút", "30 phút nữa", "hẹn giờ 10 phút" là khoảng chờ; "8 giờ tối", "thứ sáu 14h" là mốc
    let donvi = |i: usize| tu.get(i).is_some_and(|t| t.1.parse::<u32>().is_ok()) && tu.get(i + 1).is_some_and(|t| ["giay", "phut", "tieng", "gio"].contains(&t.1.as_str()));
    let co_cho = (0..tu.len()).any(|i| donvi(i) && ((i > 0 && ["sau", "trong"].contains(&tu[i - 1].1.as_str()) && tu[i - 1].0.to_lowercase() != "sáu")
        || tu.get(i + 2).is_some_and(|t| t.1 == "nua") || (i + 4 < tu.len() && donvi(i + 2) && tu[i + 4].1 == "nua") || tu[i + 1].1 == "tieng" || (tu[i + 1].1 != "gio" && !(i > 0 && tu[i - 1].1 == "gio"))));
    let moc = nhac::doc_cau(tu, nay);
    let ro_moc = moc.is_some() && tu.iter().any(|t| ["sang", "trua", "chieu", "dem", "mai", "moi"].contains(&t.1.as_str()) || t.0.to_lowercase() == "tối");
    if co_cho || (hen && !ro_moc) { if let Some(d) = hen_gio(tu) { return Some(d); } }
    if let Some(n) = moc {
        if n.moc <= nay { return Some(Dap { chu: format!("Mốc {} đã qua rồi.", nhac::doc_moc(n.moc, nay)), ..Default::default() }); }
        let khi = n.doc(nay);
        return Some(lam(if n.loi.is_empty() { format!("Đã đặt nhắc lúc {khi}.") } else { format!("Sẽ nhắc “{}” lúc {khi}.", n.loi) }, Viec::Nhac(n)));
    }
    (["nhac toi", "nhac minh", "nhac viec"].iter().any(|c| mo_dau(c))).then(|| Dap {
        chu: "Nhắc lúc nào? Ví dụ: nhắc tôi 8 giờ tối nộp bài, hoặc nhắc tôi sau 30 phút.".into(), ..Default::default()
    })
}

/// Đường dẫn dán vào ô chat ("Copy as path" của Windows có dấu nháy).
fn duong_dan(s: &str) -> Option<PathBuf> {
    let i = s.find(":\\")?.checked_sub(1)?;
    let p = PathBuf::from(s.get(i..)?.trim().trim_matches('"'));
    p.is_file().then_some(p)
}

fn tai_lieu(cau: &str, tu: &[(&str, String)], s: &str) -> Option<Dap> {
    let tt = s.starts_with("tom tat");
    if let Some(p) = duong_dan(cau) {
        if tt || cau.trim().trim_matches('"').len() == p.as_os_str().to_string_lossy().len() { return Some(cho_tep(p, tt)); }
    }
    if ["bo file", "bo tai lieu", "dong tai lieu", "thoi hoi file"].contains(&s) { return Some(lam("", Viec::BoTep)); }
    let danh_tu = ["file", "tep", "tap tin", "tai lieu"];
    // "file nào nói về X", "tài liệu có chữ X"
    for a in danh_tu {
        for b in ["nao noi ve", "nao nhac den", "nao nhac toi", "nao co chu", "nao co noi dung", "nao co", "noi ve", "co chu", "co noi dung", "ve"] {
            for dau in [format!("tim {a} {b}"), format!("{a} {b}")] {
                if let Some(q) = sau(tu, &dau) { return Some(tim_tep(&q, tt)); }
            }
        }
    }
    for a in danh_tu {
        if let Some(q) = sau(tu, &format!("tim {a}")) { return Some(tim_tep(&q, false)); }
        if let Some(q) = sau(tu, &format!("tom tat {a}")).or_else(|| sau(tu, &format!("tom tat noi dung {a}"))) {
            if ["nay", "do"].contains(&fold(&q).as_str()) { return None; }
            return Some(tim_tep(&q, true));
        }
    }
    // "tóm tắt Hà Tĩnh - Đề.docx": có đuôi file là đủ rõ
    let q = sau(tu, "tom tat")?;
    let co_duoi = q.rsplit_once('.').is_some_and(|(_, d)| tep::doc_duoc(&PathBuf::from(format!("a.{}", d.to_lowercase()))));
    co_duoi.then(|| tim_tep(&q, true))
}

pub fn cho_tep(p: PathBuf, tom_tat: bool) -> Dap {
    if tom_tat { return lam("", Viec::TomTat(p)); }
    Dap { chu: format!("Bạn muốn làm gì với “{}”?", tep::ten(&p)), viec: None, nut: vec![("Tóm tắt".into(), Viec::TomTat(p.clone())), ("Mở file".into(), Viec::MoTep(p.clone())), ("Mở thư mục".into(), Viec::ChiTep(p))] }
}

fn tim_tep(q: &str, tom_tat: bool) -> Dap {
    let q = q.trim_matches(['"', '“', '”', ' ', '?']);
    let (dau, con) = q.split_once(' ').unwrap_or((q, ""));
    let dau = fold(dau);
    let (loai, q) = match tep::LOAI.iter().find(|l| l.0 == dau && !con.is_empty()) { Some(l) => (l.1, con), None => (&[][..], q) };
    lam("", Viec::TimTep { q: q.to_string(), loai, tom_tat })
}

fn hen_gio(tu: &[(&str, String)]) -> Option<Dap> {
    let (mut giay, mut dung) = (0u32, vec![false; tu.len()]);
    for i in 0..tu.len().saturating_sub(1) {
        let Ok(n) = tu[i].1.parse::<u32>() else { continue };
        let k = match tu[i + 1].1.as_str() { "giay" => 1, "phut" => 60, "tieng" | "gio" => 3600, _ => continue };
        giay = giay.checked_add(n.checked_mul(k)?)?;
        dung[i] = true;
        dung[i + 1] = true;
    }
    if giay == 0 || giay > 86_400 { return None; }
    let canh = |i: usize| (i > 0 && dung[i - 1]) || dung.get(i + 1) == Some(&true);
    let mut con: Vec<&(&str, String)> = tu.iter().enumerate().filter(|(i, t)| !dung[*i] && !(["sau", "nua", "trong"].contains(&t.1.as_str()) && canh(*i))).map(|x| x.1).collect();
    nhac::bo_dau_cau(&mut con, |t| t.1.as_str());
    let loi = con.iter().map(|t| t.0).collect::<Vec<_>>().join(" ");
    let bao = if giay % 3600 == 0 { format!("{} giờ", giay / 3600) } else if giay % 60 == 0 { format!("{} phút", giay / 60) } else { format!("{giay} giây") };
    let chu = if loi.is_empty() { format!("Đã hẹn {bao}.") } else { format!("Sau {bao} sẽ nhắc: {loi}.") };
    Some(lam(chu, Viec::HenGio(giay, if loi.is_empty() { format!("Hết {bao}.") } else { loi })))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn apps() -> Vec<(String, String)> {
        ["Cốc Cốc", "Word", "WordPad", "Excel", "Visual Studio Code", "Zalo", "Adobe Photoshop 2025", "Calculator", "Notepad", "MAPHub", "File Explorer", "Spotify", "Docker Desktop"]
            .iter().map(|t| (t.to_string(), format!("app:{t}"))).collect()
    }
    fn v(c: &str) -> Option<Viec> { hieu(c, &apps(), luc()).viec }
    fn luc() -> i64 { nhac::ngay(2026, 12, 23).unwrap() + 8 * 3600 + 30 * 60 }
    fn web(u: &str) -> Option<Viec> { Some(Viec::Web(u.into())) }
    fn app(u: &str) -> Option<Viec> { Some(Viec::Mo(format!("app:{u}"))) }

    #[test]
    fn vao_trang() {
        for c in ["vào facebook", "vao fb", "mở facebook cho tôi nhé", "Facebook", "tôi muốn vào facebook", "bạn ơi vào face đi", "truy cập trang facebook"] {
            assert_eq!(v(c), web("https://www.facebook.com/"), "{c}");
        }
        assert_eq!(v("vào vnu.edu.vn"), web("https://vnu.edu.vn"));
        assert_eq!(v("mở https://github.com/a/b"), web("https://github.com/a/b"));
        assert_eq!(v("vào spotify"), web("https://open.spotify.com/"));
    }
    #[test]
    fn mo_ung_dung() {
        assert_eq!(v("mở word"), app("Word"));
        assert_eq!(v("mở vs code giúp tôi"), app("Visual Studio Code"));
        assert_eq!(v("bật photoshop lên"), app("Adobe Photoshop 2025"));
        assert_eq!(v("mở pts"), app("Adobe Photoshop 2025"));
        assert_eq!(v("mở coc coc"), app("Cốc Cốc"));
        assert_eq!(v("mở trình duyệt"), app("Cốc Cốc"));
        assert_eq!(v("mở zalo"), app("Zalo"));
        assert_eq!(v("mở spotify"), app("Spotify"));
        assert_eq!(v("maphub"), app("MAPHub"));
        assert_eq!(v("mở docker"), app("Docker Desktop"));
        assert_eq!(v("mở máy tính"), app("Calculator"));
    }
    #[test]
    fn tim_kiem() {
        assert_eq!(v("tìm nhạc lofi trên youtube"), web("https://www.youtube.com/results?search_query=nh%E1%BA%A1c%20lofi"));
        assert_eq!(v("vào youtube tìm lofi"), web("https://www.youtube.com/results?search_query=lofi"));
        assert_eq!(v("vào youtube rồi tìm lofi"), web("https://www.youtube.com/results?search_query=lofi"));
        assert_eq!(v("tìm trên shopee tai nghe"), web("https://shopee.vn/search?keyword=tai%20nghe"));
        assert_eq!(v("google thời tiết"), web("https://www.google.com/search?q=th%E1%BB%9Di%20ti%E1%BA%BFt"));
        assert_eq!(v("nghe sơn tùng"), web("https://www.youtube.com/results?search_query=s%C6%A1n%20t%C3%B9ng"));
    }
    #[test]
    fn may_moc() {
        assert_eq!(v("mở downloads"), Some(Viec::Mo("shell:Downloads".into())));
        assert_eq!(v("mở ổ d"), Some(Viec::Mo(r"D:\".into())));
        assert_eq!(v("bật wifi"), Some(Viec::Mo("ms-settings:network-wifi".into())));
        assert_eq!(v("đổi hình nền"), Some(Viec::Mo("ms-settings:personalization-background".into())));
        assert_eq!(v("gỡ ứng dụng"), Some(Viec::Mo("ms-settings:appsfeatures".into())));
        assert_eq!(v("tăng âm lượng"), Some(Viec::Phim(Phim::To, 5)));
        assert_eq!(v("khóa máy"), Some(Viec::KhoaMay));
        let tat = hieu("tắt máy đi", &apps(), luc());
        assert_eq!((tat.viec, tat.nut[0].1.clone()), (None, Viec::TatMay)); // luôn hỏi lại
    }
    #[test]
    fn hen() {
        assert_eq!(v("hẹn giờ 10 phút"), Some(Viec::HenGio(600, "Hết 10 phút.".into())));
        assert_eq!(v("nhắc tôi uống nước sau 30 phút"), Some(Viec::HenGio(1800, "uống nước".into())));
        assert_eq!(v("sau 1 tiếng nhắc tôi họp nhóm"), Some(Viec::HenGio(3600, "họp nhóm".into())));
        assert_eq!(v("nhắc tôi 20 phút nữa tắt bếp"), Some(Viec::HenGio(1200, "tắt bếp".into())));
        assert_eq!(v("nhắc tôi sau 2 giờ gọi mẹ"), Some(Viec::HenGio(7200, "gọi mẹ".into())));
        assert_eq!(v("hẹn giờ 45 phút bảo vệ thử"), Some(Viec::HenGio(2700, "bảo vệ thử".into())));
        assert_eq!(v("hẹn giờ 1 giờ"), Some(Viec::HenGio(3600, "Hết 1 giờ.".into())));
        let moc = |c: &str| match v(c) { Some(Viec::Nhac(n)) => (n.moc - nhac::ngay(2026, 12, 23).unwrap(), n.loi), x => panic!("{c}: {x:?}") };
        assert_eq!(moc("nhắc tôi 8 giờ tối nộp bài nhé"), (20 * 3600, "nộp bài".into()));
        assert_eq!(moc("nhắc tôi 9 giờ 15 phút họp"), (9 * 3600 + 900, "họp".into()));
        assert_eq!(moc("nhắc tôi thứ sáu 14h bảo vệ đồ án"), (2 * nhac::NGAY + 14 * 3600, "bảo vệ đồ án".into()));
        assert_eq!(moc("đặt báo thức 6 giờ sáng mai"), (nhac::NGAY + 6 * 3600, "".into()));
        assert_eq!(moc("nhắc tôi tối nay hỏi thầy đề là gì"), (20 * 3600, "hỏi thầy đề là gì".into()));
        assert_eq!(v("việc cần nhắc"), Some(Viec::DsNhac));
        assert_eq!(v("xoá nhắc 2"), Some(Viec::XoaNhac(Some(2))));
        let het = hieu("xóa nhắc hết", &apps(), luc());
        assert_eq!((het.viec, het.nut[0].1.clone()), (None, Viec::XoaNhac(None))); // xoá hết thì hỏi lại
        let thieu = hieu("nhắc tôi uống nước", &apps(), luc());
        assert!(thieu.viec.is_none() && thieu.chu.starts_with("Nhắc lúc nào"));
        assert_eq!(v("nghe nhạc 8 giờ sáng").map(|x| matches!(x, Viec::Web(_))), Some(true)); // nhạc, không phải nhắc
        assert!(hieu("nhắc tôi ngày 1/1/2020 họp", &apps(), luc()).viec.is_none());
    }
    #[test]
    fn tep_tin() {
        let t = |c: &str| match v(c) { Some(Viec::TimTep { q, loai, tom_tat }) => (q, loai.first().copied().unwrap_or(""), tom_tat), x => panic!("{c}: {x:?}") };
        assert_eq!(t("tìm file báo cáo"), ("báo cáo".into(), "", false));
        assert_eq!(t("tìm file pdf hà tĩnh"), ("hà tĩnh".into(), "pdf", false));
        assert_eq!(t("file nào nói về burn rate?"), ("burn rate".into(), "", false));
        assert_eq!(t("tìm tài liệu về xác suất"), ("xác suất".into(), "", false));
        assert_eq!(t("tóm tắt file báo cáo sentinel giúp tôi"), ("báo cáo sentinel".into(), "", true));
        assert_eq!(t("tóm tắt Hà Tĩnh - Đề.docx"), ("Hà Tĩnh - Đề.docx".into(), "", true));
        assert!(matches!(v("tóm tắt lịch sử Việt Nam"), Some(Viec::HoiClaude(_))));
        assert!(matches!(v("tóm tắt file này"), Some(Viec::HoiClaude(_))));
        let p = std::env::temp_dir().join(format!("tro ly thu {}.txt", std::process::id()));
        std::fs::write(&p, "x").unwrap();
        assert_eq!(v(&format!("tóm tắt \"{}\"", p.display())), Some(Viec::TomTat(p.clone())));
        assert_eq!(hieu(&format!("\"{}\"", p.display()), &apps(), luc()).nut.len(), 3);
    }
    #[test]
    fn hoi_dap() {
        for c in ["làm thế nào để cài unikey", "cách chuyển pdf sang word", "word là gì", "viết giúp mình lời chúc giáng sinh", "tắt chrome"] {
            assert!(matches!(v(c), Some(Viec::HoiClaude(_))), "{c} -> {:?}", v(c));
        }
        let la = hieu("mở abcxyz", &apps(), luc());
        assert_eq!((la.viec, la.nut.len()), (None, 2));
        assert_eq!(hieu("mấy giờ rồi", &apps(), luc()).chu, "Bây giờ là 8:30, thứ tư, ngày 23/12/2026.");
    }
    #[test]
    fn phep_tinh() {
        assert_eq!(tinh("12*3"), Some(36.0));
        assert_eq!(tinh("(1,5 + 2) x 2 ="), Some(7.0));
        assert_eq!(tinh("2^10"), Some(1024.0));
        assert_eq!(tinh("200*15%"), Some(30.0));
        assert_eq!(tinh("2026"), None);
        assert_eq!(tinh("1/0"), None);
        assert_eq!(so_viet(1234567.5), "1.234.567,5");
        assert_eq!(hieu("12*3", &[], luc()).chu, "12*3 = 36");
    }
    #[test]
    fn khong_chen_duoc_lenh() {
        assert_eq!(v("vào user@evil.com"), None);
        assert!(!ma_hoa("a\" --x & b").contains(['"', ' ', '&']));
    }
}
