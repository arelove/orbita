use crate::locale::tr;
use crate::scan::*;
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs, path::Path};
use tauri::Manager;
use tauri_plugin_notification::NotificationExt;

type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    #[serde(default)]
    id: i64,
    path: String,
    scanned_at: u64,
    total_bytes: u64,
    item_count: u64,
    #[serde(default)]
    cached: bool,
    #[serde(default)]
    skipped: u64,
    #[serde(default)]
    growth: Option<i64>,
}
pub(crate) fn schema(db: &Connection) -> Result<()> {
    db.execute_batch("PRAGMA auto_vacuum=INCREMENTAL;
 CREATE TABLE IF NOT EXISTS scans(id INTEGER PRIMARY KEY AUTOINCREMENT,path TEXT NOT NULL,created INTEGER NOT NULL,size INTEGER NOT NULL,count INTEGER NOT NULL,skipped INTEGER NOT NULL,tree BLOB);
 CREATE INDEX IF NOT EXISTS by_path ON scans(path,created);
 CREATE TABLE IF NOT EXISTS preferences(name TEXT PRIMARY KEY, value TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS watches(path TEXT PRIMARY KEY, size INTEGER NOT NULL, checked INTEGER NOT NULL, threshold INTEGER NOT NULL);").map_err(err)
}
pub fn open(app: &tauri::AppHandle) -> Result<Connection> {
    let dir = app.path().app_data_dir().map_err(err)?;
    fs::create_dir_all(&dir).map_err(err)?;
    let mut db = Connection::open(dir.join("orbita.sqlite3")).map_err(err)?;
    schema(&db)?;
    let legacy = dir.join("scan_history.json");
    if legacy.exists()
        && db
            .query_row(
                "SELECT count(*) FROM preferences WHERE name='imported'",
                [],
                |r| r.get::<_, u32>(0),
            )
            .map_err(err)?
            == 0
    {
        let tx = db.transaction().map_err(err)?;
        if let Ok(entries) =
            serde_json::from_slice::<Vec<HistoryEntry>>(&fs::read(legacy).map_err(err)?)
        {
            for h in entries.iter().rev() {
                tx.execute(
                    "INSERT INTO scans(path,created,size,count,skipped) VALUES(?,?,?,?,0)",
                    params![h.path, h.scanned_at, h.total_bytes, h.item_count],
                )
                .map_err(err)?;
            }
        }
        tx.execute(
            "INSERT OR IGNORE INTO preferences VALUES('imported','yes')",
            [],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
    }
    Ok(db)
}
fn decode_index(blob: &[u8]) -> Result<Index> {
    serde_json::from_reader(std::io::BufReader::with_capacity(
        65536,
        ZlibDecoder::new(blob),
    ))
    .map_err(err)
}
fn unpack(blob: &[u8]) -> Result<Index> {
    let mut i = decode_index(blob)?;
    i.finish()?;
    Ok(i)
}
#[cfg(windows)]
pub fn latest(db: &Connection, path: &Path) -> Result<Option<Index>> {
    let blob = db
        .query_row(
            "SELECT tree FROM scans WHERE path=? ORDER BY id DESC LIMIT 1",
            [path.display().to_string()],
            |r| r.get::<_, Option<Vec<u8>>>(0),
        )
        .optional()
        .map_err(err)?
        .flatten();
    blob.map(|data| {
        let mut i = decode_index(&data)?;
        i.link_children()?;
        Ok(i)
    })
    .transpose()
}
pub fn previous(db: &Connection, path: &Path, until: u64) -> Result<Option<Index>> {
    let data=db.query_row("SELECT tree FROM scans WHERE path=? AND created<=? AND tree IS NOT NULL AND skipped=0 ORDER BY created DESC,id DESC LIMIT 1",params![path.display().to_string(),until],|r|r.get::<_,Vec<u8>>(0)).optional().map_err(err)?;
    data.map(|d| unpack(&d)).transpose()
}
fn compare(index: &mut Index, prior: &Index) {
    if index.root != prior.root || prior.skipped != 0 || index.skipped != 0 {
        return;
    }
    index.baseline = Some(prior.time);
    index.nodes[0].delta = Some(index.nodes[0].size as i64 - prior.nodes[0].size as i64);
    let mut queue = vec![(0, 0)];
    while let Some((new, old)) = queue.pop() {
        let children: HashMap<_, _> = prior.nodes[old]
            .children
            .iter()
            .map(|&id| (prior.nodes[id].name.as_str(), id))
            .collect();
        for pos in 0..index.nodes[new].children.len() {
            let id = index.nodes[new].children[pos];
            let n = &mut index.nodes[id];
            let old_id = children.get(n.name.as_str());
            n.delta = Some(n.size as i64 - old_id.map_or(0, |&i| prior.nodes[i].size as i64));
            if let Some(&j) = old_id {
                if n.dir && prior.nodes[j].dir {
                    queue.push((id, j))
                }
            }
        }
    }
}
pub fn enabled(db: &Connection) -> Result<bool> {
    db.query_row(
        "SELECT NOT EXISTS(SELECT 1 FROM preferences WHERE name='cache' AND value='off')",
        [],
        |r| r.get(0),
    )
    .map_err(err)
}
pub(crate) fn store(db: &mut Connection, index: &Index, cancel: &Cancel) -> Result<()> {
    let mut writer =
        std::io::BufWriter::with_capacity(65536, ZlibEncoder::new(vec![], Compression::fast()));
    serde_json::to_writer(&mut writer, index).map_err(err)?;
    let z = writer.into_inner().map_err(err)?;
    let bytes = z.finish().map_err(err)?;
    check(cancel)?;
    let tx = db.transaction().map_err(err)?;
    if !enabled(&tx)? {
        return Ok(());
    }
    tx.execute(
        "INSERT INTO scans(path,created,size,count,skipped,tree) VALUES(?,?,?,?,?,?)",
        params![
            index.root.display().to_string(),
            index.time,
            index.nodes[0].size,
            index.nodes.len() - 1,
            index.skipped,
            bytes
        ],
    )
    .map_err(err)?;
    tx.execute(
        "DELETE FROM scans WHERE id NOT IN (SELECT id FROM scans ORDER BY id DESC LIMIT 50)",
        [],
    )
    .map_err(err)?;
    tx.execute("UPDATE scans SET tree=NULL WHERE id IN (SELECT id FROM (SELECT id,SUM(length(tree)) OVER (ORDER BY id DESC) AS bytes FROM scans) WHERE bytes>536870912)",[]).map_err(err)?;
    tx.commit().map_err(err)?;
    db.execute_batch("PRAGMA incremental_vacuum(4096)")
        .map_err(err)
}
pub fn record(app: &tauri::AppHandle, index: &mut Index, cancel: &Cancel) -> Result<()> {
    let mut db = open(app)?;
    if !enabled(&db)? {
        return Ok(());
    }
    if index.skipped == 0 {
        let week = index.time.saturating_sub(7 * 86400);
        let prior = match previous(&db, &index.root, week) {
            Ok(Some(prior)) if week - prior.time < 86400 => Some(prior),
            _ => previous(&db, &index.root, index.time).unwrap_or(None),
        };
        if let Some(prior) = prior {
            compare(index, &prior)
        }
    }
    check(cancel)?;
    store(&mut db, index, cancel)
}
#[tauri::command]
pub async fn open_snapshot(app: tauri::AppHandle, id: i64, run: String) -> Result<()> {
    let token = app.state::<Scans>().begin(run)?;
    work(move || {
        let db = open(&app)?;
        let blob = db
            .query_row(
                "SELECT tree FROM scans WHERE id=? AND tree IS NOT NULL",
                [id],
                |r| r.get::<_, Vec<u8>>(0),
            )
            .map_err(err)?;
        let mut index = unpack(&blob)?;
        index.readonly = true;
        index.engine = "snapshot".into();
        if let Some(prior) = previous(&db, &index.root, index.time.saturating_sub(1))? {
            compare(&mut index, &prior)
        }
        app.state::<Scans>().publish(&token, index)
    })
    .await
}
#[derive(Serialize)]
pub struct History {
    entries: Vec<HistoryEntry>,
    enabled: bool,
    watches: Vec<(String, u64)>,
}
#[tauri::command]
pub async fn get_history(app: tauri::AppHandle) -> Result<History> {
    work(move||{
    let db=open(&app)?;
    let mut stmt=db.prepare("SELECT id,path,created,size,count,skipped,tree IS NOT NULL,CASE WHEN skipped=0 AND lag(skipped) OVER w=0 THEN size-lag(size) OVER w END FROM scans WINDOW w AS (PARTITION BY path ORDER BY id) ORDER BY id DESC").map_err(err)?;
    let entries=stmt.query_map([],|r|Ok(HistoryEntry{id:r.get(0)?,path:r.get(1)?,scanned_at:r.get(2)?,total_bytes:r.get(3)?,item_count:r.get(4)?,skipped:r.get(5)?,cached:r.get(6)?,growth:r.get(7)?})).map_err(err)?.collect::<rusqlite::Result<_>>().map_err(err)?;
    let watches=db.prepare("SELECT path,threshold FROM watches").map_err(err)?.query_map([],|r|Ok((r.get(0)?,r.get(1)?))).map_err(err)?.collect::<rusqlite::Result<_>>().map_err(err)?;
    Ok(History{entries,enabled:enabled(&db)?,watches})
 }).await
}
#[tauri::command]
pub async fn manage_history(
    app: tauri::AppHandle,
    action: String,
    id: Option<i64>,
    path: Option<String>,
    threshold: Option<u64>,
) -> Result<()> {
    work(move||{
    let db=open(&app)?;
    match action.as_str(){
        "clear"=>{db.execute_batch("DELETE FROM scans; DELETE FROM watches; VACUUM;").map_err(err)?;}
        "remove"=>{db.execute("DELETE FROM scans WHERE id=?",[id.ok_or(tr("missingSnapshot"))?]).map_err(err)?;}
        "on"|"off"=>{db.execute("INSERT OR REPLACE INTO preferences VALUES('cache',?)",[action]).map_err(err)?;}
        "watch"=>{db.execute("INSERT OR REPLACE INTO watches(path,size,checked,threshold) SELECT path,size,created,? FROM scans WHERE id=? AND skipped=0",params![threshold.ok_or(tr("missingThreshold"))?,id.ok_or(tr("missingSnapshot"))?]).map_err(err)?;}
        "unwatch"=>{db.execute("DELETE FROM watches WHERE path=?",[path.ok_or(tr("missingPath"))?]).map_err(err)?;}
        _=>return Err(tr("unknown").into())
    }
    Ok(())
 }).await
}
#[tauri::command]
pub async fn monitor(app: tauri::AppHandle) -> Result<Vec<String>> {
    work(move || {
        let db = open(&app)?;
        let mut notes = vec![];
        let watches = db
            .prepare("SELECT path,size,threshold FROM watches WHERE checked<=?")
            .map_err(err)?
            .query_map([now().saturating_sub(86400)], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, u64>(1)?,
                    r.get::<_, u64>(2)?,
                ))
            })
            .map_err(err)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(err)?;
        for (path, size, threshold) in watches {
            let cancel = Cancel::default();
            let index = match native(Path::new(&path), &cancel, false, |_, _, _, _| {}) {
                Ok(i) if i.skipped == 0 => i,
                _ => {
                    notes.push(format!("{path} — {}", tr("growthFailed")));
                    continue;
                }
            };
            let current = index.nodes[0].size;
            if db
                .execute(
                    "UPDATE watches SET size=?,checked=? WHERE path=?",
                    params![current, now(), path],
                )
                .map_err(err)?
                == 0
            {
                continue;
            }
            if current.saturating_sub(size) >= threshold {
                let note = format!("{path} · +{:.2} GiB", (current - size) as f64 / 1073741824.);
                let _ = app
                    .notification()
                    .builder()
                    .title(tr("growthTitle"))
                    .body(&note)
                    .show();
                notes.push(note)
            }
        }
        Ok(notes)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snapshots() {
        let mut db = Connection::open_in_memory().unwrap();
        schema(&db).unwrap();
        let mut i = Index {
            root: "example".into(),
            time: 1,
            ..Default::default()
        };
        i.nodes.push(Node {
            dir: true,
            ..Default::default()
        });
        i.nodes.push(Node {
            name: "a".into(),
            size: 30,
            ..Default::default()
        });
        i.finish().unwrap();
        store(&mut db, &i, &Cancel::default()).unwrap();
        i.nodes[1].size = 55;
        i.time = 2;
        i.finish().unwrap();
        let old = previous(&db, &i.root, 1).unwrap().unwrap();
        compare(&mut i, &old);
        assert_eq!(i.nodes[1].delta, Some(25));
        assert_eq!(i.nodes[0].delta, Some(25));
        store(&mut db, &i, &Cancel::default()).unwrap();
        assert_eq!(
            previous(&db, &i.root, 1).unwrap().unwrap().nodes[0].size,
            30
        );
    }
}
