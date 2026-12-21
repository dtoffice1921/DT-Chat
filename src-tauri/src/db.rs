//! Kho SQLite cuc bo cua app: hoi thoai, tin nhan, tep dinh kem, ban ghi tho (IndexedDB), nhat ky.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch(
        r#"
        PRAGMA journal_mode = WAL;
        PRAGMA foreign_keys = ON;
        CREATE TABLE IF NOT EXISTS accounts (
            id          TEXT PRIMARY KEY,
            name        TEXT NOT NULL,
            service     TEXT NOT NULL DEFAULT 'zalo',
            url         TEXT,
            created_at  INTEGER NOT NULL,
            last_open   INTEGER,
            unread      INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS conversations (
            id          TEXT PRIMARY KEY,
            account_id  TEXT,
            title       TEXT,
            first_seen  INTEGER NOT NULL,
            last_seen   INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS messages (
            id          TEXT PRIMARY KEY,
            conv_id     TEXT NOT NULL,
            sender      TEXT,
            direction   TEXT,
            date_text   TEXT,
            time_text   TEXT,
            text        TEXT,
            kind        TEXT,
            dom_order   INTEGER,
            captured_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_messages_conv ON messages(conv_id, dom_order);
        CREATE TABLE IF NOT EXISTS attachments (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            msg_id      TEXT NOT NULL,
            conv_id     TEXT,
            kind        TEXT,
            url         TEXT,
            name        TEXT,
            local_path  TEXT,
            status      TEXT NOT NULL DEFAULT 'chua_tai',
            error       TEXT,
            size        INTEGER,
            captured_at INTEGER NOT NULL,
            UNIQUE (msg_id, url)
        );
        CREATE TABLE IF NOT EXISTS downloads (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            url         TEXT NOT NULL,
            conv_id     TEXT,
            conv_title  TEXT,
            file_name   TEXT,
            local_path  TEXT,
            status      TEXT NOT NULL,
            size        INTEGER,
            started_at  INTEGER NOT NULL,
            finished_at INTEGER
        );
        CREATE TABLE IF NOT EXISTS raw_records (
            source      TEXT NOT NULL,
            store       TEXT NOT NULL,
            rkey        TEXT NOT NULL,
            json        TEXT NOT NULL,
            captured_at INTEGER NOT NULL,
            PRIMARY KEY (source, store, rkey)
        );
        CREATE TABLE IF NOT EXISTS settings (
            key     TEXT PRIMARY KEY,
            value   TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS logs (
            id      INTEGER PRIMARY KEY AUTOINCREMENT,
            at      INTEGER NOT NULL,
            kind    TEXT NOT NULL,
            detail  TEXT NOT NULL
        );
        "#,
    )?;
    // Kho tao tu ban cu chua co cot nay: them vao (loi "da co cot" thi bo qua).
    let _ = conn.execute("ALTER TABLE accounts ADD COLUMN service TEXT NOT NULL DEFAULT 'zalo'", []);
    let _ = conn.execute("ALTER TABLE accounts ADD COLUMN url TEXT", []);
    let _ = conn.execute("ALTER TABLE conversations ADD COLUMN account_id TEXT", []);
    Ok(conn)
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

// ---------- Du lieu nhan tu trang Zalo Web ----------

#[derive(Debug, Deserialize, Clone)]
pub struct ConvRef {
    pub id: String,
    pub title: Option<String>,
    #[serde(default)]
    pub account: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct IncomingAttachment {
    pub kind: Option<String>,
    pub url: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct IncomingMessage {
    pub id: String,
    pub conv_id: String,
    pub sender: Option<String>,
    pub direction: Option<String>,
    pub date_text: Option<String>,
    pub time_text: Option<String>,
    pub text: Option<String>,
    pub kind: Option<String>,
    pub dom_order: Option<i64>,
    #[serde(default)]
    pub attachments: Vec<IncomingAttachment>,
}

#[derive(Debug, Deserialize)]
pub struct MessageBatch {
    pub active_conv: Option<ConvRef>,
    #[serde(default)]
    pub messages: Vec<IncomingMessage>,
}

#[derive(Debug, Deserialize)]
pub struct RawRecord {
    pub key: String,
    pub json: String,
}

#[derive(Debug, Deserialize)]
pub struct RawBatch {
    pub source: String,
    pub store: String,
    #[serde(default)]
    pub records: Vec<RawRecord>,
}

fn clip(s: Option<String>, max: usize) -> Option<String> {
    s.map(|v| {
        if v.chars().count() > max {
            v.chars().take(max).collect()
        } else {
            v
        }
    })
}

pub fn upsert_conv(conn: &Connection, c: &ConvRef) -> rusqlite::Result<()> {
    let now = now_ms();
    conn.execute(
        "INSERT INTO conversations (id, account_id, title, first_seen, last_seen) VALUES (?1, ?4, ?2, ?3, ?3)
         ON CONFLICT(id) DO UPDATE SET last_seen = ?3, title = COALESCE(?2, title), account_id = COALESCE(?4, account_id)",
        params![c.id, c.title, now, c.account],
    )?;
    Ok(())
}

/// Ghi mot lo tin nhan. Tra ve so tin MOI (chua co trong kho).
pub fn insert_messages(conn: &mut Connection, batch: MessageBatch) -> rusqlite::Result<usize> {
    let tx = conn.transaction()?;
    let now = now_ms();
    if let Some(c) = &batch.active_conv {
        upsert_conv(&tx, c)?;
    }
    let mut new_count = 0usize;
    for m in batch.messages {
        if m.id.is_empty() || m.conv_id.is_empty() {
            continue;
        }
        tx.execute(
            "INSERT INTO conversations (id, title, first_seen, last_seen) VALUES (?1, NULL, ?2, ?2)
             ON CONFLICT(id) DO UPDATE SET last_seen = ?2",
            params![m.conv_id, now],
        )?;
        let existed: bool = tx
            .query_row("SELECT 1 FROM messages WHERE id = ?1", [&m.id], |_| Ok(true))
            .optional()?
            .unwrap_or(false);
        let text = clip(m.text, 50_000);
        if existed {
            // Giu ban day du hon neu lan sau doc duoc nhieu chu hon.
            tx.execute(
                "UPDATE messages SET text = ?2 WHERE id = ?1 AND length(COALESCE(text,'')) < length(COALESCE(?2,''))",
                params![m.id, text],
            )?;
        } else {
            tx.execute(
                "INSERT INTO messages (id, conv_id, sender, direction, date_text, time_text, text, kind, dom_order, captured_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    m.id,
                    m.conv_id,
                    clip(m.sender, 300),
                    m.direction,
                    clip(m.date_text, 100),
                    clip(m.time_text, 100),
                    text,
                    m.kind,
                    m.dom_order,
                    now
                ],
            )?;
            new_count += 1;
        }
        for a in m.attachments {
            let url = a.url.filter(|u| u.starts_with("http://") || u.starts_with("https://"));
            if url.is_none() && a.name.is_none() {
                continue;
            }
            tx.execute(
                "INSERT OR IGNORE INTO attachments (msg_id, conv_id, kind, url, name, captured_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![m.id, m.conv_id, a.kind, url, clip(a.name, 500), now],
            )?;
        }
    }
    tx.commit()?;
    Ok(new_count)
}

pub fn insert_raw(conn: &mut Connection, batch: RawBatch) -> rusqlite::Result<usize> {
    let tx = conn.transaction()?;
    let now = now_ms();
    let mut n = 0;
    for r in batch.records {
        tx.execute(
            "INSERT OR REPLACE INTO raw_records (source, store, rkey, json, captured_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![batch.source, batch.store, r.key, r.json, now],
        )?;
        n += 1;
    }
    tx.commit()?;
    Ok(n)
}

pub fn log(conn: &Connection, kind: &str, detail: &str) {
    let detail: String = detail.chars().take(200_000).collect();
    let _ = conn.execute(
        "INSERT INTO logs (at, kind, detail) VALUES (?1, ?2, ?3)",
        params![now_ms(), kind, detail],
    );
}

pub fn download_started(conn: &Connection, url: &str, conv: Option<&ConvRef>, name: &str, path: &str) -> i64 {
    let _ = conn.execute(
        "INSERT INTO downloads (url, conv_id, conv_title, file_name, local_path, status, started_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'dang_tai', ?6)",
        params![
            url,
            conv.map(|c| c.id.clone()),
            conv.and_then(|c| c.title.clone()),
            name,
            path,
            now_ms()
        ],
    );
    conn.last_insert_rowid()
}

pub fn download_finished(conn: &Connection, id: i64, ok: bool, size: Option<i64>) {
    let _ = conn.execute(
        "UPDATE downloads SET status = ?2, size = ?3, finished_at = ?4 WHERE id = ?1",
        params![id, if ok { "xong" } else { "loi" }, size, now_ms()],
    );
}

// ---------- Cai dat nho ----------

pub fn get_setting(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional().ok().flatten()
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) {
    let _ = conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
        params![key, value],
    );
}

// ---------- Tai khoan Zalo ----------

pub fn add_account(conn: &Connection, id: &str, name: &str, service: &str, url: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO accounts (id, name, service, url, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, name, service, url, now_ms()],
    )?;
    Ok(())
}

/// (ten, dich vu, dia chi trang) cua mot tai khoan.
pub fn account(conn: &Connection, id: &str) -> Option<(String, String, Option<String>)> {
    conn.query_row("SELECT name, service, url FROM accounts WHERE id = ?1", [id], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })
    .optional()
    .ok()
    .flatten()
}

pub fn rename_account(conn: &Connection, id: &str, name: &str) -> rusqlite::Result<()> {
    conn.execute("UPDATE accounts SET name = ?2 WHERE id = ?1", params![id, name])?;
    Ok(())
}

pub fn remove_account(conn: &Connection, id: &str) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM accounts WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn account_name(conn: &Connection, id: &str) -> Option<String> {
    conn.query_row("SELECT name FROM accounts WHERE id = ?1", [id], |r| r.get(0)).optional().ok().flatten()
}

pub fn touch_account(conn: &Connection, id: &str) {
    let _ = conn.execute("UPDATE accounts SET last_open = ?2 WHERE id = ?1", params![id, now_ms()]);
}

/// Ghi so tin chua doc cua mot tai khoan; tra ve tong so tin chua doc moi tai khoan.
pub fn set_unread(conn: &Connection, id: &str, n: i64) -> i64 {
    let _ = conn.execute("UPDATE accounts SET unread = ?2 WHERE id = ?1", params![id, n.max(0)]);
    count(conn, "SELECT COALESCE(SUM(unread), 0) FROM accounts")
}

pub fn accounts(conn: &Connection) -> rusqlite::Result<Vec<Value>> {
    let mut st = conn.prepare(
        "SELECT a.id, a.name, a.created_at, a.last_open, a.unread, a.service, a.url,
                (SELECT COUNT(*) FROM messages m JOIN conversations c ON c.id = m.conv_id WHERE c.account_id = a.id)
         FROM accounts a ORDER BY a.created_at",
    )?;
    let rows = st.query_map([], |r| {
        Ok(json!({
            "id": r.get::<_, String>(0)?,
            "name": r.get::<_, String>(1)?,
            "created_at": r.get::<_, i64>(2)?,
            "last_open": r.get::<_, Option<i64>>(3)?,
            "unread": r.get::<_, i64>(4)?,
            "service": r.get::<_, String>(5)?,
            "url": r.get::<_, Option<String>>(6)?,
            "messages": r.get::<_, i64>(7)?,
        }))
    })?;
    rows.collect()
}

// ---------- Doc kho cho cua so xem ----------

#[derive(Serialize)]
pub struct Stats {
    pub conversations: i64,
    pub messages: i64,
    pub attachments: i64,
    pub attachments_saved: i64,
    pub downloads: i64,
    pub raw_records: i64,
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0)
}

pub fn stats(conn: &Connection) -> Stats {
    Stats {
        conversations: count(conn, "SELECT COUNT(*) FROM conversations"),
        messages: count(conn, "SELECT COUNT(*) FROM messages"),
        attachments: count(conn, "SELECT COUNT(*) FROM attachments"),
        attachments_saved: count(conn, "SELECT COUNT(*) FROM attachments WHERE status = 'xong'"),
        downloads: count(conn, "SELECT COUNT(*) FROM downloads WHERE status = 'xong'"),
        raw_records: count(conn, "SELECT COUNT(*) FROM raw_records"),
    }
}

pub fn conversations(conn: &Connection) -> rusqlite::Result<Vec<Value>> {
    let mut st = conn.prepare(
        "SELECT c.id, c.title, c.last_seen, (SELECT COUNT(*) FROM messages m WHERE m.conv_id = c.id) AS n, a.name
         FROM conversations c LEFT JOIN accounts a ON a.id = c.account_id ORDER BY c.last_seen DESC",
    )?;
    let rows = st.query_map([], |r| {
        Ok(json!({
            "id": r.get::<_, String>(0)?,
            "title": r.get::<_, Option<String>>(1)?,
            "last_seen": r.get::<_, i64>(2)?,
            "count": r.get::<_, i64>(3)?,
            "account": r.get::<_, Option<String>>(4)?,
        }))
    })?;
    rows.collect()
}

pub fn messages(conn: &Connection, conv_id: &str, limit: i64, offset: i64) -> rusqlite::Result<Vec<Value>> {
    let mut st = conn.prepare(
        "SELECT id, sender, direction, date_text, time_text, text, kind, captured_at
         FROM messages WHERE conv_id = ?1
         ORDER BY dom_order IS NULL, dom_order, captured_at LIMIT ?2 OFFSET ?3",
    )?;
    let mut att = conn.prepare(
        "SELECT kind, url, name, local_path, status FROM attachments WHERE msg_id = ?1 ORDER BY id",
    )?;
    let ids: Vec<Value> = st
        .query_map(params![conv_id, limit, offset], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "sender": r.get::<_, Option<String>>(1)?,
                "direction": r.get::<_, Option<String>>(2)?,
                "date_text": r.get::<_, Option<String>>(3)?,
                "time_text": r.get::<_, Option<String>>(4)?,
                "text": r.get::<_, Option<String>>(5)?,
                "kind": r.get::<_, Option<String>>(6)?,
                "captured_at": r.get::<_, i64>(7)?,
            }))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::with_capacity(ids.len());
    for mut m in ids {
        let id = m["id"].as_str().unwrap_or_default().to_string();
        let a: Vec<Value> = att
            .query_map([&id], |r| {
                Ok(json!({
                    "kind": r.get::<_, Option<String>>(0)?,
                    "url": r.get::<_, Option<String>>(1)?,
                    "name": r.get::<_, Option<String>>(2)?,
                    "local_path": r.get::<_, Option<String>>(3)?,
                    "status": r.get::<_, String>(4)?,
                }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        m["attachments"] = Value::Array(a);
        out.push(m);
    }
    Ok(out)
}

pub fn files(conn: &Connection) -> rusqlite::Result<Value> {
    let mut d = conn.prepare(
        "SELECT url, conv_title, file_name, local_path, status, size, started_at FROM downloads ORDER BY id DESC LIMIT 1000",
    )?;
    let downloads: Vec<Value> = d
        .query_map([], |r| {
            Ok(json!({
                "url": r.get::<_, String>(0)?,
                "conv_title": r.get::<_, Option<String>>(1)?,
                "file_name": r.get::<_, Option<String>>(2)?,
                "local_path": r.get::<_, Option<String>>(3)?,
                "status": r.get::<_, String>(4)?,
                "size": r.get::<_, Option<i64>>(5)?,
                "at": r.get::<_, i64>(6)?,
            }))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut a = conn.prepare(
        "SELECT a.kind, a.url, a.name, a.local_path, a.status, a.error, a.size, c.title
         FROM attachments a LEFT JOIN conversations c ON c.id = a.conv_id ORDER BY a.id DESC LIMIT 2000",
    )?;
    let attachments: Vec<Value> = a
        .query_map([], |r| {
            Ok(json!({
                "kind": r.get::<_, Option<String>>(0)?,
                "url": r.get::<_, Option<String>>(1)?,
                "name": r.get::<_, Option<String>>(2)?,
                "local_path": r.get::<_, Option<String>>(3)?,
                "status": r.get::<_, String>(4)?,
                "error": r.get::<_, Option<String>>(5)?,
                "size": r.get::<_, Option<i64>>(6)?,
                "conv_title": r.get::<_, Option<String>>(7)?,
            }))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({ "downloads": downloads, "attachments": attachments }))
}

pub fn raw_summary(conn: &Connection) -> rusqlite::Result<Vec<Value>> {
    let mut st = conn.prepare(
        "SELECT source, store, COUNT(*), MAX(captured_at),
                (SELECT json FROM raw_records r2 WHERE r2.source = r.source AND r2.store = r.store LIMIT 1)
         FROM raw_records r GROUP BY source, store ORDER BY source, store",
    )?;
    let rows = st.query_map([], |r| {
        let sample: String = r.get(4)?;
        let sample: String = sample.chars().take(3000).collect();
        Ok(json!({
            "source": r.get::<_, String>(0)?,
            "store": r.get::<_, String>(1)?,
            "count": r.get::<_, i64>(2)?,
            "at": r.get::<_, i64>(3)?,
            "sample": sample,
        }))
    })?;
    rows.collect()
}

pub fn logs(conn: &Connection, limit: i64) -> rusqlite::Result<Vec<Value>> {
    let mut st = conn.prepare("SELECT at, kind, detail FROM logs ORDER BY id DESC LIMIT ?1")?;
    let rows = st.query_map([limit], |r| {
        Ok(json!({
            "at": r.get::<_, i64>(0)?,
            "kind": r.get::<_, String>(1)?,
            "detail": r.get::<_, String>(2)?,
        }))
    })?;
    rows.collect()
}

/// Cac tep dinh kem co dia chi http(s) nhung chua tai.
pub fn pending_attachments(conn: &Connection, limit: i64) -> rusqlite::Result<Vec<(i64, String, Option<String>, Option<String>)>> {
    let mut st = conn.prepare(
        "SELECT id, url, name, kind FROM attachments
         WHERE url IS NOT NULL AND status IN ('chua_tai', 'loi') ORDER BY id LIMIT ?1",
    )?;
    let rows = st.query_map([limit], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    rows.collect()
}

pub fn attachment_done(conn: &Connection, id: i64, path: Option<&str>, size: Option<i64>, err: Option<&str>) {
    let status = if err.is_none() { "xong" } else { "loi" };
    let _ = conn.execute(
        "UPDATE attachments SET status = ?2, local_path = ?3, size = ?4, error = ?5 WHERE id = ?1",
        params![id, status, path, size, err],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghi_va_doc_tin_nhan() {
        let dir = std::env::temp_dir().join(format!("dtchat-test-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut conn = open(&dir.join("t.sqlite")).unwrap();
        add_account(&conn, "acc1", "Zalo chính", "zalo", "https://chat.zalo.me/").unwrap();
        assert_eq!(account(&conn, "acc1").unwrap().1, "zalo");
        set_setting(&conn, "bar_pinned", "1");
        set_setting(&conn, "bar_pinned", "0");
        assert_eq!(get_setting(&conn, "bar_pinned").as_deref(), Some("0"));
        assert_eq!(set_unread(&conn, "acc1", 3), 3);
        let batch: MessageBatch = serde_json::from_value(json!({
            "active_conv": {"id": "zw:1", "title": "Nhóm Lý", "account": "acc1"},
            "messages": [
                {"id": "zw:1:a", "conv_id": "zw:1", "sender": "An", "text": "Chào", "dom_order": 2, "attachments": []},
                {"id": "zw:1:b", "conv_id": "zw:1", "sender": "Tôi", "direction": "di", "text": "Bài tập", "dom_order": 3,
                 "attachments": [{"kind": "tep", "url": "https://f.zdn.vn/a.pdf", "name": "a.pdf"}, {"kind": "anh", "url": "blob:x"}]}
            ]
        }))
        .unwrap();
        assert_eq!(insert_messages(&mut conn, batch).unwrap(), 2);
        // Lan hai: khong tinh la tin moi.
        let again: MessageBatch = serde_json::from_value(json!({"messages": [
            {"id": "zw:1:a", "conv_id": "zw:1", "text": "Chào thầy"}
        ]}))
        .unwrap();
        assert_eq!(insert_messages(&mut conn, again).unwrap(), 0);
        let s = stats(&conn);
        assert_eq!((s.conversations, s.messages, s.attachments), (1, 2, 1));
        let m = messages(&conn, "zw:1", 10, 0).unwrap();
        assert_eq!(m[0]["text"], "Chào thầy");
        assert_eq!(m[1]["attachments"][0]["name"], "a.pdf");
        assert_eq!(pending_attachments(&conn, 10).unwrap().len(), 1);
        assert_eq!(accounts(&conn).unwrap()[0]["messages"], 2);
        assert_eq!(conversations(&conn).unwrap()[0]["account"], "Zalo chính");
        let raw: RawBatch = serde_json::from_value(json!({"source": "idb:x", "store": "msg", "records": [{"key": "1", "json": "{}"}]})).unwrap();
        assert_eq!(insert_raw(&mut conn, raw).unwrap(), 1);
        assert_eq!(raw_summary(&conn).unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
