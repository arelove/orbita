//! Read-only NTFS journal. Directory identities are MFT references (including
//! sequence numbers). Missing identities, journal gaps or unknown formats
//! invalidate the fast path, never the ability to do a regular scan.
use crate::locale::tr;
use crate::{history, scan::*};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs::{File, OpenOptions},
    mem::size_of,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::{Component, Path, Prefix},
};
use windows_sys::Win32::{
    Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    },
    System::{Ioctl::*, IO::DeviceIoControl},
};

#[derive(Serialize, Deserialize)]
pub struct Stamp {
    journal: u64,
    next: i64,
    volume: u64,
    dirs: HashMap<usize, u64>,
}
fn reference(path: &Path) -> Option<(u64, u64)> {
    let f = OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
        .ok()?;
    crate::insights::identify(&f).ok()
}

fn ioctl<T>(f: &File, code: u32, input: &T, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut used = 0;
    // Only POD Win32 control structures are passed in. The volume is opened
    // synchronously and the buffers outlive DeviceIoControl.
    let ok = unsafe {
        DeviceIoControl(
            f.as_raw_handle() as _,
            code,
            if size_of::<T>() == 0 {
                std::ptr::null()
            } else {
                (input as *const T).cast()
            },
            size_of::<T>() as u32,
            buf.as_mut_ptr().cast(),
            buf.len() as u32,
            &mut used,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(used as usize)
    }
}
fn number<const N: usize>(b: &[u8], offset: usize) -> Option<[u8; N]> {
    b.get(offset..offset + N)?.try_into().ok()
}
fn u64_at(b: &[u8], offset: usize) -> Option<u64> {
    Some(u64::from_le_bytes(number(b, offset)?))
}
fn u32_at(b: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(number(b, offset)?))
}
fn u16_at(b: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(number(b, offset)?))
}
fn records(mut b: &[u8], mut visit: impl FnMut(&[u8]) -> Option<()>) -> Option<()> {
    while !b.is_empty() {
        let len = u32_at(b, 0)? as usize;
        if len < 60 || len > b.len() || u16_at(b, 4)? != 2 {
            return None;
        }
        visit(&b[..len])?;
        b = &b[len..];
    }
    Some(())
}
type Names = HashMap<(u64, String), u64>;
fn mft(volume: &File, c: &Cancel) -> Option<Names> {
    let mut input = MFT_ENUM_DATA_V0 {
        StartFileReferenceNumber: 0,
        LowUsn: 0,
        HighUsn: i64::MAX,
    };
    let mut buf = vec![0; 1024 * 1024];
    let mut names = HashMap::new();
    loop {
        check(c).ok()?;
        let size = match ioctl(volume, FSCTL_ENUM_USN_DATA, &input, &mut buf) {
            Ok(n) => n,
            Err(e) if e.raw_os_error() == Some(38) => break,
            Err(_) => return None,
        };
        let next = u64_at(buf.get(..size)?, 0)?;
        if next <= input.StartFileReferenceNumber {
            return None;
        }
        records(&buf[8..size], |r| {
            if u32_at(r, 52)? & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)
                == FILE_ATTRIBUTE_DIRECTORY
            {
                let offset = u16_at(r, 58)? as usize;
                let name = r.get(offset..offset + u16_at(r, 56)? as usize)?;
                let units = name
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|p| u16::from_le_bytes([p[0], p[1]]))
                    .collect::<Vec<_>>();
                names.insert(
                    (u64_at(r, 16)?, String::from_utf16(&units).ok()?),
                    u64_at(r, 8)?,
                );
            }
            Some(())
        })?;
        input.StartFileReferenceNumber = next
    }
    Some(names)
}

fn changed(volume: &File, stamp: &Stamp, end: i64, c: &Cancel) -> Option<HashSet<u64>> {
    let mut input = READ_USN_JOURNAL_DATA_V1 {
        MinMajorVersion: 2,
        MaxMajorVersion: 2,
        StartUsn: stamp.next,
        ReasonMask: u32::MAX,
        ReturnOnlyOnClose: 0,
        Timeout: 0,
        BytesToWaitFor: 0,
        UsnJournalID: stamp.journal,
    };
    let mut buf = vec![0; 256 * 1024];
    let mut dirty = HashSet::new();
    while input.StartUsn < end {
        check(c).ok()?;
        let size = ioctl(
            volume,
            FSCTL_READ_UNPRIVILEGED_USN_JOURNAL,
            &input,
            &mut buf,
        )
        .or_else(|_| ioctl(volume, FSCTL_READ_USN_JOURNAL, &input, &mut buf))
        .ok()?;
        let next = u64_at(buf.get(..size)?, 0)? as i64;
        if next <= input.StartUsn {
            return None;
        }
        records(&buf[8..size], |r| {
            let reason = u32_at(r, 40)?;
            if reason & USN_REASON_HARD_LINK_CHANGE != 0 {
                #[cfg(test)]
                eprintln!("Journal invalidated by a hard link change");
                return None;
            }
            dirty.insert(u64_at(r, 16)?);
            if u32_at(r, 52)? & FILE_ATTRIBUTE_DIRECTORY != 0 {
                dirty.insert(u64_at(r, 8)?);
            }
            Some(())
        })?;
        input.StartUsn = next;
    }
    Some(dirty)
}

fn refresh(
    mut old: Index,
    dirty: &HashSet<u64>,
    c: &Cancel,
    progress: &impl Fn(usize, u64, u64, String),
) -> Option<Index> {
    let mut stamp = old.ntfs.take()?;
    let ids = std::mem::take(&mut stamp.dirs);
    if old.skipped > 0 && old.retry.is_empty() {
        return None;
    }
    let retry: HashSet<_> = old.retry.iter().copied().collect();
    let mut result = Index {
        root: old.root.clone(),
        time: now(),
        engine: "NTFS · USN".into(),
        nodes: Vec::with_capacity(old.nodes.len()),
        ..Default::default()
    };
    let mut root = std::mem::take(&mut old.nodes[0]);
    let children = std::mem::take(&mut root.children);
    old.nodes[0].children = children;
    result.nodes.push(root);
    let mut queue = vec![(0, Some(0))];
    let mut tick = std::time::Instant::now();
    let mut bytes = 0u64;
    // The journal can omit names for regular users. Refresh the immediate
    // entries of each changed parent, keeping unaffected children by file ID.
    while let Some((dst, previous)) = queue.pop() {
        check(c).ok()?;
        let known = previous.and_then(|id| ids.get(&id)).copied();
        let reread = known.is_none_or(|frn| dirty.contains(&frn))
            || previous.is_some_and(|id| retry.contains(&id));
        if !reread {
            let id = previous?;
            stamp.dirs.insert(dst, known?);
            for j in std::mem::take(&mut old.nodes[id].children) {
                let mut n = std::mem::take(&mut old.nodes[j]);
                if n.dir {
                    old.nodes[j].children = std::mem::take(&mut n.children);
                    queue.push((result.nodes.len(), Some(j)));
                } else {
                    bytes += n.size
                }
                n.parent = dst;
                result.nodes.push(n);
            }
            continue;
        }
        let path = result.path(dst);
        result.reread += 1;
        if tick.elapsed().as_millis() > 150 {
            progress(
                result.nodes.len() - 1,
                bytes,
                result.skipped,
                path.display().to_string(),
            );
            tick = std::time::Instant::now();
        }
        let meta = match std::fs::symlink_metadata(&path) {
            Ok(m) if m.is_dir() && !crate::safety::link(&m) => m,
            Err(e) if dst != 0 => {
                result.issue(format!("{} — {e}", path.display()));
                result.retry.push(dst);
                continue;
            }
            _ => return None,
        };
        result.nodes[dst].stamp = modified(&meta);
        if let Some((serial, frn)) = reference(&path) {
            if serial != stamp.volume || known.is_some_and(|k| k != frn) {
                return None;
            }
            stamp.dirs.insert(dst, frn);
        }
        let batch = match read_dir(&path, dst, c, 0) {
            Ok(b) => b,
            Err(e) if dst != 0 => {
                result.issue(e);
                result.retry.push(dst);
                continue;
            }
            Err(_) => return None,
        };
        if batch.skipped != 0 {
            result.retry.push(dst);
            result.skipped += batch.skipped;
            result
                .errors
                .extend(batch.errors.into_iter().take(100 - result.errors.len()));
        }
        let previous_dirs: HashMap<_, _> = previous
            .into_iter()
            .flat_map(|i| old.nodes[i].children.iter())
            .filter(|&&id| old.nodes[id].dir)
            .map(|&id| (&old.nodes[id].name, id))
            .collect();
        for n in batch.nodes {
            if n.dir {
                let prior = previous_dirs.get(&n.name).copied().filter(|j| {
                    ids.get(j).is_some_and(|&old_id| {
                        reference(&path.join(&n.name)) == Some((stamp.volume, old_id))
                    })
                });
                queue.push((result.nodes.len(), prior));
            } else {
                bytes += n.size
            }
            result.nodes.push(n);
        }
    }
    result.finish().ok()?;
    result.ntfs = Some(stamp);
    Some(result)
}

pub fn scan(
    db: Option<&rusqlite::Connection>,
    path: &Path,
    mode: &str,
    c: &Cancel,
    progress: &impl Fn(usize, u64, u64, String),
) -> Option<Index> {
    let Component::Prefix(prefix) = path.components().next()? else {
        return None;
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return None;
    };
    let drive = format!(r"{}:\", letter as char);
    let volume = OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(drive)
        .ok()?;
    let mut data = [0u8; 128];
    let size = ioctl(&volume, FSCTL_QUERY_USN_JOURNAL, &(), &mut data).ok()?;
    let data = data.get(..size)?;
    let journal = u64_at(data, 0)?;
    let first = u64_at(data, 8)? as i64;
    let next = u64_at(data, 16)? as i64;
    let low = u64_at(data, 24)? as i64;
    let (serial, root) = reference(path)?;
    if mode == "auto" {
        let incremental = (|| {
            let db = db?;
            if !history::enabled(db).ok()? {
                return None;
            }
            if let Some(old) = history::latest(db, path).ok()? {
                let stamp = old.ntfs.as_ref()?;
                if old.root != path
                    || stamp.volume != serial
                    || stamp.dirs.get(&0) != Some(&root)
                    || stamp.journal != journal
                    || stamp.next < first.max(low)
                    || stamp.next > next
                {
                    return None;
                }
                #[cfg(test)]
                println!("Journal range: {} bytes", next - stamp.next);
                let dirty = changed(&volume, stamp, next, c)?;
                #[cfg(test)]
                println!("Changed directory IDs: {}", dirty.len());
                let mut i = refresh(old, &dirty, c, progress)?;
                i.ntfs.as_mut()?.next = next;
                return Some(i);
            }
            None
        })();
        if incremental.is_some() {
            return incremental;
        }
    }
    let mut names = if path.parent().is_none() || mode == "mft" {
        progress(0, 0, 0, tr("readingMft").into());
        File::open(format!(r"\\.\{}:", letter as char))
            .ok()
            .and_then(|v| mft(&v, c))
    } else {
        None
    };
    let mut index = native(path, c, true, progress).ok()?;
    let mut dirs = HashMap::from([(0, root)]);
    let mut missing = Vec::new();
    for (id, node) in index.nodes.iter().enumerate().skip(1) {
        if !node.dir {
            continue;
        }
        if let Some(frn) = names
            .as_mut()
            .and_then(|map| map.remove(&(*dirs.get(&node.parent)?, node.name.clone())))
        {
            dirs.insert(id, frn);
        } else {
            missing.push(id)
        }
    }
    let references: Vec<_> = missing
        .par_iter()
        .filter_map(|&id| {
            check(c).ok()?;
            let (volume, frn) = reference(&index.path(id))?;
            (serial == volume).then_some((id, frn))
        })
        .collect();
    dirs.extend(references);
    index.engine = if names.is_some() {
        "NTFS · MFT + Rust"
    } else {
        "NTFS · Rust"
    }
    .into();
    index.ntfs = Some(Stamp {
        journal,
        next,
        volume: serial,
        dirs,
    });
    Some(index)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "explicit local disk benchmark"]
    fn benchmark_drive() {
        use std::time::Instant;
        let mut db = rusqlite::Connection::open_in_memory().unwrap();
        history::schema(&db).unwrap();
        let path = Path::new(r"C:\");
        let c = Cancel::default();
        let mut hits = 0;
        for mode in ["full", "auto", "auto", "auto"] {
            let start = Instant::now();
            let i = scan(Some(&db), path, mode, &c, &|_, _, _, _| {})
                .expect("NTFS journal unavailable");
            let elapsed = start.elapsed();
            let dirs = i.nodes.iter().filter(|n| n.dir).count();
            println!("mode={mode} engine={} scan={elapsed:?} nodes={} bytes={} skipped={} dirs={dirs} tracked={} reread={}",i.engine,i.nodes.len()-1,i.nodes[0].size,i.skipped,i.ntfs.as_ref().unwrap().dirs.len(),i.reread);
            history::store(&mut db, &i, &c).unwrap();
            println!("including compressed snapshot: {:?}", start.elapsed());
            if i.engine.contains("USN") {
                assert!(i.reread < dirs);
                hits += 1;
                if hits == 2 {
                    break;
                }
            }
        }
        assert_eq!(hits, 2, "expected two incremental passes");
    }
    #[test]
    #[ignore = "requires a local NTFS journal"]
    fn live_changes() {
        let root = std::env::temp_dir().join(format!("orbita-journal-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let folder = root.join("nested");
        std::fs::create_dir(&folder).unwrap();
        let c = Cancel::default();
        let mut db = rusqlite::Connection::open_in_memory().unwrap();
        history::schema(&db).unwrap();
        let mut index = scan(None, &root, "full", &c, &|_, _, _, _| {}).unwrap();
        let file = folder.join("probe");
        for size in [4usize, 16, 0] {
            history::store(&mut db, &index, &c).unwrap();
            if size > 0 {
                std::fs::write(&file, vec![1; size]).unwrap();
            } else {
                std::fs::remove_file(&file).unwrap();
            }
            index = scan(Some(&db), &root, "auto", &c, &|_, _, _, _| {}).unwrap();
            assert!(index.engine.contains("USN"));
            assert_eq!(index.nodes[0].size, size as u64);
        }
        std::fs::remove_dir(folder).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
    #[test]
    fn refresh_nested_subtree() {
        let root = std::env::temp_dir().join(format!("orbita-ntfs-{}", std::process::id()));
        let nested = root.join("one").join("two");
        std::fs::create_dir_all(&nested).unwrap();
        let c = Cancel::default();
        let mut i = native(&root, &c, true, |_, _, _, _| {}).unwrap();
        let (volume, id) = reference(&nested).unwrap();
        i.ntfs = Some(Stamp {
            journal: 1,
            next: 2,
            volume,
            dirs: (0..3)
                .map(|p| (p, reference(&i.path(p)).unwrap().1))
                .collect(),
        });
        std::fs::write(nested.join("added"), b"1234").unwrap();
        let next = refresh(i, &HashSet::from([id]), &c, &|_, _, _, _| {}).unwrap();
        assert_eq!(next.nodes[0].size, 4);
        assert_eq!(next.path(3), nested.join("added"));
        std::fs::remove_file(nested.join("added")).unwrap();
        std::fs::remove_dir(nested).unwrap();
        std::fs::remove_dir(root.join("one")).unwrap();
        std::fs::remove_dir(root).unwrap()
    }
    #[test]
    fn rejects_incompatible_records() {
        let mut buf = [0u8; 64];
        buf[0] = 64;
        buf[4] = 2;
        assert!(records(&buf, |_| Some(())).is_some());
        buf[4] = 3;
        assert!(records(&buf, |_| Some(())).is_none());
        buf[4] = 2;
        buf[0] = 0;
        assert!(records(&buf, |_| Some(())).is_none());
    }
}
