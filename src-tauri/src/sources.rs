use crate::scan::{check, work, Cancel};
use serde::Serialize;
use std::{
    io::Read,
    process::{Command, Stdio},
    sync::{atomic::Ordering, Mutex},
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct SourceJob(Mutex<Option<(String, Cancel)>>);
impl SourceJob {
    fn start(&self, id: String) -> Result<Cancel, String> {
        let c = Cancel::default();
        if let Some((_, prev)) = self
            .0
            .lock()
            .map_err(|e| e.to_string())?
            .replace((id, c.clone()))
        {
            prev.store(true, Ordering::Relaxed)
        }
        Ok(c)
    }
}
#[tauri::command]
pub fn stop_source(state: tauri::State<SourceJob>, id: String) {
    if let Ok(s) = state.0.lock() {
        if let Some((job, c)) = &*s {
            if job == &id {
                c.store(true, Ordering::Relaxed)
            }
        }
    }
}
fn read(stream: impl Read, limit: u64) -> Result<Vec<u8>, String> {
    let mut buf = vec![];
    stream
        .take(limit + 1)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    if buf.len() as u64 > limit {
        return Err("Слишком большой ответ. Выберите меньшую папку".into());
    }
    Ok(buf)
}
pub fn execute(
    cmd: &mut Command,
    c: &Cancel,
    seconds: u64,
    limit: u64,
) -> Result<(Vec<u8>, String, bool), String> {
    check(c)?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{} — {e}", cmd.get_program().to_string_lossy()))?;
    let out = child.stdout.take().ok_or("Нет stdout")?;
    let err = child.stderr.take().ok_or("Нет stderr")?;
    let output = thread::spawn(move || read(out, limit));
    let errors = thread::spawn(move || read(err, 2 * 1024 * 1024));
    let start = Instant::now();
    let ok = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status.success();
        }
        if start.elapsed() > Duration::from_secs(seconds) || check(c).is_err() {
            let _ = child.kill();
            let _ = child.wait();
            check(c)?;
            return Err("Время ожидания истекло".into());
        }
        thread::sleep(Duration::from_millis(40));
    };
    let stdout = output.join().map_err(|_| "Ошибка чтения результата")??;
    let stderr = errors.join().map_err(|_| "Ошибка диагностики")??;
    Ok((stdout, decode(&stderr), ok))
}
fn decode(data: &[u8]) -> String {
    if data.starts_with(&[255, 254]) || data.get(1) == Some(&0) {
        String::from_utf16_lossy(
            &data
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect::<Vec<_>>(),
        )
        .trim_start_matches('\u{feff}')
        .to_owned()
    } else {
        String::from_utf8_lossy(data).into_owned()
    }
}
fn text(cmd: &mut Command, c: &Cancel, seconds: u64) -> Result<String, String> {
    let (out, err, ok) = execute(cmd, c, seconds, 16 * 1024 * 1024)?;
    let result = decode(&out).trim().to_owned();
    if ok {
        Ok(result)
    } else {
        Err(format!("{err} {result}")
            .trim()
            .chars()
            .take(2000)
            .collect())
    }
}

#[derive(Serialize)]
pub struct Distro {
    name: String,
    running: bool,
    version: u32,
    vhd: Option<u64>,
}
#[cfg(windows)]
fn details(name: &str) -> Option<(u32, Option<u64>)> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetCompressedFileSizeW;
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let root = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Lxss")
        .ok()?;
    for key in root.enum_keys().flatten() {
        let Ok(k) = root.open_subkey(key) else {
            continue;
        };
        if k.get_value::<String, _>("DistributionName").ok().as_deref() != Some(name) {
            continue;
        }
        let version = k.get_value("Version").unwrap_or(0);
        let base: String = k.get_value("BasePath").ok()?;
        let file: String = k
            .get_value("VhdFileName")
            .unwrap_or_else(|_| "ext4.vhdx".into());
        let path = std::path::Path::new(&base).join(file);
        let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut high = 0;
        // The UTF-16 path is terminated and both buffers live through this call.
        let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
        return Some((
            version,
            (low != u32::MAX).then_some((high as u64) << 32 | low as u64),
        ));
    }
    None
}
#[cfg(windows)]
fn wsl() -> Command {
    Command::new(
        std::path::PathBuf::from(
            std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()),
        )
        .join(r"System32\wsl.exe"),
    )
}
#[cfg(windows)]
fn list(c: &Cancel) -> Result<Vec<Distro>, String> {
    let names = text(wsl().args(["--list", "--quiet"]), c, 12)?;
    let running = text(wsl().args(["--list", "--running", "--quiet"]), c, 12)?;
    Ok(names
        .lines()
        .map(str::trim)
        .filter(|n| !n.is_empty() && !n.starts_with("docker-desktop"))
        .map(|name| {
            let (version, vhd) = details(name).unwrap_or_default();
            Distro {
                name: name.into(),
                version,
                vhd,
                running: running.lines().any(|s| s.trim() == name),
            }
        })
        .collect())
}
#[tauri::command]
pub async fn distros() -> Result<Vec<Distro>, String> {
    #[cfg(windows)]
    {
        work(|| list(&Cancel::default())).await
    }
    #[cfg(not(windows))]
    {
        Ok(vec![])
    }
}
#[derive(Serialize)]
pub struct Linux {
    rows: Vec<(String, u64)>,
    files: Vec<(String, u64)>,
    total: u64,
    errors: String,
}
#[cfg(any(windows, test))]
fn du(bytes: &[u8], path: &str, errors: String) -> Result<Linux, String> {
    let mut rows = vec![];
    let mut total = None;
    for entry in bytes.split(|&v| v == 0) {
        let Ok(record) = std::str::from_utf8(entry) else {
            continue;
        };
        let Some((size, p)) = record.split_once('\t') else {
            continue;
        };
        let Ok(n) = size.parse::<u64>() else { continue };
        if p == path {
            total = Some(n)
        } else if p.starts_with('/') {
            rows.push((p.to_owned(), n))
        }
    }
    rows.sort_unstable_by_key(|r| std::cmp::Reverse(r.1));
    let total = total.ok_or_else(|| format!("Не удалось прочитать папку. {errors}"))?;
    Ok(Linux {
        rows,
        files: vec![],
        total,
        errors,
    })
}
#[tauri::command]
pub async fn linux_usage(
    state: tauri::State<'_, SourceJob>,
    id: String,
    name: String,
    path: String,
    start: bool,
) -> Result<Linux, String> {
    #[cfg(windows)]
    {
        let c = state.start(id)?;
        work(move || linux_report(c, name, path, start)).await
    }
    #[cfg(not(windows))]
    {
        let _ = (state, id, name, path, start);
        Err("WSL доступна в Windows".into())
    }
}

#[cfg(windows)]
fn linux_report(c: Cancel, name: String, path: String, start: bool) -> Result<Linux, String> {
    let distro = list(&c)?
        .into_iter()
        .find(|d| d.name == name)
        .ok_or("Дистрибутив недоступен")?;
    if !distro.running && !start {
        return Err("Дистрибутив остановлен. Обновите список и подтвердите запуск".into());
    }
    if !path.starts_with('/')
        || path.contains("//")
        || path.split('/').any(|p| p == ".." || p == ".")
        || ["/mnt", "/proc", "/sys", "/dev", "/run"]
            .iter()
            .any(|p| std::path::Path::new(&path).starts_with(p))
    {
        return Err("Недоступная точка монтирования".into());
    }
    let (out, err, ok) = execute(
        wsl().args([
            "--distribution",
            &name,
            "--cd",
            "/",
            "--exec",
            "/usr/bin/du",
            "-x",
            "-B1",
            "--max-depth=1",
            "--null",
            "--exclude=/mnt",
            "--exclude=/proc",
            "--exclude=/sys",
            "--exclude=/dev",
            "--exclude=/run",
            "--",
            &path,
        ]),
        &c,
        180,
        16 * 1024 * 1024,
    )?;
    if !ok && !out.contains(&0) {
        return Err(format!("{} {}", err, decode(&out)));
    }
    let mut usage = du(&out, &path, err.chars().take(5000).collect())?;
    check(&c)?;
    // Obtain only immediate files. Their sizes are already in du's total.
    let files = execute(
        wsl().args([
            "--distribution",
            &name,
            "--cd",
            "/",
            "--exec",
            "/usr/bin/find",
            &path,
            "-maxdepth",
            "1",
            "-type",
            "f",
            "-printf",
            r"%s\t%f\0",
        ]),
        &c,
        45,
        16 * 1024 * 1024,
    );
    check(&c)?;
    match files {
        Ok((bytes, _, true)) => {
            usage.files = bytes
                .split(|&v| v == 0)
                .filter_map(|row| {
                    let (size, name) = std::str::from_utf8(row).ok()?.split_once('\t')?;
                    Some((name.to_owned(), size.parse().ok()?))
                })
                .collect();
            usage.files.sort_unstable_by_key(|r| std::cmp::Reverse(r.1));
        }
        _ => usage
            .errors
            .push_str("\nСписок файлов недоступен. Их объём включён в размер папки."),
    }
    Ok(usage)
}
#[derive(Serialize)]
pub struct Docker {
    context: String,
    output: String,
}
#[tauri::command]
pub async fn docker_usage(
    state: tauri::State<'_, SourceJob>,
    id: String,
    verbose: bool,
) -> Result<Docker, String> {
    let c = state.start(id)?;
    work(move || docker_report(c, verbose)).await
}
fn docker_report(c: Cancel, verbose: bool) -> Result<Docker, String> {
    let context = text(Command::new("docker").args(["context", "show"]), &c, 10)?;
    let host = text(
        Command::new("docker").args([
            "context",
            "inspect",
            &context,
            "--format",
            "{{.Endpoints.docker.Host}}",
        ]),
        &c,
        10,
    )?;
    if !(host.starts_with("unix:///") || host.starts_with("npipe:////./pipe/")) {
        return Err("Выбран удалённый контекст Docker. Переключитесь на локальный".into());
    }
    let mut cmd = Command::new("docker");
    cmd.env_remove("DOCKER_CONTEXT")
        .env_remove("DOCKER_HOST")
        .args(["--host", &host, "system", "df"]);
    if verbose {
        cmd.arg("--verbose");
    } else {
        cmd.args(["--format", "{{json .}}"]);
    }
    let output = text(&mut cmd, &c, 90)
        .map_err(|e| format!("Docker недоступен. Проверьте запуск движка и права доступа.\n{e}"))?;
    Ok(Docker { context, output })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(windows)]
    #[ignore = "requires WSL"]
    fn list_installed_distros() {
        let before = list(&Cancel::default()).unwrap();
        for d in before {
            println!(
                "{} · WSL {} · running={} · VHD detected={}",
                d.name,
                d.version,
                d.running,
                d.vhd.is_some()
            );
        }
    }
    #[test]
    #[cfg(windows)]
    #[ignore = "requires Ubuntu on WSL"]
    fn live_linux() {
        for path in ["/", "/etc"] {
            let report =
                linux_report(Cancel::default(), "Ubuntu".into(), path.into(), true).unwrap();
            println!(
                "Ubuntu {path} total={} folders={} files={} partial={}",
                report.total,
                report.rows.len(),
                report.files.len(),
                !report.errors.is_empty()
            );
            assert!(report.total > 0 && !report.rows.is_empty());
            if path == "/etc" {
                assert!(!report.files.is_empty());
            }
        }
    }
    #[test]
    #[ignore = "requires local Docker"]
    fn live_docker() {
        let summary = docker_report(Cancel::default(), false).unwrap();
        let mut count = 0;
        for row in summary.output.lines() {
            let row: serde_json::Value = serde_json::from_str(row).unwrap();
            assert!(row["Type"].is_string() && row["Size"].is_string());
            println!("{} {}", row["Type"], row["Size"]);
            count += 1;
        }
        assert!(count >= 4);
        let details = docker_report(Cancel::default(), true).unwrap();
        assert_eq!(summary.context, details.context);
        assert!(details.output.contains("Images space usage"));
        println!("Docker details: {} lines", details.output.lines().count());
    }
    #[test]
    fn parses_wsl() {
        assert_eq!(decode(&[85, 0, 98, 0]), "Ub");
        let r = du(b"3\t/home\0\x31\t/var\0\x36\t/\0", "/", "private".into()).unwrap();
        assert_eq!((r.total, r.rows.len()), (6, 2));
        assert_eq!(r.errors, "private");
    }
}
