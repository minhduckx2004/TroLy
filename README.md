# Trợ lý chat giữa màn hình

Thanh nhỏ nằm giữa màn hình nền. Bấm vào thì bung ra thành ô chat; gõ việc cần làm rồi Enter, có dấu hay không dấu đều được.
Bấm ra ngoài hoặc Esc thì thu lại, cuộc trò chuyện vẫn còn. Ctrl+N mở cuộc mới.

| Gõ | Trợ lý làm |
|---|---|
| vào facebook · vào vnu.edu.vn | mở Cốc Cốc vào trang đó |
| mở word · bật photoshop lên | mở ứng dụng |
| tìm nhạc lofi trên youtube · google thời tiết | mở trang kết quả |
| mở downloads · mở ổ d | mở thư mục |
| tìm file báo cáo · tìm file pdf hà tĩnh · file nào nói về burn rate | tìm theo tên và nội dung, hiện 5 kết quả đúng nhất; bấm vào dòng để mở |
| tóm tắt file đề hà tĩnh · kéo thả file vào ô chat | Claude tóm tắt, sau đó hỏi tiếp về file đó được |
| bật wifi · gỡ ứng dụng · đổi hình nền | mở đúng trang cài đặt |
| tăng âm lượng · bài tiếp · chụp màn hình · khoá máy | làm luôn |
| nhắc tôi uống nước sau 30 phút · nhắc tôi 8 giờ tối nộp bài · nhắc tôi thứ sáu 14h bảo vệ đồ án · nhắc tôi mỗi tối 9 giờ đọc sách | nhắc đúng giờ; tắt máy vẫn còn, lỡ giờ thì mở máy lên nhắc bù |
| việc cần nhắc · xoá nhắc 2 | xem, huỷ lời nhắc |
| 12*3 · mấy giờ rồi | trả lời ngay |
| tắt máy | hỏi lại rồi mới tắt |
| làm thế nào để… · câu hỏi bất kỳ | hỏi Claude, trả lời và gợi ý nút bấm |

**Ctrl+Alt+Enter**: gọi trợ lý lên trên mọi cửa sổ; bấm lần nữa hoặc Esc để cất và quay về cửa sổ đang làm. Chuột phải: cuộc trò chuyện mới, việc cần nhắc, mở cùng Windows, thoát.

## Riêng tư và chi phí
- Lệnh trong bảng xử lý ngay trên máy, không gửi đi đâu.
- Tìm file chạy trên máy: tên file ở thư mục cá nhân và các ổ khác, nội dung file nhờ chỉ mục của Windows. Windows mới lập chỉ mục ổ C,
  nên file ở ổ D chỉ tìm được theo tên.
- Chỉ khi bạn bảo tóm tắt, phần chữ của file đó (tối đa 60 nghìn ký tự) mới được gửi cho Claude, và gửi lại mỗi lần hỏi tiếp cho tới khi bấm
  “Thôi hỏi về file này” hoặc Ctrl+N. File có tên giống mật khẩu, khoá, `.env` thì bị từ chối; trợ lý chỉ nhìn tên file nên bạn vẫn cần tự để ý.
- Đọc được Word, PDF, Excel, PowerPoint, file chữ. Chưa đọc được bản scan; công thức MathType trong Word bị mất khi lấy chữ.
- Lời nhắc nằm trong `nhac-viec.json` cạnh chương trình. Đang mở game hoặc trình chiếu toàn màn hình thì đợi thoát ra mới hiện.
- Câu hỏi thì gửi câu gõ, vài tin trước đó và **tên các ứng dụng trên máy** cho Claude qua Claude Code đã đăng nhập (tính vào hạn mức gói
  đang dùng). Mọi API key bị gỡ khỏi môi trường trước khi gọi nên không phát sinh tiền API.
- Claude không chạm được vào máy: chỉ được đề nghị mở ứng dụng có sẵn, mở trang https hoặc tìm kiếm; chương trình kiểm lại rồi mới làm.

## Dịch lại
    $env:RUSTUP_HOME='D:\Rust\rustup'; $env:CARGO_HOME='D:\Rust\cargo'
    D:\Rust\cargo\bin\cargo.exe test -j 2
    D:\Rust\cargo\bin\cargo.exe build --release -j 2
`TroLy.exe --thoat` dừng bản đang chạy. Trang web, thư mục, cách gọi khác: các bảng đầu file `src/y_dinh.rs`.
