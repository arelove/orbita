use std::{fs, path::Path};

pub fn link(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        m.file_type().is_symlink()
    }
}

pub fn sensitive(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    matches!(
        name.to_ascii_lowercase().as_str(),
        ".cargo" | ".nuget" | ".gradle" | ".m2" | ".ssh" | ".gnupg" | ".aws" | ".kube" | "appdata"
    ) || matches!(
        path.extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase()
            .as_str(),
        "vhd" | "vhdx" | "vmdk" | "vdi" | "avhdx" | "qcow2"
    )
}
pub fn protected(path: &Path) -> bool {
    if !path.is_absolute() || path.parent().is_none() {
        return true;
    }
    if sensitive(path) {
        return true;
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_)))
        {
            return true;
        }
        let mut parts = path.components().filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().to_lowercase()),
            _ => None,
        });
        let Some(top) = parts.next() else { return true };
        if matches!(
            top.as_str(),
            "windows"
                | "program files"
                | "program files (x86)"
                | "programdata"
                | "system volume information"
                | "$recycle.bin"
                | "recovery"
                | "boot"
                | "efi"
                | "pagefile.sys"
                | "swapfile.sys"
                | "hiberfil.sys"
        ) || (top == "users" && parts.count() < 2)
        {
            return true;
        }
    }
    #[cfg(unix)]
    {
        if [
            "/usr",
            "/bin",
            "/var",
            "/etc",
            "/proc",
            "/sys",
            "/root",
            "/lib",
            "/lib64",
            "/sbin",
            "/dev",
            "/boot",
            "/run",
            "/System",
            "/Library",
            "/Applications",
            "/private",
        ]
        .iter()
        .any(|p| path.starts_with(p))
        {
            return true;
        }
        if path.components().count() <= 2
            || (path.components().count() == 3
                && (path.starts_with("/home") || path.starts_with("/Users")))
        {
            return true;
        }
    }
    false
}

pub fn validate(root: &Path, path: &Path, dir: bool, size: u64, stamp: u64) -> Result<(), String> {
    if !path.starts_with(root)
        || path == root
        || protected(path)
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("Путь защищён или находится за пределами сканирования".into());
    }
    for p in path.ancestors() {
        let m = fs::symlink_metadata(p).map_err(|e| e.to_string())?;
        if link(&m) {
            return Err("Ссылки и точки повторного анализа защищены".into());
        }
        if p == path
            && (m.is_dir() != dir
                || (!dir && (!m.is_file() || m.len() != size))
                || crate::scan::modified(&m) != stamp)
        {
            return Err("Объект изменился. Обновите результаты".into());
        }
    }
    let real = path.canonicalize().map_err(|e| e.to_string())?;
    let base = root.canonicalize().map_err(|e| e.to_string())?;
    if real == base || !real.starts_with(base) || protected(&real) {
        return Err("Защищённый путь".into());
    }
    if dir {
        validate_contents(path, size)?
    }
    Ok(())
}

// Re-check the actual subtree immediately before a move, including entries
// excluded by the scanner and protected children added since the snapshot.
fn validate_contents(path: &Path, expected: u64) -> Result<(), String> {
    let mut todo = vec![path.to_owned()];
    let mut size = 0u64;
    #[cfg(unix)]
    let device = std::os::unix::fs::MetadataExt::dev(
        &fs::symlink_metadata(path).map_err(|e| e.to_string())?,
    );
    while let Some(dir) = todo.pop() {
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let e = entry.map_err(|e| e.to_string())?;
            let p = e.path();
            let m = fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            if std::os::unix::fs::MetadataExt::dev(&m) != device {
                return Err("Вложенный том".into());
            }
            if link(&m) || protected(&p) || (!m.is_dir() && !m.is_file()) || p.to_str().is_none() {
                return Err(format!("Внутри защищённый объект: {}", p.display()));
            }
            if m.is_dir() {
                todo.push(p)
            } else {
                size = size.saturating_add(m.len())
            }
        }
    }
    if size != expected {
        return Err("Объём папки изменился. Обновите результаты".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protects_nested_disk() {
        let path = std::env::temp_dir().join(format!("orbita-guard-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let file = path.join("data.vhdx");
        fs::write(&file, b"test").unwrap();
        assert!(validate_contents(&path, 4).is_err());
        fs::remove_file(file).unwrap();
        fs::remove_dir(path).unwrap()
    }
    #[test]
    fn guards() {
        assert!(protected(Path::new("../file")));
        #[cfg(windows)]
        for p in [
            r"C:\",
            r"\\?\C:\Windows",
            r"D:\Program Files\test",
            r"C:\Users\person",
            r"C:\Users\person\ext4.vhdx",
            r"\\server\share\dir",
        ] {
            assert!(protected(Path::new(p)), "{p}");
        }
        #[cfg(unix)]
        for p in ["/", "/usr/share", "/home/name", "/home/name/test.vhdx"] {
            assert!(protected(Path::new(p)))
        }
    }
}
