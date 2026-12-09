# Roost Premium

Premium từng mở desktop pet; từ sau 1.6.0 desktop pet mở cho mọi người, `Premium` không còn khoá gì. Không bán: chủ app ký key tặng bạn bè, app kiểm tra key ngay trên máy.

## Cách hoạt động

- Key có dạng `ROOST-<tên base64url>.<chữ ký base64url>`. Chữ ký Ed25519 trên chuỗi `roost-premium-v1:<tên>`.
- App chỉ chứa khoá công khai (`Premium.publicKey` trong `Sources/Notch/Premium.swift`). Repo công khai nên không có bí mật nào trong code; không có khoá bí mật thì không tạo được key hợp lệ.
- App lưu chính key trong UserDefaults (`premium.key`) và kiểm lại chữ ký mỗi lần mở app. Không có cờ bật/tắt nào để sửa tay.
- Không gọi mạng. Giới hạn: người sửa được binary của app vẫn bỏ qua được bước kiểm tra, và một key có thể dùng trên nhiều máy.

## Nhập khóa trong Notch Rust

- **macOS:** mở notch, bấm chuột phải vào bánh răng và chọn **Roost Premium…**.
- **Ubuntu:** mở menu cài đặt và chọn **Roost Premium…**.

Dán khóa và bấm **Kích hoạt**. Mở lại mục này để xem tên người nhận hoặc **Gỡ khóa**. Hai nền tảng dùng cùng khóa công khai của Roost Swift. macOS lưu khóa trong tùy chọn của Notch. Ubuntu lưu trong `$XDG_STATE_HOME/notch/premium.key`, mặc định là `~/.local/state/notch/premium.key`, với quyền đọc ghi riêng cho người dùng.

## Tạo key cho bạn bè

```bash
swift scripts/premium-key.swift "Tên bạn"
```

Script in ra key để gửi. Lần đầu chạy, nó tạo khoá ký và cất trong Keychain đăng nhập (dịch vụ `io.github.letoan1.roost.premium-signing`). Nên sao lưu mục Keychain này: mất khoá thì phải tạo khoá mới, dán khoá công khai mới (`swift scripts/premium-key.swift --public`) vào `Premium.swift`, và mọi key cũ hết hiệu lực.
