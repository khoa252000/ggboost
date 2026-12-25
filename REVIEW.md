# Review GG Boost v0.1 — 25/12/2026

4 agent review độc lập, song song: **A** An toàn & Vanguard · **B** Rust/Win32 · **C** UX & giao diện · **D** Sản phẩm.
Chưa sửa code. Các phát hiện trùng nhau giữa các agent đã được gộp; cột "Nguồn" ghi agent nào tìm ra.

> **Cập nhật v0.1.1:** đã sửa C1–C5, S1–S10, S12, S15, S18 và một phần S13, S19, S20, S22–S27. Xem [CHANGELOG.md](CHANGELOG.md).

## Tóm tắt

Phần kiến trúc (snapshot/restore, auto-trigger, danh sách bảo vệ) đúng hướng, nhưng **chưa nên phát hành** vì có 4 lỗi nghiêm trọng:

1. **App đang mở handle đọc bộ nhớ tới game và Vanguard**, vi phạm chính nguyên tắc an toàn của dự án. *(đã kiểm tra lại trong mã nguồn sysinfo 0.37.2)*
2. **Có thể mất file Word/Excel chưa lưu**, kể cả khi người dùng không bấm gì (auto-boost mặc định bật).
3. **Khôi phục sau crash có thể làm mất vĩnh viễn trạng thái gốc của máy** (race với watcher).
4. **Race khi bấm Boost 2 lần liên tiếp**, ví dụ phím tắt trùng lúc auto-trigger.

---

## 🔴 Nghiêm trọng

| # | Vị trí | Vấn đề | Cách sửa | Nguồn |
|---|---|---|---|---|
| C1 | `lib.rs:232-236`, `engine.rs:106,164,188` | `sysinfo` gọi `OpenProcess(PROCESS_QUERY_INFORMATION \| PROCESS_VM_READ)` cho **mọi** process (sysinfo `windows/process.rs:71`, kể cả với `ProcessRefreshKind::nothing()`) và giữ handle. Watcher giữ handle VM_READ từ process Admin tới `League of Legends.exe` và `vgc.exe` suốt trận. `everything()` còn đọc PEB/cmdline của mọi process. Vanguard và antivirus coi đây là hành vi đọc bộ nhớ. | Bỏ sysinfo cho phần process. Phát hiện game bằng `CreateToolhelp32Snapshot` + `Process32NextW` (không mở handle). Chỉ mở `PROCESS_QUERY_LIMITED_INFORMATION \| PROCESS_TERMINATE` cho PID cần đóng, sau khi đã lọc tên và danh sách bảo vệ. | A, B |
| C2 | `config.rs:105-108,160,191`, `engine.rs:196-201` | Profile mặc định "Cân bằng" đóng WINWORD/EXCEL/POWERPNT/Photoshop/Figma. Hộp "Lưu thay đổi?" chặn WM_CLOSE, 5 giây sau bị kill nên **mất file chưa lưu**. Trigger mặc định là `OnClient`, nên chỉ cần mở LoL là xảy ra. | Bỏ app soạn thảo khỏi profile mặc định. Với nhóm app "tài liệu" thì không bao giờ kill: bỏ qua và báo "còn mở, chưa lưu". Biến kill-sau-timeout thành tuỳ chọn riêng cho từng app. Trigger mặc định là `manual`, hoặc hỏi ở lần chạy đầu. | A, C |
| C3 | `lib.rs:512-525`, `engine.rs:261` | Khôi phục snapshot cũ chạy async **sau** khi watcher đã chạy. Nếu app crash giữa trận rồi mở lại: (a) watcher có thể boost trước, ghi đè `snapshot.json` bằng trạng thái "đã boost", làm mất trạng thái gốc vĩnh viễn; (b) nếu không thì restore, mở lại app, 2 giây sau lại boost và đóng app giữa trận. | Nạp snapshot cũ vào `AppState.snapshot` ngay trong `manage()`. Nếu game đang chạy thì **nhận lại** snapshot đó, không restore. Chỉ `spawn_watcher` sau khi đã quyết định xong. Không bao giờ ghi đè file snapshot đang tồn tại. | A, B |
| C4 | `lib.rs:127-131,165-170` | TOCTOU: kiểm tra `snapshot` trước rồi mới `busy.swap`. Hai lần boost sát nhau có thể chạy liên tiếp, và lần 2 ghi đè snapshot với `prev_power_plan=High` và `stopped_services=[]`, nên restore không trả được plan và service gốc. `do_restore` cũng có race tương tự (mở lại app 2 lần). | Lấy `busy` trước (CAS guard + reset trong `Drop`), rồi mới kiểm tra lại snapshot. | B |
| C5 | `Settings.tsx:18-40`, `lib.rs:212-218` | Phím tắt toàn cục vẫn đăng ký khi đang ghi phím tắt mới. Bấm lại `Ctrl+Alt+B` để đổi thì app bật Boost và đóng app. | Bỏ đăng ký khi ô ghi phím được focus, đăng ký lại khi blur. | C |

## 🟠 Nên sửa

### An toàn & khôi phục
| # | Vị trí | Vấn đề | Cách sửa | Nguồn |
|---|---|---|---|---|
| S1 | `engine.rs:16-29` | Danh sách PROTECTED thiếu: `Riot Client.exe`, `msedgewebview2.exe` (chính UI của GG Boost), **UniKeyNT.exe / EVKey64.exe** (bộ gõ tiếng Việt, đóng là không chat được), driver GPU/âm thanh (`nvcontainer`, `nvdisplay.container`, `RadeonSoftware`, `RtkAudUService64`, `Nahimic*`), AV (**Kaspersky `avp.exe`, BKAV `Bkav*.exe`**, ESET `ekrn/egui`, Avast), trợ năng (`narrator`, `magnify`, `osk`), `TextInputHost`, `LogonUI`. | Mở rộng danh sách, thêm luật theo đường dẫn (`C:\Windows\`, `\Riot Games\`). Làm mờ các mục này trong UI. | A |
| S2 | `engine.rs:303-319`, `windows.rs:167` | Không có danh sách bảo vệ cho **service**: người dùng có thể dừng `vgc` (Vanguard phải khởi động lại máy), `Audiosrv`, `EventLog`, `BFE`, `mpssvc`… | Chỉ cho phép một allowlist service đã biết là an toàn. | A |
| S3 | `config.rs:117` | `browser.exe` (Cốc Cốc) là tên quá chung (Yandex Browser và nhiều app khác cũng dùng). | So khớp theo đường dẫn có chứa `CocCoc`. | A |
| S4 | `engine.rs:154-178` | Đóng process ở **mọi session**: với quyền Admin, app đóng luôn Chrome/Word của user khác đang đăng nhập. | Lọc theo `ProcessIdToSessionId == session hiện tại`. | A |
| S5 | `engine.rs:196-201` | Kill theo PID sau timeout nên có nguy cơ PID đã bị tái sử dụng cho process khác, mà không kiểm tra lại danh sách bảo vệ. | Giữ handle mở từ lúc liệt kê, hoặc kiểm tra lại tên + thời điểm tạo process trước khi kill. | A, B |
| S6 | `engine.rs:208-227,265-270` | Đổi power plan hay dừng service **trước** khi ghi lại vào snapshot. Crash đúng lúc đó thì máy kẹt ở trạng thái đã đổi. | Ghi ý định vào snapshot trước, rồi mới thực hiện. | A, B |
| S7 | `engine.rs:232-243` | Ghi snapshot không atomic, lỗi bị bỏ qua. File hỏng thì `load` trả `None` trong im lặng, và máy kẹt ở Ultimate + DVR tắt vĩnh viễn. | tmp + rename (giống `config.rs`), giữ `.bak`, cảnh báo khi parse lỗi. | A |
| S8 | `engine.rs:418` | `restore` xoá snapshot kể cả khi có bước thất bại, nên không còn cơ hội thử lại. | Giữ lại các mục lỗi trong snapshot, thử lại ở lần mở sau và hiện ra UI. | A, B |
| S9 | `lib.rs:486-491` | Bấm Thoát ở tray khi đang Boost/restore: `do_restore` trả lỗi "busy" rồi app thoát luôn, máy kẹt ở trạng thái Boost. | Chờ `busy` về false (có timeout), restore xong mới thoát. | B |
| S10 | `lib.rs:245-250` | Đang auto-boost mà đổi trigger sang "Bấm tay" thì app không bao giờ tự restore. | Restore khi trigger thay đổi. | A |
| S11 | `tauri.conf.json` | Gỡ cài đặt để lại: trạng thái Boost, key IFEO trong HKLM, scheduled task trỏ tới exe đã mất, plan Ultimate đã nhân bản. | Thêm NSIS uninstall hook chạy `ggboost.exe --cleanup`. | A |
| S12 | `lib.rs:463-468`, `config.rs:183` | IFEO priority High **mặc định bật** và được ghi âm thầm vào HKLM mỗi lần khởi động, kể cả khi người dùng đã tự xoá. Process Lasso còn khuyên không nâng game lên High vì có thể gây giật. | Mặc định tắt, chỉ ghi khi bật từ Cài đặt. Cân nhắc dùng AboveNormal (`CpuPriorityClass=6`). | A, D |

### Bảo mật (vì app chạy quyền Admin)
| # | Vị trí | Vấn đề | Cách sửa | Nguồn |
|---|---|---|---|---|
| S13 | `windows.rs:337-339` | File XML của task ghi ra `%TEMP%\ggboost_task.xml` cố định rồi mới import bằng schtasks quyền cao. Process quyền thường có thể tráo file để tạo task chạy quyền cao nhất. | Dùng COM ITaskService, hoặc tên file ngẫu nhiên tạo độc quyền. Chỉ cho autostart khi exe nằm trong Program Files. | A |
| S14 | `lib.rs:434-436` | `config.json` và `snapshot.json` nằm trong %APPDATA% mà user thường ghi được, nhưng lại điều khiển hành động Admin (dừng/bật service nào). Đây là một dạng vượt UAC. | Kiểm tra theo allowlist service (S2), hoặc lưu trạng thái ở ProgramData có ACL Admin. | A |

### Độ đúng Win32
| # | Vị trí | Vấn đề | Cách sửa | Nguồn |
|---|---|---|---|---|
| S15 | `windows.rs:167-170` | `service_stop` không chờ trạng thái STOPPED. Restore nhanh thì gặp StopPending, StartService lỗi. Service có dependent thì lỗi 1051. wuauserv/BITS/DoSvc là trigger-start nên thường tự bật lại giữa trận. | Poll `query_status` tới khi Stopped (timeout ~10s); chờ StopPending trước khi Start; giải thích khi bỏ qua. | B |
| S16 | `engine.rs:222`, `PLAN_HIGH` | Laptop Modern Standby chỉ có plan Balanced, nên `/setactive` High thất bại. | Phát hiện qua `powercfg /a`. Dùng power mode overlay "Best performance" (`PowerSetActiveOverlayScheme`, GUID `ded574b5-45a0-4f42-8737-46345c09c238`). | B, D |
| S17 | `lib.rs:282-327,390-404` | Command đồng bộ của Tauri v2 chạy trên **main thread**: `save_config` gọi schtasks và ghi registry, làm UI đứng hình. | Chuyển sang `async` + `spawn_blocking`. | B |
| S18 | `Cargo.toml` | Có gọi `log::` nhưng **không cài logger nào**, nên mọi log đều bị bỏ đi. Người dùng báo lỗi sẽ không có gì để xem. | `tauri-plugin-log` (thư mục log, có xoay vòng) + nút "Mở thư mục log". | A, B |
| S19 | `lib.rs:221-226`, `config.rs:188` | Ping đo TCP tới `8.8.8.8:53` mỗi 2 giây, có thể chồng lấn khi bị timeout 1,5 giây. Một số nhà mạng chặn TCP/53. Không phản ánh ping vào game. | Ping server Riot VN, cache kết quả, không bắt đầu ping mới khi ping cũ chưa xong. | B, C, D |

### UX
| # | Vị trí | Vấn đề | Cách sửa | Nguồn |
|---|---|---|---|---|
| S20 | `Dashboard.tsx:65-87` | Trước khi Boost không có xem trước app nào sẽ bị đóng, không có lời nhắc lưu công việc. | Dưới nút: "Sẽ đóng: Chrome (1.2 GB), Discord… · dừng 6 service" (giao của `list_processes` ∩ `close_apps`). | C |
| S21 | `Dashboard.tsx:70-71` | Boost mất 5–20 giây mà chỉ hiện "…". | Emit event `boost_step` từ `engine::step`, hiện checklist chạy trực tiếp. | C |
| S22 | `lib.rs:319-327` | `reset_config` không áp lại side effect (hotkey, autostart, IFEO). Sau reset, UI báo autostart tắt nhưng task vẫn còn. | Dùng chung logic so sánh với `save_config`. | C |
| S23 | `Settings.tsx:113`, `Profiles.tsx:345`, `History.tsx:182` | Khôi phục mặc định, xoá profile, xoá lịch sử chạy ngay, không hỏi lại. | Hộp xác nhận hoặc toast hoàn tác. | C |
| S24 | `Profiles.tsx:233-297`, `App.tsx:41-48` | Mỗi phím gõ trong ô tên gọi `save_config` (ghi disk + kiểm tra hotkey/autostart/IFEO). Cho phép tên rỗng. `saveCfg` dùng `cfg` cũ trong closure nên hai lần lưu nhanh ghi đè nhau. | Bản nháp cục bộ + lưu khi blur hoặc debounce 400ms. Cập nhật kiểu functional, refetch khi lỗi. | C |
| S25 | `App.css:267,397` | Ẩn radio bằng `display:none` và `outline:none` khiến không dùng được bằng bàn phím, không thấy focus đang ở đâu. | CSS visually-hidden + `:focus-visible`. | C |
| S26 | `Dashboard.tsx:100`, `lib.rs:340` | Tắt Boost tay trong phiên tự động thì auto bị tạm khoá tới khi thoát LoL, nhưng người dùng không được báo. | Chip trạng thái trigger + toast "Sẽ không tự bật lại cho tới khi thoát LoL". | C |
| S27 | `engine.rs:295,327` | Lỗi hiện nguyên văn chuỗi Windows/tiếng Anh. | Chuyển lỗi phổ biến (access denied, service not found…) thành giải thích tiếng Việt + gợi ý cách xử lý. | C |

## 🟡 Nhỏ
- `windows.rs:81-85`: `AdjustTokenPrivileges` vẫn trả thành công khi không cấp được quyền; cần kiểm tra `GetLastError()==1300` để báo lỗi rõ ràng. *(B)*
- `windows.rs:34,38`: output powercfg theo bảng mã OEM, `from_utf8_lossy` làm lỗi tiếng Việt bị vỡ font. *(B)*
- `windows.rs:323`: task `<Priority>7</Priority>` khiến chính GG Boost chạy với priority thấp, nên dùng 4–5. *(B)*
- `engine.rs:214`: `power_list` lỗi thì mỗi lần Boost lại nhân bản thêm một plan Ultimate. *(B)*
- `lib.rs` nhiều chỗ `.lock().unwrap()` + `panic="abort"` nên một panic là app tắt; dùng `unwrap_or_else(PoisonError::into_inner)`. *(B)*
- `windows.rs:49-63`: dùng PowerShell ẩn với `-Verb RunAs` dễ bị AV gắn cờ; nên dùng `ShellExecuteExW("runas")`. *(A)*
- `windows.rs:121-127`: `explorer.exe <path>` hiểu nhầm đường dẫn có dấu phẩy. *(A)*
- Hotkey: bấm phím không kèm modifier thì không có phản hồi, không có nút xoá phím tắt. *(C)*
- Toast lỗi tự biến mất sau 4,5 giây, thiếu `aria-live`. *(C)*
- Polling stats vẫn chạy khi cửa sổ đang ẩn xuống tray. *(C)*
- Icon emoji hiển thị lỗi trên Win10, nên đổi sang SVG (lucide). *(C)*
- Lịch sử không tự làm mới khi một phiên kết thúc. *(C)*

## Kết luận về 8 điểm nghi ngờ ban đầu

| Điểm nghi ngờ | Kết luận |
|---|---|
| `service_stop` không chờ service dừng hẳn | ✅ Xác nhận (S15) |
| Profile Cân bằng kill Word/Excel → mất dữ liệu | ✅ Xác nhận (C2) |
| `browser.exe` quá chung | ✅ Xác nhận (S3) |
| Modern Standby không có plan High | ✅ Xác nhận về logic, chưa test trên máy thật (S16) |
| Khôi phục snapshot cũ cả khi game đang chạy | ✅ Xác nhận, còn tệ hơn vì có race với watcher (C3) |
| Ping TCP tới 8.8.8.8 không phản ánh ping game | ✅ Xác nhận; chạy ở `spawn_blocking` nên không khoá UI, nhưng có thể chồng lấn (S19) |
| Không có log ra file | ✅ Xác nhận, còn tệ hơn vì không có logger nào (S18) |
| Test chỉ cover logic thuần | ✅ Xác nhận: 6 test, chưa có gì cho state machine boost/restore. Đề xuất tách `Platform` trait để mock. |

---

## Ý tưởng sản phẩm (agent D)

**Nhận định:** gần hết tính năng hiện tại là "dọn nền". Trên laptop yếu, FPS thật lại phụ thuộc vào **GPU nào đang chạy game, có cắm sạc không, nhiệt độ, và setting đồ hoạ trong game**.

### Nên bỏ hoặc hạ xuống (gimmick)
- **Dọn RAM standby:** Windows tự giải phóng khi cần, purge xong lại phải đọc lại từ đĩa. Mặc định tắt, chỉ chạy khi RAM trống dưới ~500 MB.
- **Flush DNS:** không ảnh hưởng ping trong trận.
- **CPU priority High:** xem S12.
- **Ultimate Performance trên laptop:** CPU nóng hơn nên throttle sớm hơn. Laptop dùng High hoặc "Best performance".
- **QoS DSCP (#4 trong roadmap):** nhà mạng thường bỏ qua DSCP, nên hạ ưu tiên.
- **Timer resolution, Nagle/TcpAckFrequency, bcdedit/HPET:** không có tác dụng với LoL hoặc khó hoàn tác.
- **Tuyệt đối không bundle kernel driver** (đọc nhiệt độ, overclock), vì Vanguard có thể chặn.

### Top 10 tính năng

| # | Tính năng | Lợi ích | Công sức | Rủi ro Vanguard |
|---|---|---|---|---|
| 1 | **Ép LoL chạy GPU rời** (`HKCU\Software\Microsoft\DirectX\UserGpuPreferences`) | Laptop Optimus hay chạy LoL bằng GPU tích hợp. Chuyển sang GPU rời có thể tăng FPS gấp nhiều lần | S | Không |
| 2 | **Cảnh báo chưa cắm sạc** + power mode "Best performance" | Chạy pin là nguyên nhân tụt FPS số 1 trên laptop | S | Không |
| 3 | **"Khám máy" một click**: Game Mode, HAGS, windowed optimizations, RAM single-channel, driver GPU cũ, ổ đĩa đầy | Phát hiện cấu hình xấu người dùng không biết | S–M | Không |
| 4 | **Preset `game.cfg`** cho máy yếu (backup, chỉ ghi khi game đã đóng) | Mức tăng FPS lớn nhất có thật | M | Không |
| 5 | **Đo FPS / 1% low bằng PresentMon** (ETW, không mở handle vào game) | Chứng minh tool có tác dụng, đồng thời là nội dung YouTube | M | Thấp |
| 6 | **Chỉ báo throttle/nhiệt** (PDH, NVML/ADLX user-mode) | Giải thích "vì sao giật sau 15 phút" | M | Thấp |
| 7 | **ProBalance-lite**: hạ tiến trình nền bằng EcoQoS thay vì đóng | Giữ được Zalo/Chrome mà vẫn bớt tranh CPU | M | Thấp |
| 8 | **Ping server LoL VN thật** + jitter/loss + cảnh báo Wi-Fi | Ping hiện tại không có ý nghĩa | M | Không |
| 9 | **Kiểm tra app khởi động cùng Windows** (chỉ đề xuất, người dùng xác nhận) | Laptop yếu hay bị chậm vì quá nhiều app tự chạy | S | Không |
| 10 | **Auto-update + code signing** (SignPath miễn phí cho dự án OSS) | Bớt cảnh báo SmartScreen/AV, người dùng tin để cài | M | Không |

> Lưu ý từ agent D: các key `GpuPreference=2;`, HAGS, `DirectXUserGlobalSettings` là theo kiến thức sẵn có, cần kiểm tra trên một máy Win11 thật trước khi code.

---

## Đề xuất thứ tự làm

1. **v0.1.1 — sửa an toàn (bắt buộc trước khi test #2):** C1, C2, C3, C4, C5, S1, S2, S6–S9, S12, S18.
2. **v0.2 — "Laptop mode":** ý tưởng #1, #2, #3, #9 + S16, S20, S21 + hạ mặc định RAM purge/IFEO.
3. **v0.3 — đo được hiệu quả:** #5 (PresentMon) trước, rồi #4 (game.cfg), #8.
4. **Sau đó:** bảo mật S13/S14, UX còn lại, #10, i18n. Hạ QoS DSCP xuống cuối.
