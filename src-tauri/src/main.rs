//! DT Chat — ban thu: ung dung chat tren Mac, nhieu tai khoan dang TAB (Zalo Web, Telegram Web,
//! trang web khac). Mot cua so; thanh tab o tren; moi tab mot tai khoan voi phien dang nhap rieng.
//! Thay nhan, gui tin binh thuong ngay trong Zalo Web. Ben canh do, app chep tin nhan chu
//! va tep vao SQLite cuc bo de luu tru. App KHONG tu gui tin hay bam gi thay nguoi dung.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod db;

use db::{ConvRef, MessageBatch, RawBatch};
use rusqlite::Connection;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::webview::{DownloadEvent, PageLoadEvent, WebviewBuilder};
use tauri::window::WindowBuilder;
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, Webview, WebviewUrl, Window, WindowEvent,
};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::UpdaterExt;

const ZALO_URL: &str = "https://chat.zalo.me/";
const TELEGRAM_URL: &str = "https://web.telegram.org/a/";
/// messenger.com da dong tu thang 4/2026; Meta chuyen tin nhan tren may tinh sang facebook.com.
const MESSENGER_URL: &str = "https://www.facebook.com/messages/";
const TIKTOK_URL: &str = "https://www.tiktok.com/messages";
/// Zalo Web chi chay tot tren trinh duyet quen thuoc, nen app tu xung la Safari tren Mac.
const SAFARI_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";
/// Ma chen dung chung moi tab: thong bao tin moi, so tin chua doc.
const COMMON_JS: &str = include_str!("../inject/common.js");
/// Ma chen rieng cho Zalo Web: doc tin nhan, gui sang Rust de luu kho.
const ZALO_READER_JS: &str = include_str!("../inject/zalo-reader.js");

/// Khoa cong khai de kiem chu ky ban cap nhat va dia chi tep latest.json.
/// Kich ban phat-hanh.sh dat hai bien nay luc dung app; bien dich thuong thi bo trong (nut Cap nhat bao chua cai).
const UPDATE_PUBKEY: Option<&str> = option_env!("DTCHAT_UPDATER_PUBKEY");
const UPDATE_URL: Option<&str> = option_env!("DTCHAT_UPDATE_URL");

const MAIN: &str = "main";
const TABS: &str = "tabs";
const VIEWER: &str = "viewer";
const ACC_PREFIX: &str = "acc-";
/// Chieu cao thanh tab khi mo ra (diem logic).
const BAR_OPEN_H: f64 = 50.0;
/// Khi thanh tab tu an: con mot dai mong o tren cung (cua so thuong: chua cho 3 nut do-vang-xanh
/// cua macOS va de keo cua so; toan man hinh: dai rat mong de re chuot len la hien).
const BAR_SLIM_H: f64 = 30.0;
const BAR_SLIM_FULLSCREEN_H: f64 = 6.0;

/// Trang thai thanh tab: dang mo hay thu gon, co ghim (luon hien) khong.
#[derive(Clone, Copy)]
struct BarState {
    open: bool,
    pinned: bool,
}

/// Mot lan tai tep dang chay.
struct PendingDownload {
    id: i64,
    path: PathBuf,
}

struct AppState {
    db: Mutex<Connection>,
    data_dir: PathBuf,
    files_dir: PathBuf,
    /// Tai tep dang chay: url -> thong tin
    pending: Mutex<HashMap<String, PendingDownload>>,
    /// Hoi thoai dang mo trong tung tab Zalo: nhan webview -> hoi thoai
    active_conv: Mutex<HashMap<String, ConvRef>>,
    /// Tab dang hien: "viewer" hoac ma tai khoan
    active_tab: Mutex<String>,
    /// Lan cuoi trang bao tin moi (ms) va loi thong bao gan nhat, de tab Kho hien cho thay.
    notify_status: Mutex<(Option<i64>, Option<String>)>,
    bar: Mutex<BarState>,
}

/// Hien mot thong bao cua he dieu hanh; ghi lai loi neu co.
fn show_notification(app: &AppHandle, title: &str, body: &str) -> Result<(), String> {
    let r = app.notification().builder().title(title).body(body).show().map_err(err);
    if let Err(e) = &r {
        app.state::<AppState>().notify_status.lock().unwrap().1 = Some(e.clone());
        db::log(&app.state::<AppState>().db.lock().unwrap(), "thong_bao", &format!("Lỗi hiện thông báo: {e}"));
    }
    r
}

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// Bao cho thanh tab va tab Kho cap nhat lai.
fn notify(app: &AppHandle) {
    let _ = app.emit("dtchat://updated", ());
}

/// Ma tai khoan tu nhan webview ("zalo-<ma>").
fn account_of(label: &str) -> Option<String> {
    label.strip_prefix(ACC_PREFIX).map(str::to_string)
}

fn acc_label(account_id: &str) -> String {
    format!("{ACC_PREFIX}{account_id}")
}

/// 16 byte ngau nhien (hex 32 ky tu) dung lam ma tai khoan va ma kho trinh duyet rieng.
fn new_account_id() -> String {
    let mut out = String::new();
    for i in 0..2u64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos());
        h.write_u64(i);
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
fn id_bytes(account_id: &str) -> [u8; 16] {
    let mut b = [0u8; 16];
    for (i, chunk) in account_id.as_bytes().chunks(2).take(16).enumerate() {
        b[i] = u8::from_str_radix(std::str::from_utf8(chunk).unwrap_or("0"), 16).unwrap_or(0);
    }
    b
}

fn valid_account_id(id: &str) -> bool {
    id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit())
}

/// Dia chi trang cua tung loai tai khoan. "web": dia chi thay nhap (chi https).
fn service_url(service: &str, custom: Option<&str>) -> Result<String, String> {
    match service {
        "zalo" => Ok(ZALO_URL.into()),
        "telegram" => Ok(TELEGRAM_URL.into()),
        "messenger" => Ok(MESSENGER_URL.into()),
        "tiktok" => Ok(TIKTOK_URL.into()),
        "web" => {
            let raw = custom.unwrap_or("").trim();
            let raw = if raw.contains("://") { raw.to_string() } else { format!("https://{raw}") };
            let url: tauri::Url = raw.parse().map_err(|_| "Địa chỉ web không hợp lệ".to_string())?;
            if url.scheme() != "https" || url.host_str().is_none() {
                return Err("Chỉ nhận địa chỉ bắt đầu bằng https://".into());
            }
            Ok(url.to_string())
        }
        _ => Err(format!("Loại tài khoản không hỗ trợ: {service}")),
    }
}

// ================= Bo cuc cua so: thanh tab + vung noi dung =================

fn main_window(app: &AppHandle) -> Option<Window> {
    app.get_window(MAIN)
}

/// Kich thuoc ca cua so (diem logic). Tren macOS cua so dung kieu thanh tieu de "Overlay",
/// nen vung noi dung phu ca phan thanh tieu de: thanh tab tu ve phan do, khong con bi che.
fn window_size(win: &Window) -> (f64, f64) {
    let scale = win.scale_factor().unwrap_or(1.0);
    let size = win.inner_size().map(|s| s.to_logical::<f64>(scale)).unwrap_or(LogicalSize::new(1200.0, 800.0));
    (size.width, size.height)
}

/// Chieu cao dai mong (khi thanh tab tu an).
fn slim_height(win: &Window) -> f64 {
    if win.is_fullscreen().unwrap_or(false) {
        BAR_SLIM_FULLSCREEN_H
    } else {
        BAR_SLIM_H
    }
}

/// Mep tren cua vung noi dung. Thanh tab tu an thi noi dung dung yen duoi dai mong;
/// khi thanh tab mo ra, no TRUOT DE LEN noi dung (khong day trang Zalo xuong), nen khong giat.
/// Chi khi ghim, noi dung moi nam duoi ca thanh tab.
fn content_top(app: &AppHandle, win: &Window) -> f64 {
    if app.state::<AppState>().bar.lock().unwrap().pinned {
        BAR_OPEN_H
    } else {
        slim_height(win)
    }
}

/// Chieu cao khung thanh tab luc nay (mo: 50, thu gon: dai mong).
fn tabs_height(app: &AppHandle, win: &Window) -> f64 {
    let b = *app.state::<AppState>().bar.lock().unwrap();
    if b.open || b.pinned {
        BAR_OPEN_H
    } else {
        slim_height(win)
    }
}

/// Vi tri, kich thuoc vung noi dung: (y, rong, cao).
fn content_rect(app: &AppHandle, win: &Window) -> (f64, f64, f64) {
    let (w, h) = window_size(win);
    let top = content_top(app, win);
    (top, w, (h - top).max(100.0))
}

/// Chi doi co khung thanh tab (nhe, khong dung toi trang Zalo).
fn size_tabs(app: &AppHandle, win: &Window) {
    let (w, _) = window_size(win);
    if let Some(tabs) = app.get_webview(TABS) {
        let _ = tabs.set_size(LogicalSize::new(w, tabs_height(app, win)));
    }
}

/// Dua khung thanh tab len tren cung, de no de len trang Zalo khi mo ra.
fn tabs_to_front(app: &AppHandle, win: &Window) {
    if let Some(tabs) = app.get_webview(TABS) {
        let _ = tabs.reparent(win);
    }
}

/// Dat lai vi tri, kich thuoc moi webview (khi doi co cua so, toan man hinh, ghim/bo ghim).
fn layout(win: &Window) {
    let app = win.app_handle();
    let (top, w, h) = content_rect(app, win);
    for wv in win.webviews() {
        if wv.label() == TABS {
            let _ = wv.set_position(LogicalPosition::new(0.0, 0.0));
            let _ = wv.set_size(LogicalSize::new(w, tabs_height(app, win)));
        } else {
            let _ = wv.set_position(LogicalPosition::new(0.0, top));
            let _ = wv.set_size(LogicalSize::new(w, h));
        }
    }
    emit_bar(app, win);
}

/// Bao cho thanh tab biet dang mo hay thu gon, co ghim, co dang toan man hinh khong.
fn emit_bar(app: &AppHandle, win: &Window) {
    let b = *app.state::<AppState>().bar.lock().unwrap();
    let _ = app.emit_to(
        TABS,
        "dtchat://bar",
        serde_json::json!({
            "open": b.open || b.pinned,
            "pinned": b.pinned,
            "fullscreen": win.is_fullscreen().unwrap_or(false),
            "mac": cfg!(target_os = "macos"),
        }),
    );
}

/// Hien mot tab ("viewer" hoac ma tai khoan), an cac tab con lai.
fn show_tab(app: &AppHandle, tab: &str) -> Result<(), String> {
    let win = main_window(app).ok_or("Chưa có cửa sổ chính")?;
    let target = if tab == VIEWER { VIEWER.to_string() } else { acc_label(tab) };
    if tab != VIEWER {
        ensure_account_webview(app, tab)?;
    }
    for wv in win.webviews() {
        if wv.label() == TABS {
            continue;
        }
        if wv.label() == target {
            wv.show().map_err(err)?;
            let _ = wv.set_focus();
        } else {
            let _ = wv.hide();
        }
    }
    *app.state::<AppState>().active_tab.lock().unwrap() = tab.to_string();
    if tab != VIEWER {
        db::touch_account(&app.state::<AppState>().db.lock().unwrap(), tab);
    }
    notify(app);
    Ok(())
}

/// Tao webview Zalo cho mot tai khoan (an), neu chua co.
fn ensure_account_webview(app: &AppHandle, account_id: &str) -> Result<(), String> {
    if !valid_account_id(account_id) {
        return Err("Mã tài khoản không hợp lệ".into());
    }
    let label = acc_label(account_id);
    if app.get_webview(&label).is_some() {
        return Ok(());
    }
    let state = app.state::<AppState>();
    let (_, service, url) = db::account(&state.db.lock().unwrap(), account_id).ok_or("Không tìm thấy tài khoản")?;
    let page = service_url(&service, url.as_deref())?;
    let win = main_window(app).ok_or("Chưa có cửa sổ chính")?;
    let (top, w, h) = content_rect(app, &win);

    let handle = app.clone();
    let mut builder = WebviewBuilder::new(&label, WebviewUrl::External(page.parse().map_err(err)?))
        .user_agent(SAFARI_UA)
        .initialization_script(COMMON_JS);
    if service == "zalo" {
        builder = builder.initialization_script(ZALO_READER_JS);
    }

    // Moi tai khoan mot kho trinh duyet rieng (cookie, phien dang nhap, IndexedDB).
    #[cfg(any(target_os = "macos", windows))]
    let builder = builder.profile_identifier(id_bytes(account_id));
    #[cfg(not(any(target_os = "macos", windows)))]
    let builder = builder.data_directory(state.data_dir.join("profiles").join(account_id));

    let builder = builder
        // Ghi nhat ky moi lan trang tai xong, de biet trang co mo duoc trong khung web khong.
        .on_page_load(|wv, payload| {
            if matches!(payload.event(), PageLoadEvent::Finished) {
                let url = payload.url();
                let msg = format!("Trang tải xong: {}{}", url.host_str().unwrap_or(""), url.path());
                let app = wv.app_handle();
                let st = app.state::<AppState>();
                let conn = st.db.lock().unwrap();
                let who = account_of(wv.label()).and_then(|a| db::account_name(&conn, &a)).unwrap_or_default();
                db::log(&conn, "trang", &format!("[{who}] {msg}"));
                drop(conn);
                notify(app);
            }
        })
        // Bat su kien tai tep cua khung web: luu vao thu muc cua app va ghi vao kho.
        .on_download(move |wv, event| {
            let state = handle.state::<AppState>();
            match event {
                DownloadEvent::Requested { url, destination } => {
                    let url_s = url.to_string();
                    let suggested = destination
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| name_from_url(&url_s));
                    let name = safe_file_name(&suggested);
                    let target = unique_path(&state.files_dir, &name);
                    *destination = target.clone();
                    let conv = state.active_conv.lock().unwrap().get(wv.label()).cloned();
                    let id = {
                        let conn = state.db.lock().unwrap();
                        db::download_started(&conn, &url_s, conv.as_ref(), &name, &target.to_string_lossy())
                    };
                    state.pending.lock().unwrap().insert(url_s, PendingDownload { id, path: target });
                    notify(&handle);
                    true
                }
                DownloadEvent::Finished { url, path, success } => {
                    let entry = state.pending.lock().unwrap().remove(&url.to_string());
                    if let Some(p) = entry {
                        // Tren macOS `path` luon la None, nen dung duong dan da dat luc bat dau.
                        let real = path.unwrap_or(p.path);
                        let size = std::fs::metadata(&real).ok().map(|m| m.len() as i64);
                        db::download_finished(&state.db.lock().unwrap(), p.id, success, size);
                    }
                    notify(&handle);
                    true
                }
                _ => true,
            }
        });

    let wv = win
        .add_child(builder, LogicalPosition::new(0.0, top), LogicalSize::new(w, h))
        .map_err(err)?;
    let _ = wv.hide();
    tabs_to_front(app, &win);
    Ok(())
}

// ================= Lenh danh cho trang Zalo (chi ghi) =================

#[tauri::command]
fn ingest_messages(app: AppHandle, webview: Webview, state: State<AppState>, mut batch: MessageBatch) -> CmdResult<usize> {
    let account = account_of(webview.label());
    if let Some(c) = batch.active_conv.as_mut() {
        c.account = account.clone();
        state.active_conv.lock().unwrap().insert(webview.label().to_string(), c.clone());
    }
    let n = {
        let mut conn = state.db.lock().unwrap();
        db::insert_messages(&mut conn, batch).map_err(err)?
    };
    notify(&app);
    Ok(n)
}

#[tauri::command]
fn ingest_raw(app: AppHandle, webview: Webview, state: State<AppState>, mut batch: RawBatch) -> CmdResult<usize> {
    if let Some(a) = account_of(webview.label()) {
        batch.source = format!("{}:{}", &a[..8], batch.source);
    }
    let n = {
        let mut conn = state.db.lock().unwrap();
        db::insert_raw(&mut conn, batch).map_err(err)?
    };
    notify(&app);
    Ok(n)
}

#[tauri::command]
fn ingest_log(app: AppHandle, webview: Webview, state: State<AppState>, kind: String, detail: String) -> CmdResult<()> {
    let kind: String = kind.chars().take(40).collect();
    let conn = state.db.lock().unwrap();
    let who = account_of(webview.label())
        .and_then(|a| db::account_name(&conn, &a))
        .unwrap_or_default();
    let detail = if who.is_empty() { detail } else { format!("[{who}] {detail}") };
    db::log(&conn, &kind, &detail);
    drop(conn);
    notify(&app);
    Ok(())
}

/// Trang goi `new Notification(...)` → ma chen chuyen sang day → hien thong bao cua Mac.
#[tauri::command]
fn page_notify(app: AppHandle, webview: Webview, state: State<AppState>, title: String, body: Option<String>) -> CmdResult<()> {
    let name = account_of(webview.label())
        .and_then(|a| db::account_name(&state.db.lock().unwrap(), &a))
        .unwrap_or_else(|| "DT Chat".into());
    let title: String = title.chars().take(200).collect();
    let body: String = body.unwrap_or_default().chars().take(500).collect();
    state.notify_status.lock().unwrap().0 = Some(db::now_ms());
    let r = show_notification(&app, &format!("{title} · {name}"), &body);
    notify(&app);
    r
}

/// Nut "Thu thong bao" trong tab Kho.
#[tauri::command]
fn test_notification(app: AppHandle) -> CmdResult<()> {
    let r = show_notification(&app, "DT Chat", "Thông báo thử: nếu thầy thấy dòng này thì thông báo đã chạy.");
    db::log(
        &app.state::<AppState>().db.lock().unwrap(),
        "thong_bao",
        if r.is_ok() { "Đã gửi thông báo thử cho macOS" } else { "Gửi thông báo thử lỗi" },
    );
    notify(&app);
    r
}

/// So tin chua doc cua mot tai khoan (doc tu tieu de trang). Cap nhat so tren tab va bieu tuong Dock.
#[tauri::command]
fn page_unread(app: AppHandle, webview: Webview, state: State<AppState>, count: i64) -> CmdResult<()> {
    let Some(acc) = account_of(webview.label()) else { return Ok(()) };
    let total = db::set_unread(&state.db.lock().unwrap(), &acc, count);
    if let Some(win) = main_window(&app) {
        let _ = win.set_badge_count(if total > 0 { Some(total) } else { None });
    }
    notify(&app);
    Ok(())
}

// ================= Lenh cho thanh tab va tab Kho =================

#[tauri::command]
fn list_accounts(state: State<AppState>) -> CmdResult<serde_json::Value> {
    let list = db::accounts(&state.db.lock().unwrap()).map_err(err)?;
    let active = state.active_tab.lock().unwrap().clone();
    Ok(serde_json::json!({ "accounts": list, "active": active }))
}

/// Thanh tab mo ra (re chuot len) hoac thu gon (chuot roi di). Chi doi co khung thanh tab;
/// hieu ung truot do CSS trong thanh tab lam, trang Zalo dung yen.
#[tauri::command]
fn set_bar_open(app: AppHandle, open: bool) -> CmdResult<()> {
    {
        let state = app.state::<AppState>();
        let mut b = state.bar.lock().unwrap();
        if b.open == open {
            return Ok(());
        }
        b.open = open;
    }
    if let Some(win) = main_window(&app) {
        size_tabs(&app, &win);
    }
    Ok(())
}

/// Ghim thanh tab (luon hien) hoac bo ghim (tu an). Nho lai cho lan mo app sau.
#[tauri::command]
fn set_bar_pinned(app: AppHandle, pinned: bool) -> CmdResult<()> {
    app.state::<AppState>().bar.lock().unwrap().pinned = pinned;
    db::set_setting(&app.state::<AppState>().db.lock().unwrap(), "bar_pinned", if pinned { "1" } else { "0" });
    if let Some(win) = main_window(&app) {
        layout(&win);
    }
    Ok(())
}

#[tauri::command]
fn get_bar_state(app: AppHandle) -> serde_json::Value {
    let b = *app.state::<AppState>().bar.lock().unwrap();
    let fullscreen = main_window(&app).and_then(|w| w.is_fullscreen().ok()).unwrap_or(false);
    serde_json::json!({ "open": b.open || b.pinned, "pinned": b.pinned, "fullscreen": fullscreen, "mac": cfg!(target_os = "macos") })
}

#[tauri::command]
fn switch_tab(app: AppHandle, tab: String) -> CmdResult<()> {
    show_tab(&app, &tab)
}

#[tauri::command]
fn add_account(app: AppHandle, state: State<AppState>, name: String, service: String, url: Option<String>) -> CmdResult<String> {
    let page = service_url(&service, url.as_deref())?;
    let default_name = match service.as_str() {
        "zalo" => "Zalo".to_string(),
        "telegram" => "Telegram".to_string(),
        "messenger" => "Messenger".to_string(),
        "tiktok" => "TikTok".to_string(),
        _ => tauri::Url::parse(&page).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or("Trang web".into()),
    };
    let name = name.trim();
    let name: String = if name.is_empty() { default_name } else { name.chars().take(60).collect() };
    let id = new_account_id();
    db::add_account(&state.db.lock().unwrap(), &id, &name, &service, &page).map_err(err)?;
    show_tab(&app, &id)?;
    Ok(id)
}

#[tauri::command]
fn rename_account(app: AppHandle, state: State<AppState>, account_id: String, name: String) -> CmdResult<()> {
    let name: String = name.trim().chars().take(60).collect();
    if name.is_empty() {
        return Err("Tên không được để trống".into());
    }
    db::rename_account(&state.db.lock().unwrap(), &account_id, &name).map_err(err)?;
    notify(&app);
    Ok(())
}

/// Bo tai khoan khoi thanh tab va dong tab cua no. Tin da chep van con trong kho.
#[tauri::command]
fn remove_account(app: AppHandle, state: State<AppState>, account_id: String) -> CmdResult<()> {
    if let Some(wv) = app.get_webview(&acc_label(&account_id)) {
        let _ = wv.close();
    }
    db::remove_account(&state.db.lock().unwrap(), &account_id).map_err(err)?;
    let total = db::set_unread(&state.db.lock().unwrap(), "", 0);
    if let Some(win) = main_window(&app) {
        let _ = win.set_badge_count(if total > 0 { Some(total) } else { None });
    }
    let was_active = *state.active_tab.lock().unwrap() == account_id;
    if was_active {
        show_tab(&app, VIEWER)?;
    }
    notify(&app);
    Ok(())
}

/// Chay mot thao tac DA DINH SAN cua ma chen trong tab Zalo cua mot tai khoan.
#[tauri::command]
fn run_zalo_action(app: AppHandle, account_id: String, action: String) -> CmdResult<()> {
    let call = match action.as_str() {
        "scan" => "scanNow()",
        "scroll_all" => "scrollAndScan()",
        "stop" => "stop()",
        "survey_storage" => "surveyStorage()",
        "dump_idb" => "dumpIndexedDB()",
        "probe" => "probePage()",
        "toggle_auto" => "toggleAuto()",
        _ => return Err(format!("Thao tác không hỗ trợ: {action}")),
    };
    let is_zalo = db::account(&app.state::<AppState>().db.lock().unwrap(), &account_id).is_some_and(|a| a.1 == "zalo");
    if !is_zalo {
        return Err("Chỉ tab Zalo mới chép tin vào kho được.".into());
    }
    let wv = app
        .get_webview(&acc_label(&account_id))
        .ok_or("Tab của tài khoản này chưa mở.")?;
    wv.eval(format!(
        "window.__dtchat ? window.__dtchat.{call} : console.warn('DT Chat: ma chen chua chay tren trang nay')"
    ))
    .map_err(err)
}

#[tauri::command]
fn get_stats(state: State<AppState>) -> serde_json::Value {
    let conn = state.db.lock().unwrap();
    let (last, last_err) = state.notify_status.lock().unwrap().clone();
    serde_json::json!({
        "notify": { "dev": tauri::is_dev(), "last_page_notify": last, "last_error": last_err },
        "stats": db::stats(&conn),
        "data_dir": state.data_dir.to_string_lossy(),
        "files_dir": state.files_dir.to_string_lossy(),
    })
}

#[tauri::command]
fn list_conversations(state: State<AppState>) -> CmdResult<Vec<serde_json::Value>> {
    db::conversations(&state.db.lock().unwrap()).map_err(err)
}

#[tauri::command]
fn list_messages(state: State<AppState>, conv_id: String, limit: Option<i64>, offset: Option<i64>) -> CmdResult<Vec<serde_json::Value>> {
    db::messages(&state.db.lock().unwrap(), &conv_id, limit.unwrap_or(500), offset.unwrap_or(0)).map_err(err)
}

#[tauri::command]
fn list_files(state: State<AppState>) -> CmdResult<serde_json::Value> {
    db::files(&state.db.lock().unwrap()).map_err(err)
}

#[tauri::command]
fn list_raw(state: State<AppState>) -> CmdResult<Vec<serde_json::Value>> {
    db::raw_summary(&state.db.lock().unwrap()).map_err(err)
}

#[tauri::command]
fn list_logs(state: State<AppState>) -> CmdResult<Vec<serde_json::Value>> {
    db::logs(&state.db.lock().unwrap(), 300).map_err(err)
}

// ================= Cap nhat =================

fn make_updater(app: &AppHandle) -> Result<Option<tauri_plugin_updater::Updater>, String> {
    let (Some(pk), Some(url)) = (UPDATE_PUBKEY, UPDATE_URL) else { return Ok(None) };
    if pk.trim().is_empty() || url.trim().is_empty() {
        return Ok(None);
    }
    let updater = app
        .updater_builder()
        .pubkey(pk.trim())
        .endpoints(vec![url.trim().parse().map_err(err)?])
        .map_err(err)?
        .build()
        .map_err(err)?;
    Ok(Some(updater))
}

/// Xem co ban moi khong. Khong tai gi.
#[tauri::command]
async fn check_update(app: AppHandle) -> CmdResult<serde_json::Value> {
    let current = app.package_info().version.to_string();
    let Some(updater) = make_updater(&app)? else {
        return Ok(serde_json::json!({ "configured": false, "current": current }));
    };
    match updater.check().await.map_err(err)? {
        Some(u) => Ok(serde_json::json!({
            "configured": true, "current": current, "available": true,
            "version": u.version, "notes": u.body,
        })),
        None => Ok(serde_json::json!({ "configured": true, "current": current, "available": false })),
    }
}

/// Tai ban moi (da kiem chu ky), thay app tai cho roi mo lai.
/// App giu nguyen ma dinh danh va thu muc du lieu, nen cac tab van dang nhap.
#[tauri::command]
async fn install_update(app: AppHandle) -> CmdResult<()> {
    let updater = make_updater(&app)?.ok_or("Bản này chưa cài nơi phát hành bản mới.")?;
    let update = updater.check().await.map_err(err)?.ok_or("Đang dùng bản mới nhất.")?;
    db::log(&app.state::<AppState>().db.lock().unwrap(), "cap_nhat", &format!("Đang tải bản {}", update.version));
    update.download_and_install(|_, _| {}, || {}).await.map_err(err)?;
    db::log(&app.state::<AppState>().db.lock().unwrap(), "cap_nhat", &format!("Đã cài bản {}, mở lại app", update.version));
    app.restart();
}

// ================= Tep =================

fn safe_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '\0' | '\n' | '\r') { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.').to_string();
    let cleaned: String = cleaned.chars().take(150).collect();
    if cleaned.is_empty() {
        "tep".into()
    } else {
        cleaned
    }
}

/// Them so thu tu neu ten da co: "a.pdf" -> "a (1).pdf".
fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    for i in 1..10_000 {
        let p = dir.join(format!("{stem} ({i}){ext}"));
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{}-{}", db::now_ms(), name))
}

fn name_from_url(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let last = path.rsplit('/').next().unwrap_or("");
    if last.is_empty() {
        format!("tep-{}", db::now_ms())
    } else {
        last.to_string()
    }
}

/// Tai ve cac anh/tep dinh kem ma ma chen da ghi lai dia chi (http/https). Chay nen.
#[tauri::command]
fn fetch_attachments(app: AppHandle) -> CmdResult<usize> {
    let state = app.state::<AppState>();
    let jobs = db::pending_attachments(&state.db.lock().unwrap(), 300).map_err(err)?;
    let n = jobs.len();
    let handle = app.clone();
    std::thread::spawn(move || {
        let state = handle.state::<AppState>();
        let dir = state.files_dir.join("dinh-kem");
        let _ = std::fs::create_dir_all(&dir);
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(120)))
            .build()
            .into();
        for (id, url, name, _kind) in jobs {
            let result = (|| -> Result<(PathBuf, i64), String> {
                let resp = agent
                    .get(&url)
                    .header("User-Agent", SAFARI_UA)
                    .header("Referer", ZALO_URL)
                    .call()
                    .map_err(err)?;
                let mut body = resp.into_body();
                let mut buf = Vec::new();
                body.as_reader()
                    .take(500 * 1024 * 1024)
                    .read_to_end(&mut buf)
                    .map_err(err)?;
                let fname = safe_file_name(&name.clone().unwrap_or_else(|| name_from_url(&url)));
                let path = unique_path(&dir, &fname);
                std::fs::write(&path, &buf).map_err(err)?;
                Ok((path, buf.len() as i64))
            })();
            let conn = state.db.lock().unwrap();
            match result {
                Ok((p, size)) => db::attachment_done(&conn, id, Some(&p.to_string_lossy()), Some(size), None),
                Err(e) => db::attachment_done(&conn, id, None, None, Some(&e)),
            }
            drop(conn);
            notify(&handle);
        }
        db::log(&state.db.lock().unwrap(), "dinh_kem", &format!("Đã chạy xong lượt tải {n} tệp đính kèm"));
        notify(&handle);
    });
    Ok(n)
}

/// Mo Finder tai tep (chi trong thu muc du lieu cua app).
#[tauri::command]
fn reveal_path(state: State<AppState>, path: String) -> CmdResult<()> {
    let canon = PathBuf::from(&path).canonicalize().map_err(err)?;
    let base = state.data_dir.canonicalize().map_err(err)?;
    if !canon.starts_with(&base) {
        return Err("Chỉ mở được tệp trong thư mục dữ liệu của app".into());
    }
    #[cfg(target_os = "macos")]
    std::process::Command::new("open").arg("-R").arg(&canon).spawn().map_err(err)?;
    #[cfg(not(target_os = "macos"))]
    let _ = canon;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let files_dir = data_dir.join("tep-zalo");
            std::fs::create_dir_all(&files_dir)?;
            let conn = db::open(&data_dir.join("dtchat.sqlite"))?;
            db::log(&conn, "khoi_dong", "App khởi động");
            let pinned = db::get_setting(&conn, "bar_pinned").as_deref() == Some("1");
            let accounts: Vec<String> = db::accounts(&conn)?
                .into_iter()
                .filter_map(|a| a["id"].as_str().map(str::to_string))
                .collect();
            app.manage(AppState {
                db: Mutex::new(conn),
                data_dir,
                files_dir,
                pending: Mutex::new(HashMap::new()),
                active_conv: Mutex::new(HashMap::new()),
                active_tab: Mutex::new(VIEWER.into()),
                notify_status: Mutex::new((None, None)),
                bar: Mutex::new(BarState { open: false, pinned }),
            });

            // Mot cua so: thanh tab o tren, vung noi dung o duoi.
            let builder = WindowBuilder::new(app, MAIN)
                .title("DT Chat")
                .inner_size(1280.0, 860.0)
                .min_inner_size(820.0, 520.0);
            // macOS: noi dung tran len ca thanh tieu de; thanh tab cua app lam thanh tieu de
            // (keo de di chuyen cua so), 3 nut do-vang-xanh nam o goc trai thanh tab.
            #[cfg(target_os = "macos")]
            let builder = builder.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true);
            let win = builder.build()?;
            let (top, w, h) = content_rect(app.handle(), &win);
            win.add_child(
                WebviewBuilder::new(VIEWER, WebviewUrl::App("index.html".into())),
                LogicalPosition::new(0.0, top),
                LogicalSize::new(w, h),
            )?;
            // Thanh tab them sau cung (nam tren cung) va trong suot, de khi mo ra no de len noi dung.
            win.add_child(
                WebviewBuilder::new(TABS, WebviewUrl::App("tabs.html".into())).transparent(true),
                LogicalPosition::new(0.0, 0.0),
                LogicalSize::new(w, top),
            )?;

            // Menu "Thanh tab": phim tat ⌘⇧B hien/an thanh tab (dung ca khi dang go trong Zalo),
            // va muc ghim. Them vao menu mac dinh (giu Sua, Cua so... de chep, dan van chay).
            {
                use tauri::menu::{Menu, MenuItemBuilder, SubmenuBuilder};
                let handle = app.handle();
                let menu = Menu::default(handle)?;
                let toggle = MenuItemBuilder::with_id("toggle_bar", "Hiện / ẩn thanh tab")
                    .accelerator("CmdOrCtrl+Shift+B")
                    .build(handle)?;
                let pin = MenuItemBuilder::with_id("pin_bar", "Ghim / bỏ ghim thanh tab").build(handle)?;
                let sub = SubmenuBuilder::new(handle, "Thanh tab").item(&toggle).item(&pin).build()?;
                menu.append(&sub)?;
                app.set_menu(menu)?;
                app.on_menu_event(|app, event| {
                    let b = *app.state::<AppState>().bar.lock().unwrap();
                    match event.id().as_ref() {
                        "toggle_bar" => {
                            if b.pinned {
                                let _ = set_bar_pinned(app.clone(), false);
                            }
                            // Thanh tab tu chay hieu ung mo/thu roi moi bao Rust doi co khung.
                            let _ = app.emit_to(TABS, "dtchat://bar-toggle", ());
                        }
                        "pin_bar" => {
                            let _ = set_bar_pinned(app.clone(), !b.pinned);
                        }
                        _ => {}
                    }
                });
            }

            // Nap san cac tai khoan da them (an), de van nhan tin va thong bao khi chua mo tab.
            for id in &accounts {
                if let Err(e) = ensure_account_webview(app.handle(), id) {
                    eprintln!("Không mở được tài khoản {id}: {e}");
                }
            }
            // Mo san tai khoan dau tien; chua co tai khoan thi mo tab Kho (co nut them tai khoan).
            let first = accounts.first().cloned().unwrap_or_else(|| VIEWER.into());
            if let Err(e) = show_tab(app.handle(), &first) {
                eprintln!("{e}");
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => layout(window),
            // Bam nut dong: chi an cua so (Zalo van chay ngam de nhan tin). Thoat han bang Cmd+Q.
            #[cfg(target_os = "macos")]
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            ingest_messages,
            ingest_raw,
            ingest_log,
            page_notify,
            test_notification,
            check_update,
            install_update,
            page_unread,
            list_accounts,
            switch_tab,
            set_bar_open,
            set_bar_pinned,
            get_bar_state,
            add_account,
            rename_account,
            remove_account,
            run_zalo_action,
            get_stats,
            list_conversations,
            list_messages,
            list_files,
            list_raw,
            list_logs,
            fetch_attachments,
            reveal_path
        ])
        .build(tauri::generate_context!())
        .expect("Không khởi động được DT Chat")
        .run(|app, event| {
            // macOS: bam bieu tuong tren Dock khi cua so dang an → hien lai.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { has_visible_windows: false, .. } = event {
                if let Some(w) = app.get_window(MAIN) {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app, event);
        });
}
