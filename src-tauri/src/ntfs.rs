//! Read-only NTFS journal. Directory identities are MFT references (including
//! sequence numbers). Missing identities, journal gaps or unknown formats
//! invalidate the fast path, never the ability to do a regular scan.
use crate::{history, scan::*};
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
            (input as *const T).cast(),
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
    let mut input = READ_USN_JOURNAL_DATA_V0 {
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
        let size = ioctl(volume, FSCTL_READ_USN_JOURNAL, &input, &mut buf).ok()?;
        let next = u64_at(buf.get(..size)?, 0)? as i64;
        if next <= input.StartUsn {
            return None;
        }
        records(&buf[8..size], |r| {
            let reason = u32_at(r, 40)?;
            if reason & USN_REASON_HARD_LINK_CHANGE != 0 {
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
    let mut result = Index {
        root: old.root.clone(),
        time: now(),
        engine: "NTFS · USN".into(),
        ..Default::default()
    };
    let mut queue = vec![(0, 0)];
    while let Some((id, parent)) = queue.pop() {
        check(c).ok()?;
        let dst = result.nodes.len();
        let node = &old.nodes[id];
        if node.dir {
            let frn = *ids.get(&id)?;
            if dirty.contains(&frn) {
                let path = if id == 0 {
                    result.root.clone()
                } else {
                    result.path(parent).join(&node.name)
                };
                if reference(&path)? != (stamp.volume, frn) {
                    return None;
                }
                let subtree = native(&path, c, true, progress).ok()?;
                if subtree.skipped != 0 {
                    return None;
                }
                for (j, mut child) in subtree.nodes.into_iter().enumerate() {
                    if j == 0 {
                        child.name = node.name.clone();
                        child.parent = parent
                    } else {
                        child.parent += dst
                    }
                    let dir = child.dir;
                    result.nodes.push(child);
                    if dir {
                        stamp
                            .dirs
                            .insert(dst + j, reference(&result.path(dst + j))?.1);
                    }
                }
                continue;
            }
            queue.extend(node.children.iter().map(|&j| (j, dst)));
            stamp.dirs.insert(dst, frn);
        }
        let mut n = std::mem::take(&mut old.nodes[id]);
        n.parent = parent;
        result.nodes.push(n);
    }
    result.finish().ok()?;
    result.ntfs = Some(stamp);
    Some(result)
}

pub fn scan(
    app: &tauri::AppHandle,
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
    let volume = File::open(format!(r"\\.\{}:", letter as char)).ok()?;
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
            let db = history::open(app).ok()?;
            if !history::enabled(&db).ok()? {
                return None;
            }
            if let Some(old) = history::previous(&db, path, now()).ok()? {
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
                let dirty = changed(&volume, stamp, next, c)?;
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
        progress(0, 0, 0, "Чтение каталогов MFT…".into());
        mft(&volume, c)
    } else {
        None
    };
    let mut index = native(path, c, true, progress).ok()?;
    let mut dirs = HashMap::from([(0, root)]);
    for (id, node) in index.nodes.iter().enumerate().skip(1) {
        if !node.dir {
            continue;
        }
        check(c).ok()?;
        let found = names
            .as_mut()
            .and_then(|map| map.remove(&(*dirs.get(&node.parent)?, node.name.clone())));
        let Some(frn) = found.or_else(|| reference(&index.path(id)).map(|(_, id)| id)) else {
            return Some(index);
        };
        dirs.insert(id, frn);
    }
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
