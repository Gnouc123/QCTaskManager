# QCTaskManager

Trình quản lý tác vụ cho Windows 10, viết bằng Rust và Win32. Mục tiêu là nhẹ và nhanh hơn Task Manager có sẵn. Bản hiện tại có tám tab: Tiến trình, Hiệu năng, Khởi động, Người dùng, Chi tiết, Dịch vụ, Kết nối mạng và File bị giữ. App cũng báo sức khỏe ổ đĩa và app có dấu hiệu rò rỉ tài nguyên. Đo trên máy đích lúc máy đang dùng, bản 1.0.0 mở nhanh hơn và dùng ít CPU, RAM hơn Task Manager ở mọi mục đã đo. App có thể đứng thay Task Manager của Windows, mặc định tắt.

- Kế hoạch: [PLAN.md](PLAN.md)
- Số đo: [docs/do-hieu-nang.md](docs/do-hieu-nang.md)
- Giấy phép: GPL-2.0-or-later

Tab Vì sao chậm và tab Tăng tốc đã bỏ từ 1.5.0. Nếu đang bật mục nào ở tab Tăng tốc, hãy bấm **Hoàn tác tất cả** trong bản 1.4.0 trước khi nâng cấp. Lỡ nâng cấp rồi thì tải [bản 1.4.0](https://github.com/Gnouc123/QCTaskManager/releases/tag/v1.4.0), mở trực tiếp và bấm nút đó; cài đặt cũ vẫn được giữ.

Cảm ơn dự án [WinRust](https://github.com/HuhDept/WinRust) và dự án Argus: một số tính năng học ý tưởng từ đó, không chép code.
