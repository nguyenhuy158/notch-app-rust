# Mở khóa bằng sinh trắc học

Trong bản Rust, Notch kiểm tra khả năng hỗ trợ theo yêu cầu và mở phần cài đặt của hệ điều hành. Hệ điều hành quản lý dấu vân tay và quyết định cách xác thực tại màn hình khóa.

| Nền tảng | Cách mở từ Notch | Điều kiện |
|---|---|---|
| macOS | Nhấp phải nút bánh răng → **Mở khóa bằng sinh trắc học…** → **Cài đặt Touch ID** | Cần Mac hoặc Magic Keyboard hỗ trợ Touch ID. Đăng ký vân tay và bật mở khóa máy Mac trong Cài đặt hệ thống. Sau khi khởi động lại, macOS yêu cầu mật khẩu. |
| Ubuntu cục bộ | Mở menu cài đặt của notch → **Mở khóa bằng sinh trắc học** | Notch hỏi fprintd về đầu đọc. Khi có đầu đọc, mở phần **Người dùng** của GNOME nếu đã cài. Đăng ký vân tay tại **Đăng nhập bằng vân tay**. Khả năng mở khóa còn phụ thuộc vào màn hình khóa và cấu hình xác thực của bản phân phối. |
| Ubuntu qua xrdp | Cùng mục trong menu cài đặt | Notch hiện hướng dẫn dùng màn hình khóa cục bộ. Đăng nhập từ xa vẫn dùng phương thức của phiên xrdp. |

Trạng thái “khả dụng” xác nhận hệ điều hành cung cấp Touch ID hoặc tìm thấy đầu đọc. Kiểm tra mở khóa thực tế cần có người dùng đã đăng ký vân tay và thiết bị vật lý.

Hướng dẫn của nhà cung cấp: [Touch ID trên Mac](https://support.apple.com/guide/mac-help/mchl16fbf90a/mac) · [Đăng nhập bằng vân tay trên Ubuntu](https://help.ubuntu.com/stable/ubuntu-help/session-fingerprint.html.en).
