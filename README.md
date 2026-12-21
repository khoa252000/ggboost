# ⚡ GG Boost

Tool tối ưu Windows cho **League of Legends**. Bấm một nút (hoặc để tool tự kích hoạt khi mở LoL): máy đóng app nặng, dừng service nền, chuyển sang power plan hiệu năng cao. Chơi xong mọi thứ tự trả về như cũ.

> GG Boost là dự án cá nhân, không liên kết với Riot Games. "League of Legends" là thương hiệu của Riot Games, Inc.

## Tính năng

| Nhóm | Tính năng |
|---|---|
| **Boost** | Đóng app theo danh sách (gửi lệnh đóng như bấm X, chờ rồi mới buộc tắt) · dừng service Windows (Update, Search, SysMain, Telemetry…) · power plan High/Ultimate Performance (tự tạo Ultimate) · tắt Xbox Game Bar/Game DVR · dọn RAM standby · flush DNS |
| **Tự động** | Tự bật khi mở client LoL hoặc khi vào trận, tự tắt khi thoát game · phím tắt toàn cục (mặc định `Ctrl+Alt+B`) · icon ở khay hệ thống |
| **Profile** | 3 profile có sẵn: Nhẹ / Cân bằng / Hardcore · tạo, nhân bản, chỉnh sửa · chọn app từ danh sách đang chạy, kèm dung lượng RAM |
| **Theo dõi** | CPU, RAM, ping thời gian thực · trạng thái LoL (client / trong trận) · báo cáo từng bước của lần Boost gần nhất · lịch sử phiên |
| **An toàn** | Snapshot trạng thái ra disk, tự khôi phục nếu app hoặc máy tắt giữa chừng · danh sách bảo vệ (Windows, Riot Client, Vanguard, Defender) không bao giờ bị đóng · mở lại app đã đóng với quyền thường (không kế thừa quyền Admin) |
| **Hệ thống** | CPU priority High cho game qua registry IFEO · khởi động cùng Windows qua Task Scheduler (không hiện UAC mỗi lần đăng nhập) · chạy một instance duy nhất |

## Về Riot Vanguard

GG Boost **không** mở handle, đọc hay ghi bộ nhớ, inject hay đổi priority trực tiếp vào tiến trình game, Riot Client hoặc Vanguard. Ưu tiên CPU được đặt qua key `Image File Execution Options\League of Legends.exe\PerfOptions`, do Windows tự áp dụng khi game khởi động.

## Cài đặt

Tải file `GG Boost_x.y.z_x64-setup.exe` ở mục [Releases](../../releases), hoặc lấy bản build mới nhất trong tab **Actions → Build → Artifacts**.

Bản release yêu cầu quyền Admin, vì dừng service, đổi power plan và ghi registry HKLM đều cần quyền này.

## Phát triển

Yêu cầu: Node 22, Rust stable, [các thành phần Tauri cho Windows](https://tauri.app/start/prerequisites/).

```bash
npm install
npm run tauri dev      # bản dev chạy quyền thường; bấm "Chạy lại với quyền Admin" trong app
npm run tauri build    # tạo installer NSIS + MSI
cd src-tauri && cargo test
```

Trên Linux/macOS, app vẫn chạy được để làm UI; mọi thao tác hệ thống trả về "Chỉ hỗ trợ Windows".

### Cấu trúc

```
src/                    React + TypeScript UI
  pages/                Dashboard · Profiles · History · Settings
src-tauri/src/
  lib.rs                Tauri setup, tray, phím tắt, watcher, commands
  engine.rs             Boost / restore, snapshot, danh sách bảo vệ
  config.rs             Profile và cài đặt (JSON trong %APPDATA%)
  platform/windows.rs   Win32: power plan, service, registry, WM_CLOSE, standby RAM
  platform/stub.rs      Bản giả lập cho OS khác
```

### Phát hành

Đẩy tag `v*` (vd `git tag v0.1.0 && git push --tags`) thì GitHub Actions sẽ build và tạo bản nháp Release.

## License

MIT
