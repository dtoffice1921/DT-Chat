# DT Chat — bản thử dùng Zalo Web trong một app trên Mac (Rust + Tauri 2)

Mục đích: thay Zalo PC. Một cửa sổ DT Chat, **mỗi tab là một tài khoản** (mỗi tab một phiên đăng nhập
riêng): **Zalo**, **Telegram**, **Messenger**, **TikTok**, hoặc **trang web khác** có bản web để nhắn tin. Thầy **nhắn, nhận, gửi tệp
bình thường** ngay trong tab, vì bên trong tab chính là Zalo Web, Telegram Web hay trang web đó.

Viettel Tammi: tôi chưa thấy bản web để nhắn tin (chỉ có ứng dụng điện thoại), nên chưa đưa vào tab được.
Nếu thầy biết địa chỉ web của Tammi, thêm bằng loại **Trang web khác**.

Thêm vào đó, app:
- hiện **thông báo của Mac** khi có tin mới và **số tin chưa đọc** trên tab, trên biểu tượng Dock;
- với tab Zalo: tự **chép tin nhắn chữ, ảnh, tệp** vào kho SQLite trên máy (tab **Kho tin nhắn**) để lưu trữ.

App không tự gửi tin hay bấm gì thay thầy.

---

## A. Cài một lần (khoảng 10–15 phút)

Mở **Terminal** (Spotlight: gõ “Terminal”).

**Bước 1. Cài công cụ dòng lệnh của Apple** (nếu máy đã có thì nó báo “already installed”, bỏ qua):

```
xcode-select --install
```

**Bước 2. Cài Rust** (Enter để chọn mặc định), xong thì đóng Terminal và mở lại:

```
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Kiểm tra: `cargo --version` phải hiện số phiên bản (cần 1.92 trở lên; nếu thấp hơn chạy `rustup update`).

**Bước 3. Cài Tauri CLI** (dịch lần đầu mất vài phút):

```
cargo install tauri-cli --version "^2" --locked
```

---

## B. Chạy thử

**Bước 4.** Giải nén `dt-chat.zip` vào một thư mục, ví dụ `~/DT Chat/dt-chat`, rồi:

```
cd ~/"DT Chat"/dt-chat/src-tauri
cargo tauri dev
```

Lần đầu dịch mất khoảng 3–6 phút. Xong sẽ mở cửa sổ **DT Chat** với thanh tab ở trên.

**Bước 4b. Dựng bản DT Chat.app (để có thông báo).** Khi chạy bằng `cargo tauri dev`, macOS ghi thông báo
dưới tên **Terminal**, nên thông báo chỉ hiện nếu Terminal được phép thông báo. Muốn thông báo hiện dưới tên
**DT Chat**, thầy dựng bản ứng dụng (lần đầu mất khoảng 5–10 phút):

```
cd ~/"DT Chat"/dt-chat/src-tauri
cargo tauri build --bundles app
open "target/release/bundle/macos"
```

Kéo **DT Chat.app** vào thư mục **Ứng dụng** rồi mở nó (từ đây không cần Terminal nữa).
Trong tab **Kho tin nhắn**, bấm **Thử thông báo**. Nếu không thấy thông báo:
**Cài đặt hệ thống › Thông báo › DT Chat** → bật **Cho phép thông báo**, kiểu **Biểu ngữ** hoặc **Cảnh báo**.
(Nếu vẫn dùng `cargo tauri dev`: bật thông báo cho **Terminal** ở cùng chỗ đó.)

Bản dựng dùng chung kho dữ liệu với bản dev, nên tài khoản đã thêm vẫn còn.

**Bước 5. Thêm tài khoản.** Bấm **+** ở góc phải thanh tab (nút này luôn hiện, kể cả khi cửa sổ nhỏ).
Thẻ **Thêm tài khoản** mở ra: chọn loại (**Zalo**, **Telegram**, **Messenger**, **TikTok**, **Trang web khác**
rồi nhập địa chỉ https://…), đặt tên tab (ví dụ “Zalo trường”), bấm **Thêm tài khoản**.

- Zalo: quét mã QR bằng Zalo trên điện thoại. Nếu Zalo hỏi đồng bộ tin nhắn từ điện thoại, chọn đồng bộ.
- Telegram: đăng nhập bằng mã QR hoặc số điện thoại như trên web.telegram.org.
- Messenger: Meta đã đóng messenger.com từ tháng 4/2026, nên tab Messenger mở mục tin nhắn của
  facebook.com; đăng nhập bằng tài khoản Facebook.
- TikTok: mở mục tin nhắn của tiktok.com; đăng nhập tài khoản TikTok như trên trình duyệt.
- Thêm tài khoản thứ hai, thứ ba cũng vậy; mỗi tab đăng nhập riêng, kể cả hai tab cùng là Zalo.

- **Thanh tab tự ẩn:** bình thường chỉ còn một dải mỏng trên cùng (tên tab đang mở, số tin chưa đọc).
  Rê chuột lên dải đó thì thanh tab trượt xuống, đè lên trang (trang Zalo đứng yên); chuột rời đi một
  chút thì thanh tab trượt lên thu lại. Bấm **Ghim** để thanh tab luôn hiện
  (bấm lần nữa để bỏ ghim). Phím tắt **⌘⇧B** (menu **Thanh tab**) hiện / ẩn thanh tab, kể cả khi đang gõ trong Zalo.
  Ở cửa sổ thường, 3 nút đỏ - vàng - xanh nằm ở góc trái thanh tab; kéo thanh tab để di chuyển cửa sổ.
- Chuyển tab: bấm tên tab, hoặc **⌘1 … ⌘9** (⌘0 mở Kho tin nhắn). Nhiều tab quá chỗ thì dải tab cuộn ngang:
  lăn chuột trên dải tab hoặc bấm nút **‹ ›** ở hai đầu.
- Nhắn tin, gửi ảnh, gửi tệp: làm ngay trong tab như trên Zalo Web.
- Bấm nút đỏ đóng cửa sổ: app chỉ ẩn đi, vẫn nhận tin và thông báo. Bấm biểu tượng DT Chat trên Dock để hiện lại.
  Thoát hẳn: **⌘Q**.
- Lần mở app sau: các tài khoản tự đăng nhập lại (trừ khi Zalo đăng xuất phiên).

**Bước 6. Kiểm tra từng việc:**

1. **Nhắn, nhận:** gửi và nhận vài tin ở mỗi tab.
2. **Thông báo:** trước hết bấm **Thử thông báo** (Bước 4b). Sau đó để một tab khác đang mở, nhờ ai nhắn
   vào tài khoản kia: Mac có hiện thông báo không, tab có hiện số hồng không. Thẻ **Thông báo tin mới** ghi
   lần cuối trang báo tin mới; mục **Nhật ký** ghi trang báo tin bằng đường nào (dòng “thong_bao”).
3. **Lịch sử cũ:** mở vài hội thoại cũ, xem tin, ảnh, tệp cũ có hiện không.
4. **Chép vào kho (chỉ tab Zalo):** mở tab **Kho tin nhắn**, chọn tab Zalo ở ô **Chép từ tab Zalo**, dùng các nút:

| Nút | Làm gì |
|---|---|
| **Lưu đoạn đang xem** | Đọc các tin đang hiện trong tab Zalo của tài khoản đó và lưu. (App cũng tự lưu khi trang thay đổi.) |
| **Cuộn lên & lưu cả hội thoại** | Tự cuộn lên trong hội thoại đang mở để Zalo nạp tin cũ, vừa cuộn vừa lưu. Bấm **Dừng** để ngừng. |
| **Khảo sát kho trình duyệt** | Xem Zalo Web có cất sẵn tin nhắn trong kho của trình duyệt (IndexedDB) không. Chỉ ghi tên kho và số bản ghi. |
| **Chép kho trình duyệt** | Chép cả kho đó vào tab con **Kho thô**. Nếu trong đó có tin nhắn thật, đây là đường lấy cả lịch sử mà không phải cuộn. |
| **Khảo sát giao diện** | Ghi tên class của giao diện Zalo (không ghi nội dung tin) để tôi sửa bộ nhận diện nếu app đọc sai. |
| **Tải ảnh/tệp đính kèm** | Tải về các ảnh, tệp mà app đã ghi được địa chỉ trong tin nhắn. |

Khi thầy **bấm tải một tệp trong tab Zalo**, app lưu tệp vào thư mục của app và ghi vào tab con **Tệp**.
Đổi tên hoặc bỏ tài khoản: ở đầu tab **Kho tin nhắn** (bỏ tài khoản thì tin đã lưu vẫn còn).

**Bước 7. Gửi lại kết quả cho tôi:** vào tab **Nhật ký** → **Chép nhật ký** → dán vào chat.
Nhật ký chỉ có số đếm, tên hội thoại và tên class giao diện; trước khi gửi thầy xem lại, thấy dòng nào
không muốn gửi thì xoá.

---

## Cập nhật bản mới mà không phải đăng nhập lại

**Vì sao trước đây phải đăng nhập lại?** Phiên đăng nhập của các tab do macOS cất theo **tên ứng dụng**.
Chạy bằng `cargo tauri dev` thì app mang tên tạm (`dt-chat`); chạy **DT Chat.app** thì app mang tên
`vn.dtoffice.dtchat`. Hai tên này có hai kho đăng nhập riêng, nên đổi qua lại là mất đăng nhập.
Các bản đầu (cửa sổ riêng, rồi chuyển sang tab) cũng đổi cách cất phiên, nên phải đăng nhập lại.

**Từ nay:** chỉ dùng **DT Chat.app** đặt trong thư mục Ứng dụng. Mọi bản mới thay đúng app đó tại chỗ,
giữ nguyên tên và thư mục dữ liệu, nên các tab vẫn đăng nhập. (Lần chuyển từ bản dev sang .app là lần
đăng nhập lại cuối cùng.)

**Nút Cập nhật** nằm ở thẻ **Cập nhật DT Chat** trong tab Kho tin nhắn; khi có bản mới, thanh tab hiện
thêm nút **Bản mới**. Bấm **Cập nhật**: app tải bản mới (có kiểm chữ ký), thay chính nó rồi tự mở lại.

Bản mới phát hành lên kho công khai **github.com/dtoffice1921/DT-Chat**. GitHub tự dựng, ký và phát hành
mỗi khi có thẻ phiên bản mới (quy trình `.github/workflows/phat-hanh.yml`), thầy không phải dựng trên Mac.

**Làm một lần: dán khoá ký vào Secrets của kho.** Trong Terminal trên Mac (đã có `gh`):

```
gh secret set TAURI_SIGNING_PRIVATE_KEY -R dtoffice1921/DT-Chat < ~/.tauri/dtchat.key
gh secret set DTCHAT_UPDATER_PUBKEY -R dtoffice1921/DT-Chat < ~/.tauri/dtchat.key.pub
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD -R dtoffice1921/DT-Chat
```

Lệnh thứ ba hỏi giá trị: thầy dán (hoặc gõ) mật khẩu của khoá ký rồi Enter. Khoá và mật khẩu đi thẳng
từ máy thầy lên GitHub, được cất kín; không ai, kể cả người xem kho, đọc lại được.

**Mỗi bản mới:** đẩy thẻ phiên bản lên kho (ví dụ `git tag v0.2.3 && git push origin v0.2.3`). Khoảng 10–20
phút sau, bản phát hành hiện ở mục Releases của kho, và nút **Cập nhật** trong app thấy bản mới.

`phat-hanh.sh` vẫn dùng được để dựng và phát hành trên Mac nếu cần.

## Lịch sử tin nhắn cũ

Tab Zalo chỉ có những tin Zalo đồng bộ cho Zalo Web. Có thể thử, không rủi ro: trong tab Zalo, mở
**Cài đặt › Đồng bộ tin nhắn › Đồng bộ ngay**, rồi xác nhận trên điện thoại.

## Dữ liệu nằm ở đâu

- Kho: `~/Library/Application Support/vn.dtoffice.dtchat/dtchat.sqlite`
  (mở xem được bằng app “DB Browser for SQLite” nếu thầy muốn)
- Tệp: `~/Library/Application Support/vn.dtoffice.dtchat/tep-zalo/`
- Phiên đăng nhập của từng tài khoản do macOS giữ riêng (cần macOS 14 trở lên).
- Xoá sạch để thử lại: thoát app rồi xoá thư mục `vn.dtoffice.dtchat` ở trên.

## Lưu ý

- Zalo thường chỉ giữ **một** phiên Zalo Web cho mỗi tài khoản: đăng nhập trong DT Chat thì phiên Zalo Web
  trên Safari (nếu có) có thể bị đăng xuất. Tôi chưa kiểm tra Zalo PC có bị ảnh hưởng không; khi thử,
  thầy cứ để Zalo PC chạy song song.
- Thông báo và số tin chưa đọc dựa vào cách Zalo Web báo tin trên trình duyệt; chưa thử trên Zalo thật.
  Nếu không thấy thông báo, thầy gửi nhật ký để tôi sửa.
- Bộ nhận diện tin nhắn là **đoán theo giao diện Zalo Web**, chưa thử trên trang thật. Nếu tab Trò chuyện
  trống hoặc tên người gửi sai, thầy bấm **Khảo sát giao diện** rồi gửi nhật ký để tôi sửa.
- Biểu tượng app đã có sẵn trong `src-tauri/icons` (cùng dải màu tím – hồng – cam với DT Maker).

## Cấu trúc mã

```
dt-chat/
  HUONG-DAN.md                 tệp này
  ui/theme.css                 màu, nút, logo theo phong cách DT Maker
  ui/tabs.html                 thanh tab (tài khoản, Kho tin nhắn, nút +)
  ui/index.html, app.js        tab Kho tin nhắn (HTML/JS thuần)
  phat-hanh.sh                 dựng, ký và đưa bản mới lên GitHub Releases cho nút Cập nhật
  src-tauri/
    Cargo.toml, tauri.conf.json
    capabilities/              quyền: trang Zalo chỉ được GHI vào kho; trang khác chỉ được báo thông báo;
                               chỉ thanh tab và tab Kho mới được đọc kho
    inject/common.js           mã chèn mọi tab: thông báo tin mới, số tin chưa đọc
    inject/zalo-reader.js      mã chèn riêng Zalo Web: đọc tin để chép vào kho (bộ nhận diện SEL ở đầu)
    src/main.rs                cửa sổ, tab, tài khoản, thông báo, bắt tải tệp, các lệnh
    src/db.rs                  kho SQLite
```
