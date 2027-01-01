use crate::safety;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Instant, UNIX_EPOCH},
};
use tauri::{Emitter, Manager};

pub type Id = usize;
#[derive(Default, Serialize, Deserialize)]
pub struct Node {
    pub name: String,
    pub parent: Id,
    pub size: u64,
    pub dir: bool,
    pub stamp: u64,
    #[serde(skip)]
    pub children: Vec<Id>,
    #[serde(skip)]
    pub delta: Option<i64>,
    #[serde(skip)]
    pub locked: bool,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Index {
    #[cfg(windows)]
    #[serde(default)]
    pub ntfs: Option<crate::ntfs::Stamp>,
    pub root: PathBuf,
    pub nodes: Vec<Node>,
    pub errors: Vec<String>,
    pub skipped: u64,
    #[serde(default)]
    pub retry: Vec<Id>,
    #[serde(skip)]
    pub reread: usize,
    pub engine: String,
    pub time: u64,
    #[serde(skip)]
    pub readonly: bool,
    #[serde(skip)]
    pub baseline: Option<u64>,
}
impl Index {
    pub fn issue(&mut self, err: String) {
        self.skipped += 1;
        if self.errors.len() < 100 {
            self.errors.push(err)
        }
    }
    pub fn path(&self, mut id: Id) -> PathBuf {
        let mut parts = Vec::new();
        while id != 0 {
            parts.push(&self.nodes[id].name);
            id = self.nodes[id].parent
        }
        let mut path = self.root.clone();
        path.extend(parts.into_iter().rev());
        path
    }
    // USN needs validated parent links, but recalculates totals, protection
    // and display order only after applying changes.
    pub(crate) fn link_children(&mut self) -> Result<(), String> {
        if self.nodes.is_empty() {
            return Err("Пустой индекс".into());
        }
        for n in &mut self.nodes {
            n.children.clear();
        }
        for i in (1..self.nodes.len()).rev() {
            let n = &self.nodes[i];
            let p = n.parent;
            if p >= i
                || !self.nodes[p].dir
                || n.name.is_empty()
                || n.name == "."
                || n.name == ".."
                || Path::new(&n.name).file_name() != Some(n.name.as_ref())
            {
                return Err("Повреждён индекс".into());
            }
            self.nodes[p].children.push(i);
        }
        Ok(())
    }
    pub fn finish(&mut self) -> Result<(), String> {
        self.link_children()?;
        for n in &mut self.nodes {
            n.locked = safety::sensitive(Path::new(&n.name));
            if n.dir {
                n.size = 0;
            }
        }
        for i in (1..self.nodes.len()).rev() {
            let n = &self.nodes[i];
            let p = n.parent;
            let size = n.size;
            let locked = n.locked;
            let parent = &mut self.nodes[p];
            parent.locked |= locked;
            parent.size = parent
                .size
                .checked_add(size)
                .ok_or("Слишком большой объём")?;
        }
        for i in 0..self.nodes.len() {
            if self.nodes[i].children.len() > 1 {
                let mut ids = std::mem::take(&mut self.nodes[i].children);
                ids.sort_unstable_by_key(|&j| {
                    (std::cmp::Reverse(self.nodes[j].size), &self.nodes[j].name)
                });
                self.nodes[i].children = ids;
            }
        }
        Ok(())
    }
}
pub fn modified(m: &fs::Metadata) -> u64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |t| t.as_millis() as u64)
}
pub fn now() -> u64 {
    UNIX_EPOCH.elapsed().unwrap_or_default().as_secs()
}
pub type Cancel = Arc<AtomicBool>;
pub fn check(cancel: &Cancel) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Сканирование отменено".into())
    } else {
        Ok(())
    }
}

pub(crate) struct Batch {
    pub nodes: Vec<Node>,
    pub errors: Vec<String>,
    pub skipped: u64,
}
pub(crate) fn read_dir(
    folder: &Path,
    parent: Id,
    cancel: &Cancel,
    device: u64,
) -> Result<Batch, String> {
    let mut batch = Batch {
        nodes: vec![],
        errors: vec![],
        skipped: 0,
    };
    let iter = fs::read_dir(folder).map_err(|e| format!("{} — {e}", folder.display()))?;
    for entry in iter {
        check(cancel)?;
        let result = (|| -> Result<Option<Node>, String> {
            let ent = entry.map_err(|e| format!("{} — {e}", folder.display()))?;
            let m = ent
                .metadata()
                .map_err(|e| format!("{} — {e}", ent.path().display()))?;
            if safety::link(&m) || !(m.is_dir() || m.is_file()) {
                return Ok(None);
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if m.dev() != device {
                    return Ok(None);
                }
            }
            #[cfg(not(unix))]
            let _ = device;
            let name = ent
                .file_name()
                .into_string()
                .map_err(|_| format!("{} — имя не в UTF-8", ent.path().display()))?;
            Ok(Some(Node {
                name,
                parent,
                dir: m.is_dir(),
                stamp: modified(&m),
                size: if m.is_file() { m.len() } else { 0 },
                ..Default::default()
            }))
        })();
        match result {
            Ok(Some(n)) => batch.nodes.push(n),
            Ok(None) => {}
            Err(e) => {
                batch.skipped += 1;
                if batch.errors.len() < 100 {
                    batch.errors.push(e)
                }
            }
        }
    }
    Ok(batch)
}
#[derive(Clone, Serialize)]
pub struct Progress<'a> {
    pub run: &'a str,
    pub count: usize,
    pub bytes: u64,
    pub skipped: u64,
    pub folder: String,
}
pub fn native(
    path: &Path,
    cancel: &Cancel,
    parallel: bool,
    mut progress: impl FnMut(usize, u64, u64, String),
) -> Result<Index, String> {
    if !path.is_absolute() {
        return Err("Укажите абсолютный путь".into());
    }
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{} — {e}", path.display()))?;
    if !meta.is_dir() || safety::link(&meta) {
        return Err("Выберите обычную папку или диск".into());
    }
    #[cfg(unix)]
    let device = std::os::unix::fs::MetadataExt::dev(&meta);
    #[cfg(not(unix))]
    let device = 0;
    let mut index = Index {
        root: path.into(),
        time: now(),
        engine: if parallel {
            "Rust · параллельный"
        } else {
            "Rust · последовательный"
        }
        .into(),
        ..Default::default()
    };
    index.nodes.push(Node {
        name: path.display().to_string(),
        dir: true,
        stamp: modified(&meta),
        ..Default::default()
    });
    let mut queue = VecDeque::from([0]);
    let mut last = Instant::now();
    let mut bytes = 0u64;
    while !queue.is_empty() {
        check(cancel)?;
        let jobs: Vec<_> = queue
            .drain(..queue.len().min(if parallel { 32 } else { 1 }))
            .map(|id| (id, index.path(id)))
            .collect();
        let read = |(id, p): &(Id, PathBuf)| read_dir(p, *id, cancel, device);
        let batches: Vec<_> = if jobs.len() == 1 {
            jobs.iter().map(read).collect()
        } else {
            jobs.par_iter().map(read).collect()
        };
        for ((id, p), result) in jobs.into_iter().zip(batches) {
            check(cancel)?;
            let batch = match result {
                Ok(b) => b,
                Err(e) if id == 0 => return Err(e),
                Err(e) => {
                    index.retry.push(id);
                    index.issue(e);
                    continue;
                }
            };
            if batch.skipped != 0 {
                index.retry.push(id)
            }
            index.skipped += batch.skipped;
            index
                .errors
                .extend(batch.errors.into_iter().take(100 - index.errors.len()));
            for n in batch.nodes {
                if n.dir {
                    queue.push_back(index.nodes.len())
                }
                bytes = bytes.saturating_add(n.size);
                index.nodes.push(n)
            }
            if last.elapsed().as_millis() >= 120 {
                progress(
                    index.nodes.len() - 1,
                    bytes,
                    index.skipped,
                    p.display().to_string(),
                );
                last = Instant::now()
            }
        }
    }
    index.finish()?;
    check(cancel)?;
    Ok(index)
}

#[derive(Default)]
pub struct Session {
    pub run: String,
    pub cancel: Cancel,
    pub index: Option<Arc<Index>>,
}
#[derive(Default)]
pub struct Scans(pub Mutex<Session>);
impl Scans {
    pub fn get(&self, run: &str) -> Result<Arc<Index>, String> {
        let s = self.0.lock().map_err(|e| e.to_string())?;
        if s.run == run {
            if let Some(index) = &s.index {
                return Ok(index.clone());
            }
        }
        Err("Результат устарел. Повторите сканирование".into())
    }
    pub fn begin(&self, run: String) -> Result<Cancel, String> {
        let mut s = self.0.lock().map_err(|e| e.to_string())?;
        s.cancel.store(true, Ordering::Relaxed);
        *s = Session {
            run,
            ..Default::default()
        };
        Ok(s.cancel.clone())
    }
    pub fn publish(&self, token: &Cancel, index: Index) -> Result<(), String> {
        let mut s = self.0.lock().map_err(|e| e.to_string())?;
        check(token)?;
        if !Arc::ptr_eq(&s.cancel, token) {
            return Err("Сканирование отменено".into());
        }
        s.index = Some(Arc::new(index));
        Ok(())
    }
}
#[tauri::command]
pub fn stop_scanning(state: tauri::State<Scans>, run: String) {
    if let Ok(mut s) = state.0.lock() {
        if s.run == run {
            s.cancel.store(true, Ordering::Relaxed);
            s.index = None;
        }
    }
}
pub async fn work<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn start_scanning(
    app: tauri::AppHandle,
    run: String,
    path: PathBuf,
    mode: String,
) -> Result<(), String> {
    let cancel = app.state::<Scans>().begin(run.clone())?;
    work(move || {
        let progress = |count, bytes, skipped, folder| {
            let _ = app.emit(
                "scan_status",
                Progress {
                    run: &run,
                    count,
                    bytes,
                    skipped,
                    folder,
                },
            );
        };
        let mut index = if mode == "pdu" {
            crate::fallback::scan(&path, &cancel, &progress)?
        } else {
            #[cfg(windows)]
            let fast = if mode != "serial" {
                let db = if mode == "auto" {
                    crate::history::open(&app).ok()
                } else {
                    None
                };
                crate::ntfs::scan(db.as_ref(), &path, &mode, &cancel, &progress)
            } else {
                None
            };
            #[cfg(not(windows))]
            let fast: Option<Index> = None;
            match fast {
                Some(i) => i,
                None => {
                    check(&cancel)?;
                    native(&path, &cancel, mode != "serial", progress)?
                }
            }
        };
        check(&cancel)?;
        progress(
            index.nodes.len() - 1,
            index.nodes[0].size,
            index.skipped,
            "Подготовка снимка…".into(),
        );
        if let Err(e) = crate::history::record(&app, &mut index, &cancel) {
            index.errors.push(format!("Снимок не сохранён: {e}"))
        }
        app.state::<Scans>().publish(&cancel, index)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scans_types_sizes_and_unicode() {
        let dir = std::env::temp_dir().join(format!("orbita-{}-{}", std::process::id(), now()));
        fs::create_dir(&dir).unwrap();
        fs::create_dir(dir.join("пусто")).unwrap();
        fs::write(dir.join("данные.txt"), b"1234").unwrap();
        let c = Cancel::default();
        let i = native(&dir, &c, true, |_, _, _, _| {}).unwrap();
        assert_eq!(i.nodes[0].size, 4);
        assert_eq!(i.nodes.len(), 3);
        assert!(!i.nodes[i.nodes[0].children[0]].dir);
        assert!(i.nodes[i.nodes[0].children[1]].dir);
        assert!(native(&dir.join("нет"), &c, true, |_, _, _, _| {}).is_err());
        c.store(true, Ordering::Relaxed);
        assert!(native(&dir, &c, true, |_, _, _, _| {}).is_err());
        fs::remove_file(dir.join("данные.txt")).unwrap();
        fs::remove_dir(dir.join("пусто")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn old_run_cannot_publish() {
        let s = Scans::default();
        let old = s.begin("a".into()).unwrap();
        let _new = s.begin("b".into()).unwrap();
        assert!(s.publish(&old, Index::default()).is_err())
    }
}
