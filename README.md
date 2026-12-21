# DT Chat

Ứng dụng chat trên Mac viết bằng Rust (Tauri 2): nhiều tài khoản Zalo, Telegram, Messenger, TikTok,
mỗi tài khoản một tab với phiên đăng nhập riêng. Hướng dẫn chi tiết: [HUONG-DAN.md](HUONG-DAN.md).

## Phát hành bản mới

GitHub tự dựng, ký và phát hành khi có thẻ phiên bản mới (quy trình `.github/workflows/phat-hanh.yml`):

```
git tag v0.2.3
git push origin v0.2.3
```

Trong app: tab **Kho tin nhắn › Cập nhật DT Chat › Cập nhật**. Các tab vẫn giữ đăng nhập.
