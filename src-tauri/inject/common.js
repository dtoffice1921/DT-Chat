// DT Chat — mã chèn dùng chung cho MỌI tab tài khoản (Zalo, Telegram, trang web khác).
// Việc của nó: chuyển thông báo tin mới của trang thành thông báo của Mac và báo số tin chưa đọc
// lên tab, lên biểu tượng Dock. Nó KHÔNG đọc nội dung tin, KHÔNG gửi tin, KHÔNG bấm gì trên trang.

(function () {
  "use strict";
  if (window.top !== window) return; // chỉ khung chính
  if (window.__dtchatCommon) return;
  window.__dtchatCommon = true;

  function invoke(cmd, args) {
    const t = window.__TAURI_INTERNALS__;
    if (!t || !t.invoke) return Promise.reject(new Error("Không có cầu nối IPC của Tauri"));
    return t.invoke(cmd, args);
  }
  // Ghi nhật ký một lần cho mỗi loại việc, để biết trang báo tin mới bằng đường nào.
  const logged = new Set();
  function logOnce(key, detail) {
    if (logged.has(key)) return;
    logged.add(key);
    invoke("ingest_log", { kind: "thong_bao", detail }).catch(() => {});
  }

  // ---------------- Thông báo tin mới, số tin chưa đọc ----------------
  // Khung web trong app không có sẵn thông báo của trình duyệt, nên thay bằng bản của app:
  // Trang (Zalo Web, Telegram Web...) gọi `new Notification(...)` như trên Safari, app hiện thông báo của Mac.
  let lastNotifyAt = 0;
  function DTNotification(title, opts) {
    opts = opts || {};
    logOnce("ctor", "Trang đã gọi thông báo (Notification) lần đầu trong phiên này");
    lastNotifyAt = Date.now();
    invoke("page_notify", { title: String(title || "Tin nhắn"), body: opts.body != null ? String(opts.body) : null }).catch(() => {});
    this.title = title;
    this.body = opts.body;
    this.onclick = this.onclose = this.onshow = this.onerror = null;
  }
  DTNotification.permission = "granted";
  DTNotification.requestPermission = function (cb) {
    logOnce("perm", "Trang đã xin quyền thông báo; app trả lời: cho phép");
    if (typeof cb === "function") cb("granted");
    return Promise.resolve("granted");
  };
  DTNotification.prototype.close = function () {};
  DTNotification.prototype.addEventListener = function () {};
  DTNotification.prototype.removeEventListener = function () {};
  try {
    Object.defineProperty(window, "Notification", { value: DTNotification, configurable: true, writable: true });
  } catch (_) {
    window.Notification = DTNotification;
  }
  // Một số trang báo tin qua service worker: chuyển cả đường đó sang thông báo của Mac.
  try {
    if (window.ServiceWorkerRegistration && ServiceWorkerRegistration.prototype) {
      ServiceWorkerRegistration.prototype.showNotification = function (title, opts) {
        logOnce("sw", "Trang báo tin qua service worker");
        new DTNotification(title, opts);
        return Promise.resolve();
      };
    }
  } catch (_) {}
  try {
    if (navigator.permissions && navigator.permissions.query) {
      const q = navigator.permissions.query.bind(navigator.permissions);
      navigator.permissions.query = (d) =>
        d && d.name === "notifications" ? Promise.resolve({ state: "granted", onchange: null }) : q(d);
    }
  } catch (_) {}

  // Số tin chưa đọc: các trang nhắn tin thường ghi dạng "(3) Zalo" hoặc "Telegram (3)" trên tiêu đề.
  let lastUnread = -1;
  setInterval(() => {
    const m = /\((\d+)\+?\)/.exec(document.title || "");
    const n = m ? Number(m[1]) : 0;
    if (n === lastUnread) return;
    const prev = lastUnread;
    lastUnread = n;
    if (m) logOnce("title", "Tiêu đề trang có số tin chưa đọc: app đếm được");
    invoke("page_unread", { count: n }).catch(() => {});
    // Trang không tự gọi thông báo (ví dụ khi tab đang ẩn): báo chung một câu.
    if (prev >= 0 && n > prev && Date.now() - lastNotifyAt > 4000) {
      invoke("page_notify", { title: "Tin nhắn mới", body: `Có ${n} tin chưa đọc` }).catch(() => {});
    }
  }, 2000);
  // Sau 1 phút mà tiêu đề chưa từng có số: ghi lại dạng tiêu đề (chữ cái thay bằng x) để sửa cách đếm.
  setTimeout(() => {
    if (!logged.has("title")) {
      const shape = (document.title || "").replace(/[\p{L}]/gu, "x").slice(0, 80);
      logOnce("title-none", "Chưa thấy số tin chưa đọc trên tiêu đề. Dạng tiêu đề: " + shape);
    }
  }, 60000);
  setTimeout(() => logOnce("ready", "Mã thông báo đã chạy trên " + location.host + (window.__TAURI_INTERNALS__ ? "" : " (CHƯA có IPC)")), 3000);

})();
