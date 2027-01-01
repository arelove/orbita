use crate::{safety, scan::*, sources::execute};
use serde::Deserialize;
use std::{fs, path::Path, process::Command};

#[derive(Deserialize)]
struct Output {
    tree: Entry,
}
#[derive(Deserialize)]
struct Entry {
    name: String,
    #[serde(default)]
    children: Vec<Entry>,
}

pub fn scan(
    path: &Path,
    c: &Cancel,
    progress: &impl Fn(usize, u64, u64, String),
) -> Result<Index, String> {
    if !path.is_absolute() || !path.is_dir() {
        return Err("Папка недоступна".into());
    }
    fs::read_dir(path).map_err(|e| e.to_string())?;
    if safety::link(&fs::symlink_metadata(path).map_err(|e| e.to_string())?) {
        return Err("Выберите обычную папку".into());
    }
    let mut exe = std::env::current_exe().map_err(|e| e.to_string())?;
    #[cfg(test)]
    {
        exe.pop();
        exe.pop();
        exe.push("sidecar");
    }
    exe.set_file_name(if cfg!(windows) { "pdu.exe" } else { "pdu" });
    progress(0, 0, 0, "Запущен резервный сканер pdu…".into());
    let (out, err, ok) = execute(
        Command::new(exe)
            .args([
                "--json-output",
                "--min-ratio=0",
                "--max-depth=inf",
                "--no-sort",
                "--",
            ])
            .arg(path),
        c,
        1800,
        256 * 1024 * 1024,
    )?;
    if !ok {
        return Err(format!("pdu: {err}"));
    }
    let data: Output =
        serde_json::from_slice(&out).map_err(|e| format!("Ошибка формата pdu: {e}"))?;
    let mut index = Index {
        root: path.into(),
        time: now(),
        engine: "pdu · резервный".into(),
        ..Default::default()
    };
    for line in err.lines().filter(|l| !l.trim().is_empty()) {
        index.issue(line.into())
    }
    let mut queue = vec![(0, data.tree)];
    while let Some((parent, entry)) = queue.pop() {
        check(c)?;
        let id = index.nodes.len();
        let p = if id == 0 {
            path.into()
        } else {
            if Path::new(&entry.name).file_name() != Some(entry.name.as_ref()) {
                return Err("Некорректный путь pdu".into());
            }
            index.path(parent).join(&entry.name)
        };
        let m = match fs::symlink_metadata(&p) {
            Ok(m) => m,
            Err(e) => {
                index.issue(format!("{} — {e}", p.display()));
                continue;
            }
        };
        if safety::link(&m) {
            continue;
        }
        if m.is_dir() {
            queue.extend(entry.children.into_iter().map(|n| (id, n)))
        }
        index.nodes.push(Node {
            name: entry.name,
            parent,
            dir: m.is_dir(),
            size: m.len(),
            stamp: modified(&m),
            ..Default::default()
        });
    }
    index.finish()?;
    Ok(index)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_native() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let token = Cancel::default();
        let native = native(&path, &token, true, |_, _, _, _| {}).unwrap();
        let pdu = scan(&path, &token, &|_, _, _, _| {}).unwrap();
        assert_eq!(native.nodes[0].size, pdu.nodes[0].size);
        assert_eq!(native.nodes.len(), pdu.nodes.len());
        assert_eq!(pdu.nodes.iter().filter(|n| n.dir).count(), 1)
    }
}
