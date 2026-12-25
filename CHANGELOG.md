# Changelog

## v0.1.1 — 2026-12-25

Bản sửa lỗi an toàn theo [REVIEW.md](REVIEW.md). **Nên cập nhật ngay.**

### An toàn
- **Không còn mở handle tới game / Riot / Vanguard.** Liệt kê process bằng Toolhelp32 (chỉ đọc tên), chỉ mở handle quyền tối thiểu cho đúng app cần đóng. (C1)
- **Không mất file chưa lưu:** Word, Excel, PowerPoint, Photoshop, Figma, VS Code, Cursor, IDE… chỉ được đóng như bấm nút X; nếu còn hộp "Lưu thay đổi?" thì app được giữ lại và báo cho bạn. Bỏ Office khỏi profile mặc định. (C2)
- Khôi phục sau crash không còn tranh chấp với auto-boost; nếu mở lại app khi đang trong trận thì tiếp tục phiên Boost thay vì khôi phục giữa trận. (C3)
- Chống bấm Boost/tắt Boost chồng nhau (phím tắt + auto cùng lúc). (C4)
- Đang ghi phím tắt mới không còn vô tình bật Boost. (C5)
- Mở rộng danh sách bảo vệ: UniKey/EVKey, BKAV, Kaspersky, ESET, Avast, driver NVIDIA/AMD/Realtek, trợ năng, WebView2, mọi exe của Riot; bảo vệ theo thư mục `C:\Windows`, `Riot Games`. (S1)
- Chỉ dừng service trong danh sách an toàn (không thể dừng Vanguard, âm thanh, firewall, antivirus). (S2)
- `browser.exe` chỉ được đóng khi là Cốc Cốc. (S3)
- Chỉ đóng app trong phiên đăng nhập của bạn; giữ handle nên không kill nhầm PID tái sử dụng. (S4, S5)
- Ghi snapshot trước khi đổi power plan / dừng service, ghi atomic, file hỏng được giữ lại để kiểm tra. (S6, S7)
- Mục khôi phục lỗi được giữ lại để thử lại thay vì bị xoá. (S8)
- Thoát từ khay hệ thống chờ thao tác đang chạy xong rồi khôi phục. (S9)
- Đổi trigger sang "Bấm tay" khi đang auto-boost không còn bị kẹt. (S10)
- Ưu tiên CPU cho game giờ mặc định tắt, mức Above Normal thay vì High, không tự ghi registry khi khởi động. (S12)
- Dừng service có chờ trạng thái Stopped; bật lại chờ StopPending xong. (S15)
- File task khởi động cùng Windows dùng tên ngẫu nhiên (S13 một phần). Task chạy priority bình thường.

### Mới
- Xem trước app sẽ bị đóng (kèm dung lượng RAM) và nhắc lưu công việc trước khi Boost.
- Chọn service từ danh sách an toàn có mô tả tiếng Việt.
- Ghi log ra file + nút **Mở thư mục log** trong Cài đặt. (S18)
- Hỏi lại trước khi khôi phục mặc định, xoá profile, xoá lịch sử.
- Phím tắt: báo khi thiếu Ctrl/Alt, có nút xoá.
- Truy cập bằng bàn phím, viền focus; toast lỗi có nút đóng.

### Mặc định mới (chỉ áp dụng khi cài mới hoặc bấm "Khôi phục mặc định")
- Kích hoạt: **Bấm tay** (trước là "Khi mở client").
- Profile Cân bằng: không còn đóng Office, không dọn RAM standby.

## v0.1.0 — 2026-12-21
- Bản đầu tiên.
