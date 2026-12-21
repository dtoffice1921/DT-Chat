// DT Chat — mã chèn vào trang Zalo Web (chat.zalo.me).
// Việc của nó: ĐỌC tin nhắn đang hiện trên trang rồi gửi sang phần Rust của app để lưu SQLite.
// (Thông báo tin mới, số tin chưa đọc nằm ở common.js, dùng chung cho mọi tab.)
// Thầy nhắn, gửi tin bình thường trong Zalo Web; mã này KHÔNG tự gửi tin, KHÔNG bấm nút, KHÔNG gõ gì. Thao tác "cuộn lên" chỉ cuộn khung chat
// để Zalo nạp tin cũ hơn (giống người dùng tự cuộn).
//
// Giao diện Zalo Web không công khai và hay đổi, nên phần nhận diện dưới đây là ĐOÁN (heuristic).
// Khi chạy thật mà không nhận ra tin nhắn, bấm "Khảo sát giao diện" trong app: app ghi lại
// TÊN CLASS của các phần tử (không ghi nội dung tin) để sửa bộ chọn SEL bên dưới.

(function () {
  "use strict";
  if (window.top !== window) return; // chỉ khung chính
  if (!/(^|\.)zalo\.me$/.test(location.hostname)) return;
  if (window.__dtchat) return;

  // ---------------- Cấu hình bộ chọn (sửa ở đây khi Zalo đổi giao diện) ----------------
  const SEL = {
    // Mỗi phần tử một tin nhắn. Thử lần lượt, lấy bộ chọn đầu tiên tìm thấy phần tử.
    message: [
      '[id^="bb_msg_id_"]',
      "[data-msg-id]",
      "[data-message-id]",
      '[class*="chat-item"]',
      '[class*="message-frame"]',
      '[class*="chat-message"]',
      '[class*="msg-item"]',
    ],
    // Tiêu đề hội thoại đang mở.
    convTitle: [
      '[class*="header-title"]',
      '[class*="chat-box"] [class*="header"] [class*="title"]',
      '[class*="threadChat"] [class*="title"]',
      '[class*="conv-header"] [class*="name"]',
      "header [class*='title']",
      "#header [class*='name']",
    ],
    sender: ['[class*="sender"]', '[class*="message-sender"]', '[class*="author"]', '[class*="name"]'],
    time: ['[class*="msg-time"]', '[class*="card-send-time"]', '[class*="time"]'],
    dateSeparator: ['[class*="date-separator"]', '[class*="chat-date"]', '[class*="time-divider"]', '[class*="date-line"]'],
    text: ['[class*="text-message"]', '[class*="message-text"]', '[class*="msg-text"]', '[data-component="message-text-content"]', '[class*="text"]'],
    fileName: ['[class*="file-name"]', '[class*="file__name"]', '[class*="fileName"]'],
    avatar: '[class*="avatar"]',
  };

  // ---------------- Tiện ích ----------------
  const state = {
    auto: true,
    sent: new Set(), // id tin đã gửi trong phiên này
    stopFlag: false,
    busy: false,
    lastConvId: null,
  };

  function ipc() {
    return window.__TAURI_INTERNALS__;
  }
  function invoke(cmd, args) {
    const t = ipc();
    if (!t || !t.invoke) return Promise.reject(new Error("Không có cầu nối IPC của Tauri"));
    return t.invoke(cmd, args);
  }
  function errText(e) {
    return e && e.message ? e.message : String(e);
  }
  function log(kind, detail) {
    const d = typeof detail === "string" ? detail : JSON.stringify(detail);
    return invoke("ingest_log", { kind, detail: d }).catch(() => {});
  }
  // Băm FNV-1a 32 bit, đủ để tạo khoá ổn định cho tin không có id.
  function hash(s) {
    let h = 0x811c9dc5;
    for (let i = 0; i < s.length; i++) {
      h ^= s.charCodeAt(i);
      h = Math.imul(h, 0x01000193) >>> 0;
    }
    return h.toString(16).padStart(8, "0");
  }
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  function textOf(el) {
    return el ? (el.innerText || el.textContent || "").replace(/\u00a0/g, " ").trim() : "";
  }
  function firstMatch(root, sels) {
    for (const s of sels) {
      try {
        const el = root.querySelector(s);
        if (el && textOf(el)) return el;
      } catch (_) {}
    }
    return null;
  }
  function pickMessageSelector() {
    for (const s of SEL.message) {
      try {
        if (document.querySelectorAll(s).length > 0) return s;
      } catch (_) {}
    }
    return null;
  }
  function hasClassToken(el, re, depth) {
    let cur = el;
    for (let i = 0; cur && i <= depth; i++, cur = cur.parentElement) {
      const c = typeof cur.className === "string" ? cur.className : "";
      if (re.test(c)) return true;
    }
    return false;
  }

  function currentConv() {
    const el = firstMatch(document, SEL.convTitle);
    let title = textOf(el).split("\n")[0].trim();
    if (!title) title = (document.title || "").replace(/^Zalo\s*[-–|]?\s*/i, "").trim();
    if (!title) title = "(chưa rõ hội thoại)";
    return { id: "zw:" + hash(title), title };
  }

  // ---------------- Đọc tin nhắn đang hiện ----------------
  function readVisible() {
    const sel = pickMessageSelector();
    const conv = currentConv();
    if (!sel) return { conv, sel: null, messages: [] };
    let nodes = Array.from(document.querySelectorAll(sel));
    // Bỏ phần tử lồng nhau (chỉ giữ lớp ngoài cùng khớp bộ chọn).
    nodes = nodes.filter((n) => !nodes.some((o) => o !== n && o.contains(n)));

    // Dải phân cách ngày, theo thứ tự trong trang.
    const seps = [];
    for (const s of SEL.dateSeparator) {
      try {
        document.querySelectorAll(s).forEach((e) => seps.push(e));
      } catch (_) {}
    }

    const out = [];
    let lastSender = null;
    for (const node of nodes) {
      // Ngày gần nhất phía trên tin nhắn này.
      let dateText = null;
      for (const sp of seps) {
        if (sp.compareDocumentPosition(node) & Node.DOCUMENT_POSITION_FOLLOWING) dateText = textOf(sp);
      }
      // Tên người gửi: bỏ các phần tử thuộc khối tệp, ảnh, trích dẫn (vd. "file-name").
      let senderEl = null;
      for (const sSel of SEL.sender) {
        try {
          senderEl = Array.from(node.querySelectorAll(sSel)).find(
            (e) => textOf(e) && !hasClassToken(e, /file|quote|reply|link|photo|img/i, 2)
          );
        } catch (_) {}
        if (senderEl) break;
      }
      const timeEl = firstMatch(node, SEL.time);
      const textEl = firstMatch(node, SEL.text);
      const mine = hasClassToken(node, /(^|[\s_-])(me|mine|self|my-message|is-me)([\s_-]|$)/i, 3);
      let sender = textOf(senderEl).split("\n")[0] || null;
      if (sender && sender.length > 80) sender = null;
      // Zalo chỉ ghi tên ở tin đầu của một chuỗi, nên tin sau lấy tên người gửi đến gần nhất.
      if (mine) sender = "Tôi";
      else if (sender) lastSender = sender;
      else sender = lastSender;

      const timeText = textOf(timeEl).split("\n")[0] || null;
      let text = textEl ? textOf(textEl) : textOf(node);
      // Không có phần chữ riêng: bỏ tên người gửi, giờ lặp lại.
      if (!textEl) {
        if (senderEl) text = text.replace(textOf(senderEl), "");
        if (timeText) text = text.replace(timeText, "");
        text = text.trim();
      }

      // Đính kèm: ảnh (bỏ ảnh đại diện, biểu tượng nhỏ) và liên kết tệp.
      const attachments = [];
      node.querySelectorAll("img").forEach((img) => {
        const src = img.currentSrc || img.src || "";
        if (!/^https?:/.test(src)) return;
        if (img.closest(SEL.avatar)) return;
        const w = img.naturalWidth || img.width || 0;
        if (w && w < 48) return; // biểu tượng cảm xúc, icon
        attachments.push({ kind: "anh", url: src, name: null });
      });
      node.querySelectorAll("a[href]").forEach((a) => {
        const href = a.href || "";
        if (!/^https?:/.test(href)) return;
        const isFile = a.hasAttribute("download") || /file|attach|dl|download/i.test(a.className + " " + href);
        attachments.push({ kind: isFile ? "tep" : "lien_ket", url: href, name: a.getAttribute("download") || textOf(a) || null });
      });
      const fnEl = firstMatch(node, SEL.fileName);
      if (fnEl && !attachments.some((x) => x.kind === "tep")) {
        attachments.push({ kind: "tep", url: null, name: textOf(fnEl) });
      }

      const rawId =
        (node.id && node.id.replace(/^bb_msg_id_/, "")) ||
        node.getAttribute("data-msg-id") ||
        node.getAttribute("data-message-id") ||
        null;
      const kind = attachments.some((a) => a.kind === "tep") ? "tep" : attachments.some((a) => a.kind === "anh") ? "anh" : "chu";
      if (!text && attachments.length === 0) continue;
      const id = rawId
        ? conv.id + ":" + rawId
        : conv.id + ":h" + hash([dateText, timeText, sender, text, attachments.map((a) => a.url || a.name).join("|")].join("¦"));

      // Thứ tự: dùng id số của Zalo nếu có (thường tăng theo thời gian).
      let order = null;
      if (rawId && /^\d{6,}$/.test(rawId)) order = Number(rawId.slice(0, 15));
      out.push({
        id,
        conv_id: conv.id,
        sender,
        direction: mine ? "di" : "den",
        date_text: dateText,
        time_text: timeText,
        text: text || null,
        kind,
        dom_order: order,
        attachments,
      });
    }
    return { conv, sel, messages: out };
  }

  async function sendNew(force) {
    const { conv, sel, messages } = readVisible();
    const fresh = force ? messages : messages.filter((m) => !state.sent.has(m.id));
    if (conv.id !== state.lastConvId) {
      state.lastConvId = conv.id;
      await invoke("ingest_messages", { batch: { active_conv: conv, messages: [] } }).catch(() => {});
    }
    for (let i = 0; i < fresh.length; i += 200) {
      const chunk = fresh.slice(i, i + 200);
      await invoke("ingest_messages", { batch: { active_conv: conv, messages: chunk } });
      chunk.forEach((m) => state.sent.add(m.id));
    }
    return { conv, sel, found: messages.length, sent: fresh.length };
  }

  // ---------------- Tự động lưu khi trang thay đổi ----------------
  let timer = null;
  const observer = new MutationObserver(() => {
    if (!state.auto) return;
    clearTimeout(timer);
    timer = setTimeout(() => sendNew(false).catch(() => {}), 1500);
  });
  function startObserver() {
    if (document.body) observer.observe(document.body, { childList: true, subtree: true, characterData: true });
    else document.addEventListener("DOMContentLoaded", startObserver, { once: true });
  }
  startObserver();

  // ---------------- Cuộn lên để nạp tin cũ rồi lưu ----------------
  function findScroller() {
    const sel = pickMessageSelector();
    const msg = sel && document.querySelector(sel);
    let cur = msg ? msg.parentElement : null;
    while (cur && cur !== document.body) {
      const st = getComputedStyle(cur);
      if (/(auto|scroll)/.test(st.overflowY) && cur.scrollHeight > cur.clientHeight + 20) return cur;
      cur = cur.parentElement;
    }
    return null;
  }

  async function scrollAndScan() {
    if (state.busy) return log("cuon", "Đang chạy một lượt khác, bỏ qua.");
    state.busy = true;
    state.stopFlag = false;
    try {
      const sc = findScroller();
      if (!sc) {
        await log("cuon", "Không tìm thấy khung chat để cuộn. Mở một hội thoại rồi thử lại, hoặc bấm Khảo sát giao diện.");
        return;
      }
      const conv = currentConv();
      await log("cuon", "Bắt đầu cuộn lên trong: " + conv.title);
      let same = 0,
        total = 0,
        steps = 0;
      while (!state.stopFlag && steps < 2000) {
        const r = await sendNew(false);
        total += r.sent;
        const before = sc.scrollHeight;
        sc.scrollTop = 0;
        await sleep(1800);
        steps++;
        if (sc.scrollHeight <= before + 2) {
          same++;
          if (same >= 4) break; // hết tin cũ (hoặc Zalo không nạp thêm)
        } else same = 0;
        if (steps % 10 === 0) await log("cuon", `Đã cuộn ${steps} lần, lưu thêm ${total} tin`);
      }
      const r = await sendNew(false);
      total += r.sent;
      await log("cuon", (state.stopFlag ? "Đã dừng" : "Xong") + ` sau ${steps} lần cuộn, lưu thêm ${total} tin trong: ` + conv.title);
    } catch (e) {
      await log("loi", "Cuộn lên lỗi: " + errText(e));
    } finally {
      state.busy = false;
    }
  }

  // ---------------- Khảo sát kho của trình duyệt (IndexedDB, localStorage) ----------------
  // Zalo Web có thể lưu sẵn tin nhắn trong IndexedDB. Nếu có, app chép được cả lịch sử
  // mà không cần cuộn. Bước khảo sát chỉ ghi TÊN kho, số bản ghi, TÊN trường (không ghi nội dung).
  function openDB(name) {
    return new Promise((res, rej) => {
      const r = indexedDB.open(name);
      r.onsuccess = () => res(r.result);
      r.onerror = () => rej(r.error);
      r.onupgradeneeded = () => r.transaction.abort(); // kho không tồn tại: không tạo mới
    });
  }
  function reqP(r) {
    return new Promise((res, rej) => {
      r.onsuccess = () => res(r.result);
      r.onerror = () => rej(r.error);
    });
  }
  function shape(v, depth) {
    if (v === null || v === undefined) return String(v);
    if (Array.isArray(v)) return depth > 1 ? "array" : ["array", v.length ? shape(v[0], depth + 1) : "empty"];
    if (v instanceof ArrayBuffer || ArrayBuffer.isView(v)) return "bytes";
    if (typeof Blob !== "undefined" && v instanceof Blob) return "blob";
    if (typeof v === "object") {
      if (depth > 1) return "object";
      const o = {};
      Object.keys(v).slice(0, 60).forEach((k) => (o[k] = shape(v[k], depth + 1)));
      return o;
    }
    return typeof v;
  }

  async function surveyStorage() {
    const report = { at: new Date().toISOString(), indexedDB: [], localStorageKeys: [] };
    try {
      const dbs = indexedDB.databases ? await indexedDB.databases() : [];
      for (const info of dbs) {
        const entry = { name: info.name, version: info.version, stores: [] };
        try {
          const db = await openDB(info.name);
          for (const sn of Array.from(db.objectStoreNames)) {
            const st = db.transaction(sn, "readonly").objectStore(sn);
            const count = await reqP(st.count());
            let fields = null;
            try {
              const cur = await reqP(st.openCursor());
              if (cur) fields = shape(cur.value, 0);
            } catch (_) {}
            entry.stores.push({ name: sn, keyPath: st.keyPath, indexes: Array.from(st.indexNames), count, fields });
          }
          db.close();
        } catch (e) {
          entry.error = errText(e);
        }
        report.indexedDB.push(entry);
      }
    } catch (e) {
      report.indexedDBError = errText(e);
    }
    try {
      for (let i = 0; i < localStorage.length; i++) report.localStorageKeys.push(localStorage.key(i));
    } catch (_) {}
    const totalRecords = report.indexedDB.reduce((s, d) => s + d.stores.reduce((a, b) => a + (b.count || 0), 0), 0);
    await invoke("ingest_raw", {
      batch: { source: "khao_sat", store: "cau_truc_kho", records: [{ key: report.at, json: JSON.stringify(report) }] },
    }).catch(() => {});
    await log("khao_sat", `Có ${report.indexedDB.length} kho IndexedDB, tổng ${totalRecords} bản ghi. Xem tab "Kho thô" để thấy cấu trúc.`);
    return report;
  }

  function toB64(bytes) {
    let s = "";
    const n = Math.min(bytes.length, 65536);
    for (let i = 0; i < n; i++) s += String.fromCharCode(bytes[i]);
    return btoa(s);
  }
  function safeJSON(v) {
    try {
      return JSON.stringify(v, (k, x) => {
        if (x instanceof ArrayBuffer) return { __bytes: x.byteLength, b64: toB64(new Uint8Array(x)) };
        if (ArrayBuffer.isView(x)) return { __bytes: x.byteLength, b64: toB64(new Uint8Array(x.buffer, x.byteOffset, x.byteLength)) };
        if (typeof Blob !== "undefined" && x instanceof Blob) return { __blob: x.size, type: x.type };
        if (typeof x === "bigint") return x.toString();
        return x;
      });
    } catch (e) {
      return JSON.stringify({ __loi: errText(e) });
    }
  }

  // Chép toàn bộ IndexedDB của trang (bản ghi giữ nguyên dạng JSON) vào bảng raw_records.
  async function dumpIndexedDB() {
    if (state.busy) return log("kho", "Đang chạy một lượt khác, bỏ qua.");
    state.busy = true;
    state.stopFlag = false;
    let total = 0;
    try {
      const dbs = indexedDB.databases ? await indexedDB.databases() : [];
      for (const info of dbs) {
        if (state.stopFlag) break;
        let db;
        try {
          db = await openDB(info.name);
        } catch (_) {
          continue;
        }
        for (const sn of Array.from(db.objectStoreNames)) {
          if (state.stopFlag) break;
          let lastKey = null;
          // Đọc từng đợt 300 bản ghi để không giữ giao dịch quá lâu.
          while (!state.stopFlag) {
            const st = db.transaction(sn, "readonly").objectStore(sn);
            const range = lastKey === null ? null : IDBKeyRange.lowerBound(lastKey, true);
            const got = await new Promise((res, rej) => {
              const items = [];
              const r = st.openCursor(range);
              r.onerror = () => rej(r.error);
              r.onsuccess = () => {
                const c = r.result;
                if (c && items.length < 300) {
                  items.push({ key: c.primaryKey, value: c.value });
                  c.continue();
                } else res(items);
              };
            });
            if (!got.length) break;
            lastKey = got[got.length - 1].key;
            const records = got.map((it) => {
              let j = safeJSON(it.value);
              if (j && j.length > 300000) j = JSON.stringify({ __qua_lon: j.length, dau: j.slice(0, 2000) });
              return { key: typeof it.key === "string" ? it.key : safeJSON(it.key), json: j || "null" };
            });
            await invoke("ingest_raw", { batch: { source: "idb:" + info.name, store: sn, records } });
            total += records.length;
            if (got.length < 300) break;
          }
        }
        db.close();
      }
      await log("kho", (state.stopFlag ? "Đã dừng. " : "Xong. ") + `Đã chép ${total} bản ghi IndexedDB vào kho thô.`);
    } catch (e) {
      await log("loi", "Chép IndexedDB lỗi: " + errText(e));
    } finally {
      state.busy = false;
    }
  }

  // ---------------- Khảo sát giao diện (chỉ tên class, không nội dung) ----------------
  function skeleton(el, depth) {
    if (!el || depth > 6) return null;
    const c = typeof el.className === "string" ? el.className.trim().replace(/\s+/g, ".") : "";
    const attrs = [];
    for (const a of Array.from(el.attributes || [])) {
      if (/^(id|data-[\w-]+)$/.test(a.name)) attrs.push(a.name + (a.name === "id" ? "=" + a.value.replace(/\d+/g, "#") : ""));
    }
    const kids = Array.from(el.children)
      .slice(0, 8)
      .map((k) => skeleton(k, depth + 1))
      .filter(Boolean);
    return { tag: el.tagName.toLowerCase(), cls: c || undefined, attrs: attrs.length ? attrs : undefined, kids: kids.length ? kids : undefined };
  }
  async function probePage() {
    const counts = {};
    document.querySelectorAll("body *").forEach((el) => {
      const c = typeof el.className === "string" ? el.className : "";
      c.split(/\s+/).forEach((t) => {
        if (t) counts[t] = (counts[t] || 0) + 1;
      });
    });
    const top = Object.entries(counts)
      .sort((a, b) => b[1] - a[1])
      .slice(0, 150)
      .map(([k, v]) => k + ":" + v);
    const sel = pickMessageSelector();
    const ids = Array.from(document.querySelectorAll("[id]"))
      .slice(0, 400)
      .map((e) => e.id.replace(/\d+/g, "#"))
      .filter((v, i, a) => a.indexOf(v) === i)
      .slice(0, 80);
    const report = {
      url: location.pathname,
      ipc: !!ipc(),
      chosenMessageSelector: sel,
      messageCount: sel ? document.querySelectorAll(sel).length : 0,
      convTitleFound: !!firstMatch(document, SEL.convTitle),
      scrollerFound: !!findScroller(),
      topClasses: top,
      idPatterns: ids,
      messageSkeleton: sel ? skeleton(document.querySelector(sel), 0) : null,
    };
    await log("khao_sat_giao_dien", JSON.stringify(report));
    return report;
  }

  window.__dtchat = {
    scanNow: () =>
      sendNew(true)
        .then((r) => log("luu", `Đọc thấy ${r.found} tin trong "${r.conv.title}" (bộ chọn: ${r.sel || "không tìm thấy"}), gửi ${r.sent} tin vào kho.`))
        .catch((e) => log("loi", "Lưu đoạn đang xem lỗi: " + errText(e))),
    scrollAndScan,
    stop: () => {
      state.stopFlag = true;
      return log("dung", "Đã yêu cầu dừng.");
    },
    surveyStorage,
    dumpIndexedDB,
    probePage,
    toggleAuto: () => {
      state.auto = !state.auto;
      return log("tu_dong", state.auto ? "Bật tự lưu khi trang thay đổi" : "Tắt tự lưu");
    },
  };

  // Báo đã chạy (chậm một chút để cầu nối IPC sẵn sàng).
  setTimeout(() => log("ma_chen", "Mã chèn đã chạy trên " + location.host + (ipc() ? "" : " (CHƯA có IPC)")), 2500);
})();
