use crate::{safety, scan::*, view::Item};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
    sync::{atomic::Ordering, Mutex},
};

#[derive(Serialize)]
pub struct Finding {
    item: Item,
    category: String,
    risk: u8,
    why: String,
    project: String,
}
#[derive(Serialize, Default)]
pub struct Report {
    rows: Vec<Finding>,
    total: usize,
    bytes: u64,
    errors: Vec<String>,
}
type Rule = (&'static str, u8, &'static str, bool);
fn classify(n: &Node, parent: &str) -> Option<Rule> {
    let name = n.name.to_lowercase();
    let rule = if n.dir {
        match name.as_str(){
    "target"=>("Rust · сборки",1,"Проверьте Cargo.toml и собственные файлы. Сборку придётся повторить.",true),
    "node_modules"=>("Node.js · зависимости",1,"Проверьте lock-файл и локальные изменения перед переустановкой пакетов.",true),
    "__pycache__"=>("Python · байткод",0,"Интерпретатор создаст байткод заново.",true),
    ".venv"|"venv"=>("Python · окружение",1,"Для восстановления нужен список зависимостей.",true),
    ".gradle"|".m2"|".nuget"|".cargo"=>("Хранилище разработчика",2,"Может содержать конфигурацию, токены и локальные пакеты. Проверьте вложенные кэши.",true),
    "npm-cache"|"_cacache"|"pnpm-store"|".pnpm-store"|".yarn"| "pip" if name!="pip" || parent=="local" || parent==".cache"=>("Кэш пакетов",1,"Проверьте через менеджер пакетов. Кэш может быть общим для нескольких проектов.",true),
    "dist"|".next"|".svelte-kit"|"build"=>("Сборки проектов",1,"Проверьте наличие исходников и возможность повторной сборки.",true),
    "temp"|"tmp"|"crashdumps"|"$recycle.bin"=>("Временные и удалённые файлы",2,"Используйте средства очистки системы. Здесь могут быть открытые или восстанавливаемые файлы.",false),
    "shadercache"|"dxcache"|"glcache"|"d3dscache"|"gpucache"=>("Кэш графики",0,"Закройте игры и приложения. Кэш создастся при следующем запуске.",false),
    "downloads"|"загрузки"=>("Загрузки",1,"Проверьте старые установщики и архивы. Здесь могут быть единственные копии.",false),
    _=>return None}
    } else {
        match name.rsplit('.').next()? {
            "vhd" | "vhdx" | "vdi" | "vmdk" | "qcow2" => (
                "Виртуальные диски",
                2,
                "Проверьте содержимое через WSL, Docker или менеджер виртуальных машин.",
                false,
            ),
            "dmp" | "mdmp" => (
                "Дампы ошибок",
                1,
                "Могут понадобиться для диагностики сбоев.",
                false,
            ),
            "iso" | "zip" | "7z" | "rar" | "tar" | "gz" | "msi" | "exe"
                if n.size >= 100 * 1024 * 1024 =>
            {
                (
                    "Архивы и образы",
                    1,
                    "Проверьте назначение файла и наличие другой копии.",
                    false,
                )
            }
            _ if n.size >= 1024 * 1024 * 1024 => (
                "Крупные файлы",
                1,
                "Размер сам по себе не означает, что файл больше не нужен.",
                false,
            ),
            _ => return None,
        }
    };
    Some(rule)
}
fn recommendations(index: &Index, dev: bool) -> Vec<Finding> {
    let mut covered = vec![false; index.nodes.len()];
    let mut found = vec![];
    for (id, n) in index.nodes.iter().enumerate().skip(1) {
        covered[id] = covered[n.parent];
        if covered[id] || n.size == 0 {
            continue;
        }
        let parent = &index.nodes[n.parent];
        let Some((category, risk, why, is_dev)) = classify(n, &parent.name.to_lowercase()) else {
            continue;
        };
        if dev && !is_dev {
            continue;
        }
        if n.name.eq_ignore_ascii_case("target")
            && !parent
                .children
                .iter()
                .any(|&i| index.nodes[i].name.eq_ignore_ascii_case("Cargo.toml"))
        {
            continue;
        }
        covered[id] = true;
        let mut item = index.item(id);
        let risk = if item.locked && !index.readonly {
            2
        } else {
            risk
        };
        item.locked |= risk == 2;
        found.push(Finding {
            item,
            category: category.into(),
            risk,
            why: why.into(),
            project: if is_dev {
                index.path(n.parent).display().to_string()
            } else {
                String::new()
            },
        })
    }
    found.sort_unstable_by_key(|r| std::cmp::Reverse(r.item.size));
    found
}

#[derive(Default)]
pub struct HashJob(Mutex<Option<(String, Cancel)>>);
#[tauri::command]
pub fn stop_hash(state: tauri::State<HashJob>, run: String) {
    if let Ok(guard) = state.0.lock() {
        if let Some((id, c)) = &*guard {
            if id == &run {
                c.store(true, Ordering::Relaxed)
            }
        }
    }
}

pub(crate) fn identify(f: &File) -> Result<(u64, u64), String> {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        };
        // The File owns the handle for the duration of this synchronous call.
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { GetFileInformationByHandle(f.as_raw_handle() as _, &mut info) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok((
            info.dwVolumeSerialNumber as u64,
            (info.nFileIndexHigh as u64) << 32 | info.nFileIndexLow as u64,
        ))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = f.metadata().map_err(|e| e.to_string())?;
        Ok((m.dev(), m.ino()))
    }
}

fn hash(
    path: &Path,
    n: &Node,
    sample: bool,
    cancel: &Cancel,
) -> Result<([u8; 32], (u64, u64)), String> {
    let m = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if safety::link(&m) || !m.is_file() || m.len() != n.size || modified(&m) != n.stamp {
        return Err("Файл изменился".into());
    }
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let key = identify(&file)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 65536];
    if sample && n.size > 8192 {
        for offset in [0, n.size - 4096] {
            file.seek(SeekFrom::Start(offset))
                .map_err(|e| e.to_string())?;
            file.read_exact(&mut buffer[..4096])
                .map_err(|e| e.to_string())?;
            hash.update(&buffer[..4096]);
        }
    } else {
        loop {
            check(cancel)?;
            let len = file.read(&mut buffer).map_err(|e| e.to_string())?;
            if len == 0 {
                break;
            }
            hash.update(&buffer[..len])
        }
    }
    let end = file.metadata().map_err(|e| e.to_string())?;
    if modified(&end) != n.stamp || end.len() != n.size {
        return Err("Файл изменился".into());
    }
    Ok((hash.finalize().into(), key))
}
fn duplicates(
    index: &Index,
    min: u64,
    cancel: &Cancel,
    report: &mut Report,
) -> Result<Vec<Finding>, String> {
    let mut sizes: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, n) in index.nodes.iter().enumerate().skip(1) {
        if !n.dir && n.size >= min.max(1) {
            sizes.entry(n.size).or_default().push(i)
        }
    }
    let mut groups: Vec<_> = sizes.into_values().filter(|v| v.len() > 1).collect();
    for sample in [true, false] {
        let mut next = Vec::new();
        for group in groups {
            let mut keys = HashSet::new();
            let mut matching: HashMap<[u8; 32], Vec<usize>> = HashMap::new();
            for id in group {
                check(cancel)?;
                let p = index.path(id);
                match hash(&p, &index.nodes[id], sample, cancel) {
                    Ok((digest, key)) => {
                        if keys.insert(key) {
                            matching.entry(digest).or_default().push(id)
                        }
                    }
                    Err(e) => {
                        if report.errors.len() < 50 {
                            report.errors.push(format!("{} — {e}", p.display()))
                        }
                    }
                }
            }
            next.extend(matching.into_values().filter(|v| v.len() > 1));
        }
        groups = next
    }
    check(cancel)?;
    groups.sort_by_key(|g| (std::cmp::Reverse(index.nodes[g[0]].size), g[0]));
    let mut rows = vec![];
    for (group, ids) in groups.into_iter().enumerate() {
        report.bytes += index.nodes[ids[0]].size * (ids.len() as u64 - 1);
        for id in ids {
            rows.push(Finding {
                item: index.item(id),
                category: format!("Совпадение №{}", group + 1),
                risk: 1,
                why: "Совпадают размер и SHA-256. Сохраните хотя бы одну копию.".into(),
                project: String::new(),
            })
        }
    }
    Ok(rows)
}

#[tauri::command]
pub async fn analyze(
    scans: tauri::State<'_, Scans>,
    state: tauri::State<'_, HashJob>,
    run: String,
    kind: String,
    min: u64,
) -> Result<Report, String> {
    let index = scans.get(&run)?;
    let cancel = Cancel::default();
    if let Some((_, prev)) = state
        .0
        .lock()
        .map_err(|e| e.to_string())?
        .replace((run, cancel.clone()))
    {
        prev.store(true, Ordering::Relaxed)
    }
    work(move || {
        let mut report = Report::default();
        let mut rows = if kind == "copies" {
            if index.readonly {
                return Err("Для сравнения файлов выполните новое сканирование".into());
            }
            duplicates(&index, min, &cancel, &mut report)?
        } else {
            let rows = recommendations(&index, kind == "dev");
            report.bytes = rows
                .iter()
                .filter(|r| r.risk != 2)
                .map(|r| r.item.size)
                .sum();
            rows
        };
        report.total = rows.len();
        rows.truncate(2000);
        report.rows = rows;
        Ok(report)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_candidates_count_once() {
        let mut i = Index {
            root: std::env::temp_dir(),
            ..Default::default()
        };
        i.nodes = vec![
            Node {
                dir: true,
                ..Default::default()
            },
            Node {
                name: "node_modules".into(),
                dir: true,
                ..Default::default()
            },
            Node {
                name: "dist".into(),
                dir: true,
                parent: 1,
                ..Default::default()
            },
            Node {
                name: "lib.js".into(),
                size: 100,
                parent: 2,
                ..Default::default()
            },
        ];
        i.finish().unwrap();
        let found = recommendations(&i, true);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].item.size, 100);
    }
    #[test]
    fn verifies_content_and_ignores_hardlinks() {
        let root = std::env::temp_dir().join(format!("orbita-dup-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let mut bytes = vec![0; 16384];
        for file in ["a", "b"] {
            std::fs::write(root.join(file), &bytes).unwrap()
        }
        std::fs::hard_link(root.join("a"), root.join("c")).unwrap();
        bytes[8000] = 1;
        std::fs::write(root.join("d"), bytes).unwrap();
        let c = Cancel::default();
        let index = native(&root, &c, true, |_, _, _, _| {}).unwrap();
        let mut r = Report::default();
        assert_eq!(duplicates(&index, 0, &c, &mut r).unwrap().len(), 2);
        assert_eq!(r.bytes, 16384);
        for file in ["a", "b", "c", "d"] {
            std::fs::remove_file(root.join(file)).unwrap()
        }
        std::fs::remove_dir(root).unwrap()
    }
}
