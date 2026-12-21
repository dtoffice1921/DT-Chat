// Cửa sổ xem kho của DT Chat. Gọi lệnh Rust qua window.__TAURI__ (bật withGlobalTauri).
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { convertFileSrc } = window.__TAURI__.core;

let currentConv = null;
let currentTab = "chat";

const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const fmtTime = (ms) => (ms ? new Date(ms).toLocaleString("vi-VN") : "");
const fmtSize = (n) => (n == null ? "" : n > 1048576 ? (n / 1048576).toFixed(1) + " MB" : n > 1024 ? Math.round(n / 1024) + " KB" : n + " B");

let toastTimer = null;
function toast(msg) {
  const t = $("#toast");
  t.textContent = msg;
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (t.hidden = true), 4000);
}

async function refreshStats() {
  try {
    const r = await invoke("get_stats");
    const s = r.stats;
    $("#stats").innerHTML = `<b>${s.messages}</b> tin · ${s.conversations} hội thoại<br>${s.attachments} đính kèm · ${s.downloads} tệp tải về`;
    renderNotiInfo(r);
    $("#where").textContent = `Kho dữ liệu: ${r.data_dir}/dtchat.sqlite · Tệp: ${r.files_dir}`;
  } catch (e) {
    $("#stats").textContent = "Lỗi đọc kho: " + e;
  }
}

async function loadConvs() {
  const list = await invoke("list_conversations");
  const box = $("#convs");
  if (!list.length) {
    box.innerHTML = '<p class="empty" style="padding:12px">Chưa có hội thoại. Mở một tab Zalo, vào một hội thoại; app tự lưu tin đang hiện.</p>';
    return;
  }
  if (!currentConv || !list.some((c) => c.id === currentConv)) currentConv = list[0].id;
  box.innerHTML = list
    .map((c) => `<div class="conv ${c.id === currentConv ? "on" : ""}" data-id="${esc(c.id)}"><div class="t">${esc(c.title || "(chưa rõ tên)")}</div><div class="n">${c.count} tin · ${fmtTime(c.last_seen)}</div></div>`)
    .join("");
  box.querySelectorAll(".conv").forEach((el) =>
    el.addEventListener("click", () => {
      currentConv = el.dataset.id;
      loadConvs();
    })
  );
  loadMsgs();
}

async function loadMsgs() {
  if (!currentConv) return;
  const msgs = await invoke("list_messages", { convId: currentConv, limit: 2000, offset: 0 });
  const box = $("#msgs");
  const atBottom = box.scrollHeight - box.scrollTop - box.clientHeight < 40;
  let lastDate = null;
  box.innerHTML =
    msgs
      .map((m) => {
        let h = "";
        if (m.date_text && m.date_text !== lastDate) {
          lastDate = m.date_text;
          h += `<div class="date"><span>${esc(m.date_text)}</span></div>`;
        }
        const atts = (m.attachments || [])
          .map((a) => {
            const label = a.kind === "anh" ? "Ảnh" : a.kind === "tep" ? "Tệp" : "Liên kết";
            const st = a.status === "xong" ? '<span class="ok">đã tải</span>' : a.status === "loi" ? '<span class="bad">lỗi tải</span>' : "chưa tải";
            const img = a.kind === "anh" && a.local_path ? `<img src="${esc(convertFileSrc(a.local_path))}" onerror="this.remove()">` : "";
            return `<div class="att">${label}: ${esc(a.name || a.url || "")} — ${st}${img}</div>`;
          })
          .join("");
        return (
          h +
          `<div class="msg ${m.direction === "di" ? "di" : ""}"><div class="meta">${esc(m.sender || "")} ${m.time_text ? "· " + esc(m.time_text) : ""}</div>${esc(m.text || "")}${atts}</div>`
        );
      })
      .join("") || '<p class="empty">Hội thoại này chưa có tin.</p>';
  if (atBottom) box.scrollTop = box.scrollHeight;
}

async function loadFiles() {
  const r = await invoke("list_files");
  const row = (cells) => "<tr>" + cells.map((c) => `<td>${c}</td>`).join("") + "</tr>";
  const reveal = (p) => (p ? `<button data-path="${esc(p)}" class="reveal">Hiện trong Finder</button>` : "");
  $("#tab-files").innerHTML =
    `<h3>Tệp tải từ trang Zalo (${r.downloads.length})</h3>
     <p class="empty">Khi thầy bấm tải một tệp trong cửa sổ Zalo Web, app tự lưu vào thư mục của app và ghi vào đây.</p>
     <table><tr><th>Tên tệp</th><th>Hội thoại</th><th>Trạng thái</th><th>Cỡ</th><th>Lúc</th><th></th></tr>
     ${r.downloads.map((d) => row([esc(d.file_name), esc(d.conv_title || ""), esc(d.status), fmtSize(d.size), fmtTime(d.at), reveal(d.status === "xong" ? d.local_path : null)])).join("")}</table>
     <h3>Ảnh, tệp đính kèm thấy trong tin nhắn (${r.attachments.length})</h3>
     <table><tr><th>Loại</th><th>Tên / địa chỉ</th><th>Hội thoại</th><th>Trạng thái</th><th>Cỡ</th><th></th></tr>
     ${r.attachments.map((a) => row([esc(a.kind || ""), esc(a.name || a.url || ""), esc(a.conv_title || ""), esc(a.status) + (a.error ? `<br><small class="bad">${esc(a.error)}</small>` : ""), fmtSize(a.size), reveal(a.local_path)])).join("")}</table>`;
  document.querySelectorAll(".reveal").forEach((b) => b.addEventListener("click", () => invoke("reveal_path", { path: b.dataset.path }).catch((e) => toast("" + e))));
}

async function loadRaw() {
  const list = await invoke("list_raw");
  $("#tab-raw").innerHTML =
    `<p class="empty">“Khảo sát kho trình duyệt” ghi cấu trúc kho của trang Zalo vào dòng <b>khao_sat / cau_truc_kho</b>. “Chép kho trình duyệt” chép từng kho IndexedDB vào đây. Nếu thấy kho có tin nhắn thật, bước sau sẽ đổi chúng thành tin nhắn trong tab Trò chuyện.</p>` +
    (list.length
      ? list.map((r) => `<div><h3>${esc(r.source)} / ${esc(r.store)} — ${r.count} bản ghi <small class="empty">${fmtTime(r.at)}</small></h3><pre>${esc(r.sample)}</pre></div>`).join("")
      : '<p class="empty">Chưa có gì.</p>');
}

async function loadLogs() {
  const list = await invoke("list_logs");
  $("#tab-logs").innerHTML =
    `<p><button id="copy-logs">Chép nhật ký</button> <span class="empty">Dòng “khao_sat_giao_dien” chỉ có tên class của trang, không có nội dung tin.</span></p>` +
    list.map((l) => `<div class="log"><span class="t">${fmtTime(l.at)}</span><span class="k">${esc(l.kind)}</span>${l.detail.length > 400 ? `<pre>${esc(l.detail)}</pre>` : esc(l.detail)}</div>`).join("");
  $("#copy-logs").addEventListener("click", async () => {
    const text = list.map((l) => `${fmtTime(l.at)} [${l.kind}] ${l.detail}`).join("\n");
    try {
      await navigator.clipboard.writeText(text);
      toast("Đã chép nhật ký");
    } catch (e) {
      toast("Không chép được: " + e);
    }
  });
}

function refreshTab() {
  refreshStats();
  loadAccounts();
  if (currentTab === "chat") loadConvs();
  else if (currentTab === "files") loadFiles();
  else if (currentTab === "raw") loadRaw();
  else if (currentTab === "logs") loadLogs();
}

document.querySelectorAll(".tabs button").forEach((t) =>
  t.addEventListener("click", () => {
    document.querySelectorAll(".tabs button").forEach((x) => x.classList.toggle("on", x === t));
    currentTab = t.dataset.tab;
    document.querySelectorAll(".pane").forEach((p) => p.classList.toggle("on", p.id === "tab-" + currentTab));
    refreshTab();
  })
);

// ---------- Tài khoản ----------
const SERVICES = [
  { id: "zalo", name: "Zalo", ico: "Z", color: "#0068ff" },
  { id: "telegram", name: "Telegram", ico: "T", color: "#27a7e7" },
  { id: "messenger", name: "Messenger", ico: "M", color: "#a033ff" },
  { id: "tiktok", name: "TikTok", ico: "Tk", color: "#111" },
  { id: "web", name: "Trang web khác", ico: "W", color: "#7c3aed" },
];
const svcOf = (id) => SERVICES.find((x) => x.id === id) || SERVICES[4];
const icoHtml = (sv) => `<span class="ico" style="background:${sv.color}">${sv.ico}</span>`;
let addService = "zalo";
let confirmRemove = null;

function openAdd(show) {
  $("#add-card").hidden = !show;
  if (show) {
    window.scrollTo({ top: 0 });
    $("#add-name").focus();
  }
}
function renderServices() {
  $("#services").innerHTML = SERVICES.map((sv) => `<button type="button" class="svc ${sv.id === addService ? "on" : ""}" data-svc="${sv.id}">${icoHtml(sv)}${sv.name}</button>`).join("");
  document.querySelectorAll(".svc").forEach((b) =>
    b.addEventListener("click", () => {
      addService = b.dataset.svc;
      $("#add-url").hidden = addService !== "web";
      renderServices();
      (addService === "web" ? $("#add-url") : $("#add-name")).focus();
    })
  );
}
$("#add-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  $("#add-err").hidden = true;
  try {
    await invoke("add_account", { name: $("#add-name").value, service: addService, url: addService === "web" ? $("#add-url").value : null });
    $("#add-name").value = "";
    $("#add-url").value = "";
    openAdd(false);
  } catch (er) {
    $("#add-err").textContent = String(er);
    $("#add-err").hidden = false;
  }
});
$("#add-close").addEventListener("click", () => openAdd(false));
listen("dtchat://add-account", () => openAdd(true));

async function loadAccounts() {
  const { accounts } = await invoke("list_accounts");
  if (!accounts.length) openAdd(true);
  const sel = $("#acc");
  const keep = sel.value;
  const zalo = accounts.filter((a) => a.service === "zalo");
  sel.innerHTML = zalo.map((a) => `<option value="${esc(a.id)}">${esc(a.name)}</option>`).join("") || '<option value="">(chưa có tab Zalo)</option>';
  if (zalo.some((a) => a.id === keep)) sel.value = keep;
  $("#accs").innerHTML = accounts.length
    ? accounts
        .map((a) => {
          const sv = svcOf(a.service);
          const info = a.service === "zalo" ? `${a.messages} tin đã lưu` : sv.name;
          return `<div class="acc" data-id="${esc(a.id)}">${icoHtml(sv)}<input value="${esc(a.name)}" title="Sửa tên rồi bấm Enter">
            <small>${esc(info)}</small><button class="open">Mở</button>
            <button class="danger rm">${confirmRemove === a.id ? "Bấm lần nữa" : "Bỏ"}</button></div>`;
        })
        .join("")
    : '<span class="empty">Chưa có tài khoản. Chọn loại ở thẻ “Thêm tài khoản” phía trên.</span>';
  document.querySelectorAll(".acc").forEach((el) => {
    const id = el.dataset.id;
    const input = el.querySelector("input");
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter") invoke("rename_account", { accountId: id, name: input.value }).then(() => toast("Đã đổi tên")).catch((er) => toast("" + er));
    });
    el.querySelector(".open").addEventListener("click", () => invoke("switch_tab", { tab: id }));
    el.querySelector(".rm").addEventListener("click", async () => {
      if (confirmRemove !== id) {
        confirmRemove = id;
        return loadAccounts();
      }
      confirmRemove = null;
      await invoke("remove_account", { accountId: id }).catch((er) => toast("" + er));
      toast("Đã bỏ tài khoản khỏi thanh tab. Tin đã lưu vẫn còn trong kho.");
      loadAccounts();
    });
  });
}

// ---------- Cập nhật ----------
async function checkUpdate(manual) {
  const info = $("#update-info");
  const btn = $("#btn-install-update");
  try {
    const r = await invoke("check_update");
    btn.hidden = true;
    if (!r.configured) {
      info.innerHTML = `Bản đang dùng: <b>${esc(r.current)}</b>. Bản này chưa cài nơi phát hành bản mới, nên chưa tự cập nhật được (xem mục “Cập nhật” trong hướng dẫn).`;
    } else if (r.available) {
      info.innerHTML = `Có bản mới <b>${esc(r.version)}</b> (đang dùng ${esc(r.current)}).` + (r.notes ? `<br>${esc(r.notes)}` : "") +
        "<br>Bấm Cập nhật: app tải bản mới, tự mở lại; các tab vẫn giữ đăng nhập.";
      btn.textContent = "Cập nhật lên " + r.version;
      btn.hidden = false;
    } else {
      info.innerHTML = `Bản đang dùng: <b>${esc(r.current)}</b>, đã là bản mới nhất.`;
    }
  } catch (e) {
    info.innerHTML = `<span class="bad">Không kiểm tra được: ${esc(e)}</span>`;
  }
  if (manual) toast("Đã kiểm tra cập nhật");
}
$("#btn-check-update").addEventListener("click", () => checkUpdate(true));
$("#btn-install-update").addEventListener("click", async () => {
  const btn = $("#btn-install-update");
  btn.disabled = true;
  btn.textContent = "Đang tải bản mới…";
  try {
    await invoke("install_update");
  } catch (e) {
    toast("Cập nhật lỗi: " + e);
    btn.disabled = false;
    checkUpdate(false);
  }
});

// ---------- Thông báo ----------
function renderNotiInfo(r) {
  const n = r.notify || {};
  const lines = [];
  if (n.dev) {
    lines.push("Đang chạy bằng <b>cargo tauri dev</b>: macOS ghi thông báo dưới tên <b>Terminal</b>. Thông báo chỉ hiện nếu Terminal được bật trong Cài đặt hệ thống › Thông báo. Chạy bản <b>DT Chat.app</b> (xem hướng dẫn) để thông báo hiện dưới tên DT Chat.");
  } else {
    lines.push("Thông báo hiện dưới tên <b>DT Chat</b>. Nếu không thấy, mở Cài đặt hệ thống › Thông báo › DT Chat và bật Cho phép thông báo.");
  }
  lines.push(n.last_page_notify ? `Lần cuối trang báo tin mới: ${fmtTime(n.last_page_notify)}.` : "Chưa có trang nào báo tin mới.");
  if (n.last_error) lines.push(`<span class="bad">Lỗi gần nhất: ${esc(n.last_error)}</span>`);
  $("#noti-info").innerHTML = lines.join("<br>");
}
$("#btn-test-noti").addEventListener("click", async () => {
  try {
    await invoke("test_notification");
    toast("Đã gửi thông báo thử. Nếu không thấy, xem dòng hướng dẫn trong thẻ Thông báo.");
  } catch (e) {
    toast("Không gửi được: " + e);
  }
  refreshStats();
});

$("#btn-fetch").addEventListener("click", async () => {
  try {
    const n = await invoke("fetch_attachments");
    toast(n ? `Đang tải ${n} ảnh/tệp đính kèm…` : "Không còn ảnh/tệp nào chờ tải");
  } catch (e) {
    toast("" + e);
  }
});
document.querySelectorAll("[data-action]").forEach((b) =>
  b.addEventListener("click", async () => {
    try {
      const accountId = $("#acc").value;
      if (!accountId) return toast("Chưa có tài khoản nào");
      await invoke("run_zalo_action", { accountId, action: b.dataset.action });
      toast("Đã gửi lệnh: " + b.textContent);
    } catch (e) {
      toast("" + e);
    }
  })
);

// Cập nhật khi Rust báo có dữ liệu mới (gom lại tối đa mỗi giây một lần).
let pending = null;
listen("dtchat://updated", () => {
  if (pending) return;
  pending = setTimeout(() => {
    pending = null;
    renderServices();
refreshTab();
  }, 1000);
});

renderServices();
refreshTab();
checkUpdate(false);
