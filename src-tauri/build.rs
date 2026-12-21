// Khai bao cac lenh cua app de Tauri tao quyen (permission) rieng cho tung lenh.
// Nho vay trang Zalo Web chi duoc goi 3 lenh "ingest_*" (ghi vao kho),
// con cac lenh doc kho chi danh cho cua so xem cua app.
fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "ingest_messages",
            "ingest_raw",
            "ingest_log",
            "page_notify",
            "test_notification",
            "check_update",
            "install_update",
            "page_unread",
            "list_accounts",
            "switch_tab",
            "set_bar_open",
            "set_bar_pinned",
            "get_bar_state",
            "add_account",
            "rename_account",
            "remove_account",
            "run_zalo_action",
            "get_stats",
            "list_conversations",
            "list_messages",
            "list_files",
            "list_raw",
            "list_logs",
            "fetch_attachments",
            "reveal_path",
        ]),
    ))
    .expect("tauri-build that bai");
}
