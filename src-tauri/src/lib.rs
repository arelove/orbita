mod export;
mod fallback;
mod history;
mod insights;
#[cfg(windows)]
mod ntfs;
mod scan;
mod sources;

mod safety;
mod view;
use serde::Serialize;
use sysinfo::Disks;

// ─── Структуры ────────────────────────────────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiskInfo {
    name: String,
    s_mount_point: String,
    total_space: u64,
    available_space: u64,
    is_removable: bool,
}

// ─── Команды Tauri ────────────────────────────────────────────────────────────

#[tauri::command]
async fn get_disks() -> Result<Vec<DiskInfo>, String> {
    scan::work(|| {
        let disks = Disks::new_with_refreshed_list();
        let vec: Vec<DiskInfo> = disks
            .list()
            .iter()
            // Фильтруем виртуальные точки монтирования (totalSpace == 0)
            .filter(|disk| disk.total_space() > 0)
            .map(|disk| DiskInfo {
                name: disk.name().to_str().unwrap_or("").to_string(),
                s_mount_point: disk.mount_point().display().to_string(),
                total_space: disk.total_space(),
                available_space: disk.available_space(),
                is_removable: disk.is_removable(),
            })
            .collect();
        Ok(vec)
    })
    .await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(scan::Scans::default())
        .manage(sources::SourceJob::default())
        .manage(insights::HashJob::default())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            // диски
            get_disks,
            sources::distros,
            sources::linux_usage,
            sources::docker_usage,
            sources::stop_source,
            // сканирование
            scan::start_scanning,
            scan::stop_scanning,
            view::inspect,
            insights::analyze,
            insights::stop_hash,
            view::reveal,
            view::trash_items,
            // история
            history::get_history,
            history::manage_history,
            history::open_snapshot,
            history::monitor,
            // экспорт
            export::export_scan,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
