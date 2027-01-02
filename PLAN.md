# QCTaskManager: kế hoạch kỹ thuật

"App trước" trong file này là một app Windows khác của chủ dự án, viết cùng công nghệ; code cần dùng được chép sang đây.
Các mục A nhắc trong file là phần dành cho chủ dự án, chỉ mục A4 và A8 được chép vào repo.

## Mục A4: lựa chọn của chủ dự án

| Việc | Lựa chọn |
|---|---|
| Tên app | QCTaskManager |
| Yêu cầu số 1 | Nhẹ và nhanh hơn Task Manager |
| Thay Task Manager | Thay hẳn, cùng thứ tự tab và cách dùng, tab nằm ở cột trái (đổi ngày 29/12/2026), xóa `taskmgr.exe` gốc |
| Tab Lịch sử ứng dụng | Bỏ |
| Tab Vì sao chậm, tab Tăng tốc | Có ở bản 0.7.0 đến 1.4.0, bỏ hẳn từ 1.5.0 (chủ dự án chọn ngày 02/01/2027) |
| Thêm ở 1.5.0 | Sức khỏe ổ đĩa, Kết nối mạng, báo app rò rỉ tài nguyên, file đang bị app nào giữ |
| Nơi build | GitHub, repo public |
| Giấy phép | GPL-2.0-or-later |
| Phạm vi 1.0.0 | Làm đủ, có nút đóng app |

## A8. Cách cứu khi không mở được Task Manager nào

Bấm phím Windows, gõ `cmd`, chuột phải **Command Prompt**, chọn **Run as administrator**, dán lần lượt hai dòng, mỗi dòng một lần Enter:

```
reg delete "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe" /v Debugger /f
sfc /scanfile=C:\Windows\System32\taskmgr.exe
```

Dòng đầu bỏ việc chuyển hướng (báo không tìm thấy thì bỏ qua). Dòng sau lấy lại file gốc từ kho của Windows. Cách này phải thử đạt trên máy ảo trước khi có nút xóa.

Taskbar cũng chết thì bấm Ctrl+Alt+Delete, chọn biểu tượng nguồn để khởi động lại máy. Nên chép hai dòng trên ra điện thoại.

---

# PHẦN B. DÀNH CHO AI VIẾT CODE

Người dùng gọi là "chủ dự án", không biết lập trình. Ký hiệu: **[WR]** là học từ WinRust, **[ĐX]** là đề xuất của kế hoạch này và đổi được, **[ĐO]** là mục tiêu cần đo, chưa phải kết quả.

## B1. Luật

0. **Nhẹ và nhanh hơn Task Manager là yêu cầu cao nhất, đứng trên mọi tính năng.** Tiêu chí ở mục B3. Tính năng làm rớt một dòng "bắt buộc" thì tối ưu, chuyển sang mặc định tắt, hoặc bỏ và báo chủ dự án. Không nới tiêu chí để cho qua. Không báo "nhẹ hơn" khi chưa có số đo trên máy đích.
1. Mỗi phiên làm **một** giai đoạn ở mục B9. Đạt hết tiêu chí mới sang giai đoạn sau.
2. App **chỉ đọc**, trừ đúng hai nhóm: các hành động liệt kê ở mục B6, thay và xóa Task Manager ở mục B8a. Không tự làm việc nào trong đó khi người dùng chưa bấm. Không kết nối mạng, không chạy ngầm.
3. Mọi lệnh đóng tiến trình nằm trong `src/act/`. Thêm bài thử quét mã nguồn, báo lỗi nếu nơi khác gọi `TerminateProcess` hoặc gửi `WM_CLOSE` cho app khác (mẫu: `tests/delete_guard.rs` của app trước). Bài thử tương tự cho ghi registry và đổi cài đặt: chỉ được ở `src/replace/` và `src/act/`.
4. Khi phát triển, chỉ đóng tiến trình do chính bài thử mở ra. Không thử trên app của chủ dự án. Việc xóa hay thay `taskmgr.exe` chỉ được thử trên máy ảo. Bài thử ghi registry chỉ chạy trên máy ảo GitHub, hoặc trên một khóa thử riêng trong `HKCU\Software\QCTaskManager\Test`; không đổi cài đặt thật của máy chủ dự án.
5. Không đoán API hay ý nghĩa một tiến trình. Tra tài liệu Microsoft; không tra được thì ghi `// CHƯA XÁC MINH`, không bật, và báo. Ngoại lệ thứ nhất: hai lệnh `NtQuerySystemInformation` nêu ở mục B5, được bật khi bài thử đối chiếu ở đó đạt. Ngoại lệ thứ hai, chủ dự án đồng ý ngày 01/01/2027: hai hàm 135, 136 của `uxtheme.dll` và tên `DarkMode_Explorer`, chỉ để làm tối thực đơn và thanh cuộn (`src/ui/dark.rs`); thiếu thì để sáng.
6. Đọc lỗi thì hiện "Không đọc được", **không hiện 0**. Số 0 giả làm kết luận sai.
7. Không `unwrap()`/`expect()` trên dữ liệu hệ thống. Mỗi `unsafe` có `// SAFETY:`. Handle bọc để tự đóng.
8. Chỉ thêm thư viện khi chủ dự án đồng ý. Bản đầu chỉ dùng crate `windows`.
9. Giao diện, thông báo và CHANGELOG bằng tiếng Việt dễ hiểu.
10. Chỉ báo "xong" khi có kết quả kiểm tra thật. Phần nào chưa thử thì nói rõ.
11. Phát hành theo `CLAUDE.md` ở gốc repo (version, CHANGELOG, tag, Release, dọn thư mục tạm). Kế hoạch này không thay quy tắc đó.
12. **Repo public.** Trước mỗi lần đẩy, rà cả code, `PLAN.md`, ảnh, file kết quả đo và lịch sử commit: không có tên thật, email, đường dẫn `C:\Users\...`, token, tên repo private. Commit bằng email `noreply` của GitHub. Code chép từ app trước cũng phải rà như vậy. Tạo repo public hoặc chuyển sang public là việc phải hỏi chủ dự án ngay trước khi làm.

## B2. Máy đích

| Mục | Giá trị |
|---|---|
| Windows | Windows 10 IoT Enterprise LTSC 2021 (21H2), 64-bit. Tối thiểu bản 2004, giống app trước |
| CPU | 2 nhân, 4 luồng, không có Turbo |
| RAM | 8 GB |
| Loại ổ đĩa | SSD (chủ dự án cho biết). App vẫn tự đọc loại ổ, không ghi cứng |

Hệ quả cần nhớ: CPU có 4 luồng nên một app đơn luồng chạy hết sức chỉ hiện **25%**. Ngưỡng CPU phải tính theo số luồng, không đặt cứng 50% hay 80%.

Ổ là SSD nên phản hồi chậm thường xuyên thì đáng chú ý, không coi là bình thường như HDD.

## B3. Hiệu năng: phải thắng Task Manager [ĐO]

| Chỉ số | Bắt buộc | Mục tiêu |
|---|---|---|
| Từ lúc gọi tới lúc danh sách có dữ liệu | Nhanh hơn Task Manager | ≤ 0,5 giây khi mở lại, ≤ 1 giây ở lần đầu sau khi bật máy |
| RAM riêng, tab Tiến trình | Ít hơn Task Manager | ≤ 50% của Task Manager và ≤ 15 MB |
| CPU khi mở, làm mới 1 giây, tab Tiến trình | Ít hơn Task Manager | ≤ 50% của Task Manager và ≤ 1% toàn máy |
| CPU khi mở, tab Hiệu năng và Chi tiết | Ít hơn cùng tab của Task Manager | ≤ 1% toàn máy |
| CPU khi thu nhỏ | Không nhiều hơn Task Manager | Gần 0%: chỉ đọc danh sách tiến trình mỗi phút một lần để tìm app rò rỉ (mục B8b) |
| Cuộn, đổi tab, sắp xếp | Không giật | Mỗi lần ≤ 50 ms |
| File exe | | ≤ 2 MB |

Mục tiêu là đích phấn đấu, chưa có số đo nào chứng minh. Cột "Bắt buộc" là điều kiện phát hành 1.0.0 và điều kiện bật thay Task Manager ở giai đoạn 7.

**Cách đo cho công bằng** (`scripts/so-voi-taskmgr.ps1`):
- Cùng máy đích, cùng cỡ cửa sổ, cùng tab, cùng tốc độ làm mới 1 giây (mức Normal của Task Manager), cùng lúc có số tiến trình như nhau.
- Đo xen kẽ hai app, mỗi app 5 lần, lấy số giữa. Lần đầu sau khi bật máy đo riêng.
- CPU lấy hiệu `QueryProcessCycleTime` trong 60 giây, ghi kèm số của `GetProcessTimes` để đối chiếu. Thử trên máy ảo ngày 25/12/2026: `GetProcessTimes` cho Task Manager 0% ở mọi tab trong 5 giây, vì nó đếm theo nấc 15,6 ms. RAM lấy `Working Set - Private`. Không lấy số do chính app hiển thị.
- Lúc mở: cả hai app đều tính tới khi danh sách có từ 5 dòng. Task Manager đếm bằng UI Automation, QCTaskManager đếm bằng `LVM_GETITEMCOUNT` rồi đợi vẽ xong, vì PowerShell không đọc được `SysListView32` qua UI Automation. Ghi kèm mốc sớm nhất có thể, để biết cách dò có làm Task Manager trông chậm hơn thật không. Không tính cửa sổ trống là đã mở xong.
- Task Manager chạy quyền cao nên script cũng phải chạy quyền quản trị. Phải đo Task Manager khi chưa bật thay thế.
- Máy ảo GitHub chỉ dùng để phát hiện bản mới nặng hơn bản cũ, không dùng để kết luận thắng Task Manager.
- Ghi mọi số vào `docs/do-hieu-nang.md`, kể cả lần thua.

**Cách làm cho nhẹ (bắt buộc theo):**
1. **Mỗi tab chỉ đọc thứ nó cần.** Rời tab thì đóng bộ đếm của tab đó. Dịch vụ, Khởi động, Người dùng không đọc theo nhịp nếu không đang mở.
2. **Mở là hiện ngay:** vẽ cửa sổ và danh sách tên, RAM từ lần đọc đầu; CPU hiện sau khi có lần đọc thứ hai (khoảng 0,3 giây). PDH, icon, tên hãng, tên dịch vụ nạp sau ở luồng đọc.
3. **Chỉ vẽ lại ô đổi số.** So chuỗi hiển thị mới và cũ, chỉ `LVM_REDRAWITEMS` dòng đang nhìn thấy. `LVM_SETITEMCOUNT` kèm `LVSICF_NOINVALIDATEALL | LVSICF_NOSCROLL`.
4. **Icon và tên file chỉ đọc cho dòng đang nhìn thấy**, một lần cho mỗi đường dẫn.
5. **Không cấp phát lại mỗi nhịp:** dùng lại vùng nhớ đọc tiến trình, bảng và chuỗi.
6. Biểu đồ vẽ GDI vào một ảnh đệm, mỗi nhịp vẽ một lần, không hoạt ảnh.
7. Thu nhỏ hoặc bị che hết thì dừng vẽ; thu nhỏ thì dừng cả đọc, trừ một lần mỗi phút để tìm app rò rỉ.
8. Mỗi giai đoạn dán bảng so với giai đoạn trước. RAM hoặc CPU tăng trên 10% thì phải giải thích.

## B4. Công nghệ và cấu trúc

- Rust edition 2024, crate `windows` 0.101 (cùng bản với app trước), Win32 thuần với control có sẵn (ListView ảo, ListBox), phần tô màu và biểu đồ vẽ bằng GDI. Không Tauri, không egui, không vẽ bằng GPU.
- Một file exe, chạy được ngay không cần cài. Chỉ khi bật thay Task Manager thì app mới tự chép vào Program Files (mục B8a). Cấu hình build, manifest và `.cargo/config.toml` chép từ app trước, **trừ** một chỗ: manifest để `asInvoker` thay cho `requireAdministrator` (lý do ở mục B7).
- Không dùng crate `sysinfo` như WinRust: nó mở từng tiến trình để hỏi, và cột bộ nhớ của nó là working set gồm cả phần dùng chung, cộng nhiều tiến trình sẽ đếm trùng.

```
src/
  main.rs      khởi động, một cửa sổ duy nhất
  read/        đọc số liệu từ Windows, chỉ đọc
    process.rs   danh sách tiến trình
    counters.rs  PDH: ổ đĩa
    connection.rs, health.rs, holder.rs   kết nối mạng, sức khỏe ổ, app giữ file
    system.rs    CPU, RAM, thời gian mở máy, dung lượng ổ C
    window.rs    cửa sổ đang mở, cửa sổ treo
    service.rs   dịch vụ và tên theo PID
    net.rs, gpu.rs, startup.rs, session.rs   chỉ chạy khi tab hoặc cột của nó đang mở
  model/       tính %, gộp nhóm, sắp xếp (không gọi Windows)
  act/         nơi DUY NHẤT được đóng tiến trình, đổi dịch vụ, app khởi động
  replace/     bật, tắt việc thay Task Manager
  ui/          cửa sổ, 8 tab, biểu đồ, hộp thoại
  win/         bọc handle, đọc phiên bản file, icon
tests/
```

`model` nhận dữ liệu vào, trả kết quả ra, nên thử được trên Linux mà không cần Windows.

**Luồng chạy:** một luồng đọc, một luồng giao diện. Tốc độ làm mới như Task Manager: Nhanh 0,5 giây, Thường 1 giây (mặc định), Chậm 4 giây, Tạm dừng, và F5 để làm mới ngay. Luồng đọc chờ bằng `WaitForSingleObject` trên một event, đọc xong thì gửi kết quả qua `PostMessageW`. Thu nhỏ cửa sổ thì dừng đọc. Mở lại thì đọc ngay để làm mốc mới. Đọc trong luồng giao diện làm cuộn bị giật [WR `data/gather.rs`].

**Build.** Chính: GitHub Actions trên máy Windows, repo public. Dự phòng khi GitHub từ chối chạy: build trên Linux, đích `x86_64-pc-windows-gnu` với `gcc-mingw-w64-x86-64`. Cấu hình của app trước có thể viết riêng cho MSVC (cờ link, nhúng manifest và icon), nên giai đoạn 0 phải kiểm tra exe có đủ icon, manifest, thông tin phiên bản, và chỉ nạp DLL từ System32. Bài thử Windows: `cargo test --no-run` tạo exe thử, gửi kèm một file `.bat` chạy hết và ghi kết quả ra file văn bản. Không coi kết quả chạy trên Wine là đạt.

**Không lưu lịch sử ra đĩa.** Chỉ giữ 60 giây gần nhất của biểu đồ và 12 mốc của phần tìm rò rỉ trong RAM.

## B5. Lấy từng con số ở đâu

| Số | Cách đọc | Lưu ý |
|---|---|---|
| Danh sách tiến trình, PID, tiến trình cha, giờ tạo, CPU, RAM, đọc ghi | Một lần gọi `NtQuerySystemInformation(SystemProcessInformation)` | Xem khung bên dưới |
| CPU toàn máy | `GetSystemTimes`, lấy hiệu hai lần đọc | Kernel đã gồm idle: bận = kernel + user − idle |
| % CPU một tiến trình | Hiệu (kernel + user) ÷ (thời gian trôi × số luồng CPU) | Khóa theo PID **và** giờ tạo, vì Windows dùng lại PID |
| RAM còn trống | `GlobalMemoryStatusEx` | |
| Ổ đĩa bận bao nhiêu % | PDH `\PhysicalDisk(*)\% Idle Time`, lấy 100 trừ đi | Không dùng `% Disk Time`, số này vượt quá thực tế khi có nhiều yêu cầu cùng lúc [WR `perf/disk.rs`]. Lấy ổ bận nhất, bỏ `_Total` |
| Ổ đĩa là SSD hay HDD | `DeviceIoControl` với `IOCTL_STORAGE_QUERY_PROPERTY`, `StorageDeviceSeekPenaltyProperty`, mở `\\.\PhysicalDriveN` với quyền truy cập 0 | Đọc một lần. Số N và chữ ổ lấy từ tên bộ đếm PDH (ví dụ `0 C:`). Ổ không trả lời thì ghi "Không rõ loại ổ" |
| Ổ đĩa phản hồi chậm | PDH `\PhysicalDisk(*)\Avg. Disk sec/Transfer` × 1000 | Đơn vị ms. Chỉ ở tab Hiệu năng |
| Sức khỏe ổ NVMe | `IOCTL_STORAGE_QUERY_PROPERTY`, `StorageDeviceProtocolSpecificProperty`, trang nhật ký `NVME_LOG_PAGE_HEALTH_INFO` | Mở ổ với quyền truy cập 0. Chỉ đọc ổ đang mở trong tab Hiệu năng, 60 giây một lần |
| Sức khỏe ổ SATA | `IOCTL_STORAGE_PREDICT_FAILURE`: ổ tự báo sắp hỏng, kèm 512 byte "của hãng" | 512 byte đó đọc theo bảng SMART, chỉ khi đúng tổng kiểm tra. Tuổi thọ chỉ hiện với hãng mà `drivedb.h` của smartmontools ghi rõ số thuộc tính |
| Kết nối mạng | `GetExtendedTcpTable`, `GetExtendedUdpTable`, IPv4 và IPv6 | Chỉ khi mở tab Kết nối mạng, 2 giây một lần |
| App giữ file | Restart Manager: `RmRegisterResources`, `RmGetList` | Chỉ khi người dùng đưa file vào. Không bao giờ gọi `RmShutdown`. Không thấy driver. Thư mục thì hỏi tối đa 5000 file, trong khoảng 10 giây; trên máy ảo xem được khoảng 750 file trong 6 giây |
| Cửa sổ treo | `EnumWindows` + `IsHungAppWindow` | Windows coi là treo sau 5 giây không phản hồi |
| Dịch vụ trong `svchost` | `EnumServicesStatusExW`, đọc 10 giây một lần | Chỉ xem |
| Đường dẫn file | `QueryFullProcessImageNameW`, nhớ theo PID + giờ tạo | Không đọc lại mỗi nhịp. Tiến trình hệ thống bị từ chối khi không có quyền quản trị, xem "Về đường dẫn" bên dưới |
| Tên app, hãng | Thông tin phiên bản trong exe | Dùng lại `win/file_info.rs` của app trước, thêm `FileDescription` |
| CPU trên tab Hiệu năng | PDH `\Processor Information(_Total)\% Processor Utility`, chặn ở 100% | Để gần số của Task Manager. Tab Tiến trình dùng `GetSystemTimes` |
| Tốc độ CPU hiện tại | Xung cơ bản × PDH `\Processor Information(_Total)\% Processor Performance` | |
| Bộ nhớ đệm, đã sửa đổi, cam kết | `GetPerformanceInfo`, PDH nhóm `\Memory\` | Chỉ khi mở mục RAM |
| Mạng theo card | `GetIfTable2`, hiệu byte hai lần đọc | Bỏ card ảo và card ngắt |
| Card đồ họa | PDH `\GPU Engine(*)\Utilization Percentage` | Có rất nhiều bộ đếm con nên nặng: chỉ đọc khi mở mục Card đồ họa hoặc bật cột. Mỗi loại bộ phận (`engtype_…`) một biểu đồ, hiện bốn cái, người dùng đổi được |
| Mạng theo app | Phiên ETW nhân Windows, sự kiện TCP/UDP | Cần quyền quản trị. Chỉ khi bật cột. Đóng app phải dừng phiên ETW, kể cả khi app bị tắt ngang thì lần mở sau dọn |
| Người đang đăng nhập | `WTSEnumerateSessionsW` | Chỉ khi mở tab Người dùng |
| App khởi động | Khóa `Run`, thư mục Startup, trạng thái ở `StartupApproved`; đối chiếu với Task Manager thật ở mỗi lượt CI | Chỉ khi mở tab Khởi động, 10 giây một lần. App cài từ Microsoft Store: // CHƯA XÁC MINH nơi lưu, chưa hiện |
| Dung lượng ổ C | `GetDiskFreeSpaceExW`, 60 giây một lần | |

**Về `NtQuerySystemInformation`.** Một lần gọi đủ số cho mọi tiến trình, không phải mở từng cái, và có cả tiến trình mà app không đủ quyền mở. Đổi lại Microsoft ghi rằng hàm này có thể thay đổi ở bản Windows sau, và một số trường không có trong tài liệu: byte 8 là RAM riêng, byte 16 là số lần lỗi trang cứng, byte 96 là số handle, byte 32, 40, 48 là giờ tạo, thời gian user, thời gian kernel, byte 232 và 240 là số byte đọc và ghi (theo khai báo của crate `ntapi`, bản 64-bit). Vì vậy bắt buộc:
- Tự khai báo struct `repr(C)` và kiểm tra kích thước phần đầu là 256 byte lúc biên dịch.
- Kiểm tra cả vị trí từng trường dùng tới lúc biên dịch (`offset_of!`).
- Có bài thử đối chiếu tiến trình của chính mình: giờ với `GetProcessTimes`, đọc ghi với `GetProcessIoCounters`, bộ nhớ cam kết (byte 200) với `PrivateUsage` của `GetProcessMemoryInfo`.
- Riêng RAM riêng (byte 8) đối chiếu với PDH `\Process(*)\Working Set - Private`, cho lệch 10%. Không đối chiếu được bằng `GetProcessMemoryInfo`: trường `PrivateWorkingSetSize` chỉ có từ Windows 10 22H2, còn máy đích là 21H2.
- Kiểm tra `NextEntryOffset` nằm trong vùng nhớ trước khi đọc tiếp. Vùng nhớ thiếu thì xin lớn hơn rồi gọi lại, tối đa 5 lần.
- Đối chiếu lệch thì dùng cách dự phòng: `CreateToolhelp32Snapshot` cộng ba hàm trên, RAM lấy từ bộ đếm PDH vừa nêu. Ở cách này tiến trình hệ thống hiện "Không đọc được".
- **Bỏ PID 0 (Idle)** khỏi danh sách, tổng và mọi luật. Thời gian CPU của nó là lúc máy rảnh, để sót thì app báo "Idle chiếm CPU".

**Về đường dẫn.** Tiến trình chạy bằng tài khoản SYSTEM (Defender, `TiWorker`, `SearchIndexer`...) từ chối `QueryFullProcessImageNameW` khi app chạy quyền thường, mà đây lại là các thủ phạm hay gặp nhất. Thử lần lượt:
1. `QueryFullProcessImageNameW`.
2. Tiến trình là dịch vụ: lấy PID từ `EnumServicesStatusExW`, đường dẫn từ `QueryServiceConfigW`.
3. `NtQuerySystemInformation(SystemProcessIdInformation)`, lớp số 88, không cần mở tiến trình. Không có tài liệu Microsoft, nên chỉ bật khi bài thử cho kết quả trùng cách 1 trên các tiến trình đọc được. Kết quả dạng `\Device\HarddiskVolumeN\...`, đổi sang chữ ổ bằng `QueryDosDeviceW`.
4. Vẫn không có: ghi "Chưa kiểm tra được vị trí file".

**Về cửa sổ.** App từ Microsoft Store có khung cửa sổ thuộc `ApplicationFrameHost.exe`. Phải tìm cửa sổ con `Windows.UI.Core.CoreWindow` để lấy PID thật, không thì app báo sai thủ phạm và đóng nhầm. Bỏ qua cửa sổ lớp `Ghost` mà Windows dựng thay cho cửa sổ treo (// CHƯA XÁC MINH, kiểm tra ở giai đoạn 2).

**Về PDH.** Dùng `PdhAddEnglishCounterW` để chạy được ở Windows mọi ngôn ngữ. Lần thu đầu tiên chỉ làm mốc. Mở PDH lần đầu có thể mất vài trăm ms nên phải làm ở luồng đọc. Bộ đếm hỏng thì hiện "Không đọc được số ổ đĩa".

**Đọc ghi không phải lúc nào cũng là ổ đĩa.** Số byte của một tiến trình gồm cả đọc từ bộ nhớ đệm và thiết bị khác. Đặt tên cột là **"Đọc/ghi"**, không phải "Ổ đĩa".

**Gộp nhóm:** theo đường dẫn exe đầy đủ, để hai file trùng tên ở hai nơi không bị gộp. Không đọc được đường dẫn thì theo tên. Riêng `svchost.exe` không gộp, mỗi dòng ghi tên dịch vụ bên trong.

## B6. Các hành động được phép

1. **Đóng app:** gửi `WM_CLOSE` tới các cửa sổ của app, như bấm nút X, để app kịp hỏi lưu file. Chờ 5 giây.
   - Hết 5 giây mà app vẫn còn và **vẫn phản hồi**: thường là nó đang hỏi lưu file. Báo "App đang chờ bạn trả lời", có nút **Chuyển tới app**, không mời buộc đóng.
2. **Buộc đóng:** chỉ mời khi app đang treo hoặc không có cửa sổ. App còn phản hồi mà không chịu đóng thì lệnh này chỉ nằm trong menu chuột phải. Hộp thoại ghi rõ tên app, số tiến trình, câu "File chưa lưu sẽ mất", nút mặc định là **Hủy**.
3. **Khởi động lại Explorer:** khi taskbar hoặc Desktop bị đơ. Hỏi trước, báo rằng các cửa sổ thư mục và việc chép file đang chạy sẽ dừng.
4. **Chạy tác vụ mới:** ô nhập lệnh và ô "Chạy với quyền quản trị", dùng `ShellExecuteExW`. Bắt buộc có, vì đây là cách mở app khi taskbar chết.
5. **Kết thúc cả cây tiến trình** (tab Chi tiết): liệt kê đủ tên sẽ bị đóng trước khi hỏi. Có một tiến trình bị khóa trong cây thì từ chối cả lệnh.
6. **Đổi mức ưu tiên, chọn nhân CPU** (tab Chi tiết): `SetPriorityClass`, `SetProcessAffinityMask`. Không có mức Realtime, vì có thể làm đơ máy. Mất tác dụng khi app đó đóng.
7. **Bật, tắt app khởi động:** cách làm và hoàn tác lấy từ app trước.
8. **Chạy, dừng, khởi động lại dịch vụ:** hỏi trước, kể tên các dịch vụ phụ thuộc sẽ dừng theo. Dịch vụ không nhận lệnh dừng thì khóa nút. Không đổi kiểu khởi động của dịch vụ. Cần quyền quản trị.
9. **Ngắt kết nối, đăng xuất người dùng:** `WTSDisconnectSession`, `WTSLogoffSession`. Đăng xuất phải hỏi và báo file chưa lưu sẽ mất.
10. **Ngắt một kết nối mạng** (từ 1.5.0, `src/act/connection.rs`): `SetTcpEntry`. Hỏi trước, nút mặc định là **Hủy**. Đọc lại bảng kết nối ngay trước khi ngắt, khác hai đầu hoặc khác tiến trình thì dừng. Windows chỉ cho ngắt TCP IPv4 và cần quyền quản trị.

**QCfile** (từ 1.2.0, `src/read/qcfile.rs`): phần chạy nền `qcfile.exe --canh` được chừa lại khi đóng cả nhóm. QCfile đang làm dở việc với file thì báo là nó làm nốt rồi tự thoát, không mời buộc đóng. Chỉ hỏi QCfile lúc người dùng bấm đóng, không hỏi theo nhịp đọc.

**Tên dùng chung với QCfile, không được đổi:** lớp cửa sổ `QCfileWindow`, `QCfileCanh`, `QCTaskManagerMain`; thuộc tính cửa sổ `QCfileDangLam`; tin `WM_APP + 4` (WPARAM là PID, LPARAM là giờ tạo, cả hai bằng 0 thì chỉ đưa cửa sổ lên); lệnh `QCTaskManager.exe --xem <pid> <giờ tạo>`; `InstallLocation` trong khóa gỡ cài đặt. Tin này đi qua được cả khi app có quyền quản trị, nên chỉ được chọn dòng.

**QCsearch làm giao diện thay Explorer** (`src/read/qcsearch.rs`, `src/act/bar.rs`): nhận ra khi `GetShellWindow` rỗng **và** có `qcshell.exe` chạy từ `C:\Program Files\QCsearch` trong phiên này.
- Hành động 3 đổi thành khởi động lại thanh: chạy `qcbar.exe --dong`, chờ nó tắt, chờ 5 giây cho `qcshell` tự mở lại, chưa có thì chạy `qcbar.exe --thay`. `qcshell` đếm mọi lần thanh tắt, 3 lần trong 60 giây là trả lại Explorer, nên khóa 30 giây sau mỗi lần và khi thanh mới mở chưa đủ 30 giây. Không đóng ngang `qcbar`, không đụng `qcshell`. App có quyền quản trị thì không làm, như với Explorer.
- Đóng `qcbar.exe`, `qcshell.exe` ở đúng thư mục trên: luôn hỏi và nói hậu quả. Đóng cả nhóm hay cả cây thì chừa hai chương trình này.
- Mở thư mục chứa file khi không có Explorer: `qcfile.exe --chon "<đường dẫn>"` với QCfile từ 1.11.0 (cú pháp và cách tìm file: `cai-dat/GOI-TU-APP-KHAC.md` của QCfile), còn lại thì mở thư mục bằng `ShellExecuteExW`.
- Chỗ còn gọi `explorer.exe`: khởi động lại Explorer (`src/act/explorer.rs`) và mở thư mục lúc Explorer làm giao diện (`src/ui/actions.rs`).

Lệnh chỉ mở thứ khác, không thay đổi gì: mở thư mục chứa file, xem thuộc tính, chép dòng.

WinRust tắt thẳng một tiến trình khi bấm "End task" và chỉ hỏi khi có nhiều tiến trình. App này cố ý làm nhẹ tay hơn [ĐX].

**Kiểm tra ngay trước khi đóng:** mở lại handle, so đường dẫn và giờ tạo (`GetProcessTimes`) với lúc hiện danh sách. Khác thì dừng và báo "App này đã tự đóng". Bắt đầu từ `win/process.rs` của app trước (đã có đóng nhẹ, buộc đóng, so đường dẫn), chỉ thêm so giờ tạo.

**Khóa, không cho đóng, không có nút bỏ khóa:**
- `IsProcessCritical` trả về đúng, vì đóng những tiến trình này làm Windows màn hình xanh. Cách này chắc hơn chỉ so tên: WinRust dùng danh sách 8 tên.
- PID 0 và 4; các tên `Registry`, `Memory Compression`, `smss`, `csrss`, `wininit`, `winlogon`, `services`, `lsass`, `svchost`, `dwm`, `fontdrvhost`, `MsMpEng`, và chính app này.
- `explorer.exe` đang giữ taskbar (`GetShellWindow`): chỉ dùng được hành động 3.
- Không mở được tiến trình để kiểm tra: khóa, ghi "Cần quyền quản trị".

**Khởi động lại Explorer** [WR `restart.rs`]: tắt đúng tiến trình giữ `GetShellWindow`, chờ tối đa 10 giây cho nó thoát, chờ thêm 2 giây xem Windows có tự mở lại không, chưa có thì mới mở `explorer.exe`, rồi chờ 15 giây để xác nhận taskbar đã về. Nếu app đang chạy quyền quản trị thì **không** tự mở Explorer, vì Explorer sẽ chạy với quyền quản trị: tắt nút và ghi lý do.

## B7. Quyền quản trị

Mở app bằng quyền thường, không hỏi UAC. Danh sách và số liệu dự kiến có đủ; đường dẫn của tiến trình hệ thống phải lấy bằng cách phụ ở mục B5 (kiểm tra cả hai ở giai đoạn 1). Chỉ cần quyền cao khi đóng app đang chạy quyền cao, đổi dịch vụ, bật cột mạng theo app, ngắt kết nối mạng, và bật thay Task Manager. Với việc đóng app: hiện nút **Mở lại với quyền quản trị** (`ShellExecuteW` với `runas`).

Không làm theo WinRust ở điểm này: họ tạo tác vụ để app luôn chạy quyền cao mà không hỏi UAC. Cách đó tiện nhưng nếu file exe bị thay thì kẻ thay cũng có quyền cao.

## B8. Tab Kết nối và tab File bị giữ

Tab "Vì sao chậm" (0.7.0 đến 1.4.0) đã bỏ cùng mọi luật, bảng giải thích tiến trình và phần đọc số của nó.

**Kết nối mạng:** mỗi dòng một kết nối TCP hoặc một cổng đang mở: app, loại, địa chỉ máy này, địa chỉ đầu bên kia, trạng thái, PID. Không tra tên miền của địa chỉ, vì việc đó phải kết nối mạng (luật 2). Phần Windows không cho đọc thì ghi tên phần đó ở dòng trạng thái.

**File bị giữ:** người dùng thả file hoặc thư mục vào cửa sổ ở bất kỳ tab nào, hoặc chọn bằng nút **Chọn file...**, hoặc thực đơn Tệp. Chọn một app trong kết quả thì nút thành **Đóng app**, dùng đúng đường đóng app ở mục B6. Windows không cho thả file từ cửa sổ thường vào app có quyền quản trị; lúc đó dùng nút chọn file.

## B8b. Báo app rò rỉ tài nguyên

- Mỗi phút lấy một mẫu, dùng lại danh sách mà tab vừa đọc nếu có. Cả khi cửa sổ thu nhỏ. Đóng app thì thôi, không chạy ngầm.
- Theo dõi bộ nhớ cam kết, số handle, số luồng của từng tiến trình. Chia 60 phút thành 12 khoảng, chỉ giữ số **thấp nhất** của mỗi khoảng, nên lúc tăng vọt rồi trả lại không bị tính.
- Báo khi tăng ở ít nhất 10 trong 11 bước, tổng mức tăng từ 25% trở lên và vượt ngưỡng (100 MB, 500 handle hoặc 50 luồng), và nửa sau góp ít nhất 30% mức tăng [ĐX].
- Câu báo là "có dấu hiệu rò rỉ", không khẳng định là lỗi. Hiện ở dòng trạng thái mọi tab và sau tên app ở tab Tiến trình; bấm vào dòng trạng thái thì tới app đó.
- Máy ngủ dậy thì đo lại từ đầu.

## B8c. Giao diện: dùng như Task Manager

```
┌ QCTaskManager ───────────────────────────────────────────────────────────┐
│ Tệp  Tùy chọn  Xem                                [Tìm app (Ctrl+F)]     │
│               ╭──────────────────────────────────────────────────────╮   │
│ [Tiến trình]  │                             CPU ↓      RAM   Đọc/ghi │   │
│  Hiệu năng    │ Tên                           34%      77%       97% │   │
│  Khởi động    │ ──────────────────────────────────────────────────── │   │
│  Người dùng   │ Ứng dụng (3)                                         │   │
│  Chi tiết     │ > Trình duyệt (14)          12,1% 2.104 MB  0,3 MB/s │   │
│  Dịch vụ      │   Soạn thảo                  0,4%   612 MB    0 MB/s │   │
│  Kết nối      │ Chạy nền (41)                                        │   │
│  File bị giữ  │   Antimalware Service        9,8%   214 MB   42 MB/s │   │
│               ╰──────────────────────────────────────────────────────╯   │
│ [Ít chi tiết hơn] (!) abc.exe có dấu hiệu rò rỉ...          [Đóng app]   │
└──────────────────────────────────────────────────────────────────────────┘
```

**Giữ như Task Manager:** thứ tự tab, ba nhóm, mũi tên mở nhóm, phần trăm tổng ở đầu cột, ô đậm nhạt theo mức dùng, bấm tiêu đề để sắp xếp, chuột phải ra menu, nút đóng ở góc phải dưới, chế độ "Ít chi tiết hơn", menu Luôn ở trên cùng, tab mở lần cuối được nhớ. Phím: Delete để đóng app, F5 làm mới, Ctrl+Tab đổi tab.

**Khác có chủ ý:**
- Tám tab nằm ở cột trái thay vì hàng ngang, và có nền tối theo cài đặt Windows (chủ dự án chọn ngày 29/12/2026). Màu và cách vẽ chung nằm ở `src/ui/style.rs`, từng phần ở `src/ui/parts.rs`.
- Đóng app thì đóng nhẹ trước (mục B6), không tắt thẳng.
- Cột tổng ghi % bận của ổ đĩa, từng dòng ghi MB đọc ghi, vì hai số này không cùng nghĩa (mục B5).
- Có ô tìm nhanh trong tab Tiến trình và Chi tiết.
- Đang di chuột trên danh sách hoặc đang chọn một dòng thì giữ thứ tự, để không bấm nhầm [WR].

**Chia ba nhóm:** có cửa sổ hiện trên màn hình là Ứng dụng; `IsProcessCritical` đúng, hoặc file nằm trong thư mục Windows và chạy ở phiên 0, là Tiến trình Windows; còn lại là Chạy nền. Đây là cách xấp xỉ, có thể khác Task Manager ở vài dòng.

**Lưu ý kỹ thuật:** ListView ảo (`LVS_OWNERDATA`) không hỗ trợ chia nhóm có sẵn (`LVM_ENABLEGROUPVIEW`). Dòng tiêu đề nhóm và mũi tên phải tự làm bằng dòng đặc biệt, vẽ qua `NM_CUSTOMDRAW`. Không đổi sang ListView thường để có nhóm, vì sẽ nặng hơn. Trình đọc màn hình và bàn phím phải đi qua được các dòng này.

**Tab Hiệu năng:** cột trái liệt kê CPU, RAM, từng ổ đĩa (tên kèm chữ SSD hoặc HDD), từng card mạng, card đồ họa; bên phải là biểu đồ 60 giây và các số như Task Manager. Mỗi mục bên trái có biểu đồ nhỏ, nhìn một lần thấy cả CPU, RAM, SSD. Ổ đĩa có hai biểu đồ: % bận và MB đọc, ghi mỗi giây (PDH `\PhysicalDisk(*)\Disk Read Bytes/sec` và `Disk Write Bytes/sec`). Lịch sử chỉ được ghi khi cửa sổ đang mở.

**Không chép hình, icon hay file của Microsoft.** Giống về bố cục và cách dùng, dùng icon riêng, tên cửa sổ ghi rõ QCTaskManager. Chữ rõ ở 100 đến 150%. Màu luôn có số kèm theo.

## B8a. Thay Task Manager

**Hai lớp, dùng cùng lúc:**
- **Lớp 1, chuyển hướng (mục này):** mọi lời gọi `taskmgr.exe` chạy app. Windows có tự khôi phục file gốc thì lớp này vẫn giữ.
- **Lớp 2, thay file (cuối mục này):** xóa `taskmgr.exe` gốc, đặt app vào chỗ đó.

**Mọi đường mở phải ra app này, thử từng đường ở cả hai lớp:** Ctrl+Shift+Esc; Ctrl+Alt+Delete rồi Task Manager; chuột phải taskbar; chuột phải nút Start (Win+X); Win+R gõ `taskmgr`; tìm trong Start; gọi từ cửa sổ quyền quản trị. Chữ trong menu của Windows vẫn là "Task Manager", không sửa menu.

**Cơ chế lớp 1:** giá trị `Debugger` (REG_SZ) trong `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe`, trỏ tới exe của app, có dấu ngoặc kép. Windows sẽ chạy app và truyền đường dẫn `taskmgr.exe` làm tham số; app bỏ qua tham số này. Process Explorer của Microsoft cũng dùng cách này.

**Điều kiện bật:** các tab ở giai đoạn 2 đến 5 đã xong và cột "Bắt buộc" ở mục B3 đã đạt trên máy đích.

**Bấm Ctrl+Shift+Esc khi app đang mở:** đưa cửa sổ có sẵn lên, không mở bản thứ hai.

**Bật (công tắc trong app, mặc định tắt, hỏi UAC):**
1. Hộp thoại nêu các rủi ro ở mục A4 và lệnh cứu ở mục A8.
2. Chép exe vào `%ProgramFiles%\QCTaskManager\`. **Không bao giờ** trỏ tới exe ở Downloads, Desktop hay thư mục người dùng ghi được: phần mềm độc chỉ cần thay file đó là được chạy mỗi khi mở Task Manager, có khi với quyền quản trị.
3. Đã có giá trị `Debugger` của app khác thì dừng và báo tên app đó, không ghi đè.
4. Chạy thử bản vừa chép với `--tu-kiem-tra`; mã thoát phải là 0 mới ghi registry.
5. Đọc lại để xác nhận. Ghi thêm mục gỡ cài đặt trong `Uninstall\QCTaskManager`, và để `Khoi-phuc-Task-Manager.bat` cạnh exe.

**Tắt và gỡ:** chỉ xóa giá trị `Debugger` khi nó đang trỏ tới app này. Gỡ cài đặt phải xóa giá trị này **trước** khi xóa exe; xóa không được thì dừng gỡ.

**Cập nhật bản mới:** chép sang file tạm cùng thư mục, tự kiểm tra, rồi mới đổi tên thay bản cũ, để không có lúc nào Task Manager trỏ vào file thiếu.

**Lớp 2: xóa `taskmgr.exe` gốc.** Chủ dự án yêu cầu rõ, đã được báo rủi ro. Là nút riêng "Xóa Task Manager của Windows", không gộp với công tắc lớp 1. Chỉ hiện khi lớp 1 đang bật, app đã tự kiểm tra đạt.
1. Hộp thoại ghi: app hỏng thì không còn Task Manager dự phòng, cách cứu ở mục A8. Nút mặc định là **Hủy**.
2. Kiểm tra trước: kho `WinSxS` còn bản gốc để `sfc` khôi phục được. Không còn thì báo rõ là **không cứu lại được** và hỏi lần nữa.
3. Lưu chủ sở hữu và quyền của file vào `HKLM\SOFTWARE\QCTaskManager\HoanTac`. Lấy quyền sở hữu đúng hai file: `System32\taskmgr.exe` và `SysWOW64\taskmgr.exe` nếu có. Không đổi quyền của thư mục hay file nào khác.
4. Chép app thành file tạm cùng thư mục, kiểm tra SHA-256, đặt quyền như file gốc (người dùng thường không ghi được), rồi mới xóa file gốc và đổi tên file tạm thành `taskmgr.exe`. Lỗi giữa chừng thì trả file gốc về ngay. Task Manager đang chạy thì yêu cầu đóng trước.
5. Thử gọi `taskmgr.exe` khi tắt tạm lớp 1: phải ra app. Không ra thì khôi phục.
- App chạy từ `System32` thì làm việc như thường, không gọi lại `taskmgr.exe`, để không lặp vô hạn.
- **Không đụng tới `WinSxS`**, không tắt cơ chế bảo vệ file của Windows, không chặn Windows Update để giữ file. Không ngoại lệ.
- Mỗi lần mở, xem thông tin phiên bản của `System32\taskmgr.exe`. Thấy bản của Microsoft quay lại thì hiện một dòng báo kèm nút **Xóa lại**. Không tự xóa.
- Cập nhật app thì thay cả bản trong Program Files và bản trong `System32`.
- **Khôi phục và gỡ app:** bỏ lớp 1, chạy `sfc /scanfile` cho từng file đã thay, kiểm tra chữ ký Microsoft của file trở lại, xong mới xóa app. Khôi phục thất bại thì dừng gỡ và nói rõ.

Các bước lấy quyền, xóa và `sfc` với file này: // CHƯA XÁC MINH, chủ yếu vì chưa thử trên bản LTSC 21H2.

**Phải chạy được khi máy đang kẹt:** app không phụ thuộc Explorer để mở. Lỗi khởi động ở PDH, icon hay file cấu hình đều không được làm app thoát; vẫn phải hiện tab Tiến trình và lệnh Chạy tác vụ mới. Thử mở khi `explorer.exe` đã tắt và khi CPU đang 100%.

## B9. Các giai đoạn

| GĐ | Bản | Việc | Tiêu chí xong (AI kiểm tra) | Bạn thử |
|---|---|---|---|---|
| 0 | 0.1.0 | Repo public, LICENSE, bộ phát hành, cửa sổ trống. Việc đầu tiên: thử một lần chạy GitHub Actions trên Windows. Viết script so sánh và **đo Task Manager trên máy đích** | GitHub chạy được, hoặc đã ghi rõ là chuyển sang build Linux; có bảng số của Task Manager; cửa sổ trống đạt mọi dòng "Bắt buộc" đo được | Chạy file đo, gửi lại kết quả |
| 1 | 0.2.0 | `read` và `model`, chưa có giao diện; lệnh `--xuat file.txt` | Đối chiếu ở mục B5 đạt; ghi rõ số nào không đọc được khi không có quyền quản trị; `MsMpEng` có đường dẫn khi chạy quyền thường, hoặc báo rõ là không lấy được; ghi thời gian CPU của một lần đọc | Bấm đúp file thử đi kèm, gửi lại file kết quả |
| 2 | 0.3.0 | Tab Tiến trình theo mục B8c, chỉ xem | Thắng Task Manager ở tab này theo mục B3; cuộn không giật | Để cạnh Task Manager: bố cục quen, 5 app nặng nhất gần giống nhau |
| 3 | 0.4.0 | Đóng app, buộc đóng, khởi động lại Explorer, chạy tác vụ mới, mục khóa, mở lại với quyền quản trị, lối tắt | Tiến trình khóa không đóng được kể cả gọi thẳng hàm; PID dùng lại bị chặn | Đóng Notepad có chữ chưa lưu: phải được hỏi lưu |
| 4 | 0.5.0 | Tab Hiệu năng và Chi tiết, hành động 5 và 6 ở mục B6 | Thắng Task Manager ở từng tab; rời tab thì bộ đếm của tab đó dừng | So biểu đồ với Task Manager khi chép một file lớn |
| 5 | 0.6.0 | Tab Khởi động, Dịch vụ, Người dùng, chế độ Ít chi tiết hơn; cột mạng và card đồ họa theo app | Tắt rồi bật lại app khởi động trả về y như cũ; hai cột mặc định tắt và không tốn CPU khi tắt; không sót phiên ETW | Tắt một app khởi động, khởi động lại máy, xem có hiệu lực không |
| 6 | 0.7.0 | Tab Vì sao chậm và dòng tóm tắt | Đủ bài thử ở mục B10; bảng tiến trình có nguồn; vẫn thắng Task Manager | Mở nhiều tab trình duyệt hoặc chép file lớn, xem kết luận có đúng không |
| 7 | 0.8.0 | Thay Task Manager (mục B8a), cả hai lớp, cài và gỡ | Trên máy ảo: đủ bảy đường mở ở mục B8a cho từng lớp; bật, tắt, gỡ, cập nhật, giá trị của app khác, exe tự kiểm tra hỏng, Explorer đã tắt; xóa file gốc rồi khôi phục bằng lệnh ở mục A8 được. Lệnh cứu không chạy được thì chưa phát hành nút xóa | **Chỉ bật lớp 1, chưa xóa.** Thử Ctrl+Shift+Esc, chuột phải taskbar, chuột phải nút Start; rồi tắt và bấm lại: phải ra Task Manager của Windows |
| 8 | 0.9.0 | Tab Tăng tốc (mục B8b) | Mỗi mục: bật rồi hoàn tác, registry trở lại y như cũ kể cả khi trước đó không có giá trị; mọi chỗ CHƯA XÁC MINH đã xong hoặc mục đó bị ẩn | Bật và hoàn tác hiệu ứng hình ảnh; xem mục 5 có ghi "Đang tắt sẵn" không |
| 9 | 1.0.0 | Dùng thay Task Manager vài ngày, chỉnh ngưỡng, sửa lỗi, đo lại toàn bộ | **Đạt hết cột "Bắt buộc" ở mục B3 trên máy đích.** Không có ngoại lệ. Đo xong mới bấm xóa `taskmgr.exe` | Dùng 3 ngày rồi mới bấm **Xóa Task Manager của Windows**, thử lại ba đường mở. Trong 3 ngày đó ghi lại lần nào chậm hơn, thiếu gì so với Task Manager, hoặc nói sai |

Giai đoạn 6 và 8 là lịch sử: hai tab đó đã bỏ ở 1.5.0. Mục B8b cũ cũng vậy; B8b bây giờ nói về báo rò rỉ.

Lối tắt ở giai đoạn 3: nút "Tạo lối tắt" ghi vào Start Menu của riêng người dùng nên không cần quyền quản trị. Không đặt phím tắt riêng, vì giai đoạn 7 đã có Ctrl+Shift+Esc.

Giai đoạn 2 không thắng được Task Manager thì **dừng và báo chủ dự án**, không làm tiếp các tab sau: đây là lúc rẻ nhất để đổi cách làm.

## B10. Kiểm thử

**`model`:** bỏ PID 0, PID dùng lại, tiến trình biến mất giữa hai nhịp, đồng hồ đứng yên (không chia cho 0), máy ngủ rồi thức (bỏ nhịp đầu), tổng CPU không vượt 100%; app rò rỉ và các ca không được báo nhầm; bảng sức khỏe ổ tốt, xấu, hỏng.

**Hiệu năng (mỗi giai đoạn):** chạy script ở mục B3; để mở 2 giờ, RAM và số handle không tăng dần; 300 tiến trình giả vẫn cuộn mượt; đổi tab 100 lần không sót bộ đếm hay luồng.

**Trên Windows:** bài thử tự mở tiến trình con của mình rồi kiểm tra
- con chạy vòng lặp: app thấy khoảng 100% ÷ số luồng;
- con chịu đóng nhẹ, con treo, và con mở hộp thoại hỏi lưu khi nhận `WM_CLOSE`: đúng ba nhánh ở mục B6, con thứ ba không được mời buộc đóng;
- thay Task Manager: đủ ca nêu ở giai đoạn 7, mục B9;
- kết nối, app giữ file và app rò rỉ do bài thử tự tạo: thấy đúng, ngắt và đóng được, bấm Hủy thì không đổi gì;
- gọi thẳng hàm đóng với PID 4, `csrss`, `svchost`, chính app: đều bị từ chối.

**Máy ảo GitHub là Windows Server**, không thay được Windows 10 thật. Trước 1.0.0 phải chạy trên máy đích.

## B11. Câu lệnh giao việc

Phiên đầu:
```
Đọc hết file kế hoạch này.
Làm theo lựa chọn ở mục A4. Chỉ làm Giai đoạn 0.
Chép phần B vào repo với tên PLAN.md, ghi bảng lựa chọn ở mục A4 lên đầu file, bỏ thông tin riêng theo luật 12 mục B1. Tạo CLAUDE.md ngắn gồm luật ở mục B1 và quy tắc phát hành.
Thấy điểm nào sai hoặc mâu thuẫn thì báo tôi trước khi viết code.
```

Các phiên sau:
```
Đọc PLAN.md mục B1 đến B7, B8c và phần của Giai đoạn [N]. Chỉ làm Giai đoạn [N].
Viết bài thử trước. Dán kết quả thật cho từng tiêu chí xong, và bảng so với Task Manager ở mục B3.
Đạt hết thì phát hành theo CLAUDE.md. Không đạt thì dừng và báo.
```

Sau giai đoạn 3, 7 và 8, mở phiên mới để kiểm tra độc lập:
```
Bạn chỉ kiểm tra, không sửa code. Đối chiếu với PLAN.md mục B6 và B8a.
Tìm mọi cách khiến app đóng nhầm tiến trình hệ thống, đóng nhầm app, hoặc làm mất file chưa lưu mà không hỏi.
Tìm mọi cách khiến Task Manager của Windows không mở lại được, hoặc không khôi phục được sau khi xóa.
Mỗi lỗi: file, dòng, cách làm lại, mức nghiêm trọng.
```

## B12. Học gì, bỏ gì từ WinRust

WinRust có 11 trang trong Task Manager. Quyết định cho từng trang:

| Trang của WinRust | Ở app này | Vì sao |
|---|---|---|
| Processes | Làm | Tab chính |
| What's slow | Làm ở 0.7.0, bỏ ở 1.5.0 | Chủ dự án chọn |
| Performance | Làm | Cần để thay hẳn Task Manager |
| Details | Làm | Như trên |
| Services | Làm, không đổi kiểu khởi động | Như trên |
| Startup | Làm, dùng lại code app trước | Như trên. Phần đo app nào làm máy mở chậm vẫn thuộc kế hoạch riêng của app trước (file riêng) |
| Users | Làm bản đơn giản | Như trên |
| App history | Không làm | Phải chạy ngầm và ghi đĩa mỗi phút, trái yêu cầu số 1 |
| Rules (tự hạ ưu tiên) | Không làm ở bản đầu | Phải chạy ngầm suốt |
| Speed | Làm ở 0.9.0, bỏ ở 1.5.0 | Chủ dự án chọn |
| Settings | Không có tab; nằm trong menu Tùy chọn và Xem, app tự nhớ cỡ cửa sổ, cột và tab | |

Cũng bỏ: **cột "Suspicious"** (cộng điểm đáng ngờ cho file không có chữ ký số, trong khi các app tự làm của chủ dự án thường không có chữ ký), **treo tiến trình** (dùng hàm không có tài liệu), **"Efficiency mode"** (EcoQoS chỉ có từ Windows 11, trên Windows 10 gần như chỉ là hạ ưu tiên), **xóa bộ nhớ đệm** (Windows tự trả phần này khi app cần).

### Để sau 1.0.0, theo thứ tự đáng làm
1. Báo CPU bị giảm xung khi đang tải nặng, hữu ích cho laptop nóng.
2. Chỉ đích danh driver gây chậm. Khó nhất, cần ghi vết nhân Windows.

## B13. Dùng lại từ app có sẵn

| Lấy từ app trước | Dùng cho |
|---|---|
| `build.rs`, `app.manifest`, `.cargo/config.toml` | Icon, phiên bản, chỉ nạp DLL từ System32. Manifest đổi sang `asInvoker` |
| `src/ui/mod.rs`, `src/ui/view.rs` | Cửa sổ, ListView ảo, DPI, sắp xếp |
| `src/win/process.rs` | Đóng nhẹ, buộc đóng, kiểm tra lại trước khi đóng |
| `src/win/file_info.rs`, `src/win/icon.rs` | Tên hãng, icon |
| Phần quản lý app khởi động | Tab Khởi động, bật tắt và hoàn tác |
| `src/install.rs`, hàm `create_shortcut` | Lối tắt Start Menu |
| `scripts/measure.ps1`, `scripts/screenshot.ps1` | Đo RAM, CPU; chụp giao diện |
| `tests/delete_guard.rs` | Mẫu cho bài thử ở luật B1.3 |

Chép file cần dùng sang repo mới, không tạo thư viện chung. Nút "Mở app trước": tìm trong khóa `Uninstall` của Windows; chưa cài thì ẩn nút dọn.

## B14. Giấy phép

- WinRust cho chọn **MIT hoặc Apache-2.0**. Kế hoạch này mô tả cách làm bằng lời, nên AI viết code không cần mở hay chép code của họ, và khi đó không có nghĩa vụ gì thêm. Nên ghi một dòng cảm ơn trong README.
- Nếu có chép một đoạn đáng kể: chọn MIT, giữ dòng `Copyright (c) 2026 Lemxy` và toàn văn giấy phép MIT trong file `GIAY-PHEP-BEN-THU-BA.txt`, gửi kèm bản phát hành.
- Repo WinRust có thông báo từ chối cho Anthropic dùng nội dung của họ để huấn luyện AI. Thông báo nói người khác vẫn dùng được theo giấy phép, và hai file giấy phép không có điều khoản nào thêm về việc này.
- App này dùng **GPL-2.0-or-later**. Để toàn văn trong file `LICENSE` và ghi `license = "GPL-2.0-or-later"` trong `Cargo.toml`. Dùng code MIT được. Crate `windows` cho chọn MIT hoặc Apache-2.0: chọn MIT, ghi vào `GIAY-PHEP-BEN-THU-BA.txt`.

## B15. Rủi ro

| Rủi ro | Cách giảm |
|---|---|
| Đóng nhầm tiến trình làm màn hình xanh | `IsProcessCritical`, danh sách khóa, thử ở giai đoạn 3 |
| Mất file chưa lưu | Luôn đóng nhẹ trước, hỏi trước khi buộc đóng, mặc định Hủy |
| Báo rò rỉ sai làm người dùng đóng nhầm app | Phải tăng đều cả giờ, chỉ nói "có dấu hiệu", đóng vẫn qua đường đóng nhẹ |
| Windows đổi cấu trúc dữ liệu | Bài thử đối chiếu và cách dự phòng ở mục B5 |
| Không thắng được Task Manager về độ nhẹ | Đo Task Manager từ giai đoạn 0, đo lại mỗi giai đoạn, thua ở giai đoạn 2 thì dừng và đổi cách làm |
| Nhiều tab làm app nặng dần | Tab không mở thì không đọc; tăng trên 10% phải giải thích |
| Dừng nhầm dịch vụ | Hỏi trước, kể dịch vụ phụ thuộc, không đổi kiểu khởi động nên khởi động lại máy là về như cũ |
| SmartScreen cảnh báo vì exe không có chữ ký số | Bình thường với app tự làm; ghi SHA-256 trong Release |
| GitHub không chạy được | Thử ngay đầu giai đoạn 0; bị chặn thì AI build trên Linux, bài thử Windows chạy trên máy chủ dự án |
| Đã xóa `taskmgr.exe` mà app hỏng | Xóa ở bước cuối, giữ `WinSxS`, cách cứu ở mục A8 đã thử trên máy ảo |
| Windows Update đưa file gốc trở lại | Lớp 1 vẫn giữ; app báo và có nút xóa lại |
| Task Manager không mở được vì app hỏng hoặc bị xóa | Tự kiểm tra trước khi ghi registry, thứ tự gỡ, file `.bat` và lệnh cứu ở mục A8 |
| Diệt virus báo động khi thay Task Manager | Thử với Defender ở giai đoạn 7. Bị chặn thì tôn trọng: báo người dùng, không tìm cách né |
| Nâng lên 1.5.0 khi một mục Tăng tốc còn bật | Giá trị cũ trong `HoanTac` được giữ nguyên; CHANGELOG và README chỉ cách hoàn tác bằng bản 1.4.0 |
| Lộ thông tin cá nhân qua repo public | Luật 12 ở mục B1 |
| Bài thử Windows bị bỏ qua vì phải chạy tay | Chưa có file kết quả từ máy thật thì giai đoạn đó chưa xong |

## B16. Đã kiểm tra gì, chưa kiểm tra gì

**Đã làm (25/12/2026):**
- Đọc code Task Manager của WinRust (`plugins/rtaskmgr-win32`, bản `f16ca0e`) cùng phần cài đặt và các hàm chung mà nó dùng. Phần đọc số liệu, kết luận, đóng app, trang Speed đọc kỹ; phần vẽ giao diện chỉ xem lướt.
- Đọc code các app trước của chủ dự án.
- Biên dịch thử khai báo: các hàm Windows chính ở mục B5 và B6 có trong crate `windows` 0.101.
- Build từ Linux sang exe Windows bằng Rust 1.101, crate `windows` 0.101, đích `x86_64-pc-windows-gnu`: được. Kích thước 256 byte và vị trí các trường 8, 16, 32, 40, 48, 200, 232, 240 ở mục B5 khớp khai báo struct lúc biên dịch.

**Chưa làm:**
- Exe thử đó chưa chạy trên Windows; chạy trên Wine thì Wine bị lỗi nên không có kết quả. Chưa thử build app trước bằng cách này.
- Chưa thử lấy đường dẫn `MsMpEng` bằng bước 2 và 3 ở mục B5 trên máy đích.
- Chưa chạy WinRust, chưa đo gì trên Windows. Bảng B3 là mục tiêu; chưa đo Task Manager trên máy đích nên chưa biết phải thắng con số nào.
- Chưa biết bộ đếm PDH trên máy đích có hoạt động không.
- Chưa thử thay, xóa, khôi phục `taskmgr.exe` và năm mục Tăng tốc trên Windows. Chưa biết repo public có chạy được GitHub Actions không.

**Nguồn chính:**
- WinRust: https://github.com/HuhDept/WinRust
- `NtQuerySystemInformation`: https://learn.microsoft.com/en-us/windows/win32/api/winternl/nf-winternl-ntquerysysteminformation
- `IsProcessCritical`: https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-isprocesscritical
- `IsHungAppWindow`: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-ishungappwindow
- Cách Task Manager tính CPU: https://learn.microsoft.com/en-us/troubleshoot/windows-client/performance/cpu-usage-exceeds-100
- EcoQoS: https://learn.microsoft.com/en-us/windows/win32/procthread/quality-of-service
- Kiểu chiếm Task Manager qua registry bị virus lợi dụng: https://attack.mitre.org/techniques/T1546/012
- Vòng đời LTSC 2021: https://learn.microsoft.com/en-us/lifecycle/products/windows-10-enterprise-ltsc-2021
- Phí GitHub Actions: https://docs.github.com/billing/managing-billing-for-github-actions/about-billing-for-github-actions
- `PROCESS_MEMORY_COUNTERS_EX2` (cần Windows 10 22H2): https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex2
- Lấy đường dẫn không cần quyền quản trị (nguồn cộng đồng, không phải Microsoft): https://github.com/fafalone/ProcessPaths
- Đọc sức khỏe ổ NVMe: https://learn.microsoft.com/en-us/windows/win32/fileio/working-with-nvme-devices
- Ổ tự báo sắp hỏng: https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntddstor/ni-ntddstor-ioctl_storage_predict_failure
- Ngắt kết nối TCP: https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-settcpentry
- Restart Manager: https://learn.microsoft.com/en-us/windows/win32/api/restartmanager/nf-restartmanager-rmgetlist
- ListView ảo không hỗ trợ chia nhóm: https://learn.microsoft.com/en-us/windows/win32/controls/lvm-enablegroupview
