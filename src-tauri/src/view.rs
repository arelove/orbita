use crate::locale::tr;
use crate::{safety, scan::*};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Serialize, Clone)]
pub struct Item {
    pub id: Id,
    pub name: String,
    pub path: String,
    pub size: u64,
    pub dir: bool,
    pub stamp: u64,
    pub delta: Option<i64>,
    pub locked: bool,
}
impl Index {
    pub fn item(&self, id: Id) -> Item {
        let n = &self.nodes[id];
        let path = self.path(id);
        Item {
            id,
            name: n.name.clone(),
            path: path.display().to_string(),
            size: n.size,
            dir: n.dir,
            stamp: n.stamp,
            delta: n.delta,
            locked: n.locked || self.readonly || id == 0 || safety::protected(&path),
        }
    }
}
#[derive(Serialize)]
struct Slice {
    item: Option<Item>,
    size: u64,
    parts: Vec<u64>,
}
#[derive(Serialize)]
pub struct Page {
    crumbs: Vec<Item>,
    items: Vec<Item>,
    total: usize,
    slices: Vec<Slice>,
    engine: String,
    skipped: u64,
    errors: Vec<String>,
    count: usize,
    time: u64,
    readonly: bool,
    baseline: Option<u64>,
}
#[derive(Deserialize, Default)]
pub struct Query {
    pub folder: Id,
    pub offset: usize,
    pub text: String,
    pub min: u64,
    pub days: u64,
    pub kind: String,
}
pub fn slices_end(index: &Index, ids: &[Id], size: u64, cap: usize) -> usize {
    ids.iter()
        .take(cap)
        .take_while(|&&id| index.nodes[id].size > 0 && index.nodes[id].size >= size / 250)
        .count()
}
fn page(index: &Index, q: Query) -> Result<Page, String> {
    let folder = index
        .nodes
        .get(q.folder)
        .filter(|n| n.dir)
        .ok_or(tr("folderMissing"))?;
    let mut crumbs = vec![index.item(q.folder)];
    let mut id = q.folder;
    while id != 0 {
        id = index.nodes[id].parent;
        crumbs.push(index.item(id))
    }
    crumbs.reverse();
    let text = q.text.trim().to_lowercase();
    let search = !text.is_empty() || q.min > 0 || q.days > 0 || !q.kind.is_empty();
    let mut matches = Vec::new();
    let ids = if search {
        let before = now().saturating_sub(q.days.saturating_mul(86400)) * 1000;
        for (i, n) in index.nodes.iter().enumerate().skip(1) {
            if n.size < q.min
                || (q.days > 0 && (n.stamp == 0 || n.stamp > before))
                || (q.kind == "dir" && !n.dir)
                || (q.kind == "file" && n.dir)
            {
                continue;
            }
            if text.is_empty() || n.name.to_lowercase().contains(&text) {
                matches.push(i)
            }
        }
        let end = (q.offset.saturating_add(100)).min(matches.len());
        let by_size = |i: &usize| (std::cmp::Reverse(index.nodes[*i].size), *i);
        if end < matches.len() {
            matches.select_nth_unstable_by_key(end, by_size);
        }
        matches[..end].sort_unstable_by_key(by_size);
        &matches
    } else {
        &folder.children
    };
    let items = ids
        .iter()
        .skip(q.offset)
        .take(100)
        .map(|&id| index.item(id))
        .collect();
    let mut slices = vec![];
    let mut remaining = folder.size;
    for &i in folder
        .children
        .iter()
        .take(slices_end(index, &folder.children, folder.size, 32))
    {
        let n = &index.nodes[i];
        let mut parts: Vec<u64> = n
            .children
            .iter()
            .take(slices_end(index, &n.children, folder.size, 16))
            .map(|&j| index.nodes[j].size)
            .collect();
        let rest = n.size - parts.iter().sum::<u64>();
        if rest > 0 {
            parts.push(rest)
        }
        remaining -= n.size;
        slices.push(Slice {
            item: Some(index.item(i)),
            size: n.size,
            parts,
        })
    }
    if remaining > 0 {
        slices.push(Slice {
            item: None,
            size: remaining,
            parts: vec![remaining],
        })
    }
    Ok(Page {
        items,
        crumbs,
        slices,
        total: ids.len(),
        engine: index.engine.clone(),
        skipped: index.skipped,
        errors: index.errors.clone(),
        count: index.nodes.len() - 1,
        time: index.time,
        readonly: index.readonly,
        baseline: index.baseline,
    })
}
#[tauri::command]
pub async fn inspect(
    state: tauri::State<'_, Scans>,
    run: String,
    query: Query,
) -> Result<Page, String> {
    let index = state.get(&run)?;
    work(move || page(&index, query)).await
}

#[tauri::command]
pub async fn reveal(state: tauri::State<'_, Scans>, run: String, id: Id) -> Result<(), String> {
    let index = state.get(&run)?;
    if id >= index.nodes.len() {
        return Err(tr("itemMissing").into());
    }
    work(move || tauri_plugin_opener::reveal_item_in_dir(index.path(id)).map_err(|e| e.to_string()))
        .await
}
#[tauri::command]
pub async fn trash_items(
    state: tauri::State<'_, Scans>,
    run: String,
    ids: Vec<Id>,
) -> Result<Vec<String>, String> {
    let index = state.get(&run)?;
    if index.readonly
        || ids.contains(&0)
        || ids
            .iter()
            .any(|&i| i >= index.nodes.len() || index.nodes[i].locked)
    {
        return Err(tr("cannotTrash").into());
    }
    work(move || {
        let mut errors = vec![];
        let chosen: HashSet<_> = ids.into_iter().collect();
        for &id in &chosen {
            let n = &index.nodes[id];
            let mut p = n.parent;
            while p != 0 && !chosen.contains(&p) {
                p = index.nodes[p].parent
            }
            if p != 0 {
                continue;
            }
            let path = index.path(id);
            if let Err(e) = safety::validate(&index.root, &path, n.dir, n.size, n.stamp)
                .and_then(|_| trash::delete(&path).map_err(|e| e.to_string()))
            {
                errors.push(format!("{} — {e}", path.display()))
            }
        }
        Ok(errors)
    })
    .await
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aggregate_and_search() {
        let mut i = Index::default();
        i.nodes.push(Node {
            dir: true,
            ..Default::default()
        });
        for j in 1..=230 {
            i.nodes.push(Node {
                name: format!("file{j}.txt"),
                size: j,
                ..Default::default()
            })
        }
        i.finish().unwrap();
        let p = page(
            &i,
            Query {
                text: ".TXT".into(),
                offset: 100,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(p.total, 230);
        assert_eq!(p.items[0].size, 130);
        assert_eq!(
            p.slices.iter().map(|s| s.size).sum::<u64>(),
            i.nodes[0].size
        );
        assert!(p.slices.last().unwrap().item.is_none());
    }
}
