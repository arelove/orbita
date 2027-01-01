use crate::scan::*;
use std::io::{BufWriter, Write};
use tauri_plugin_dialog::DialogExt;

fn cell(s: &str) -> String {
    let prefix = if s.starts_with(['=', '+', '-', '@', '\t', '\r', '\n']) {
        "'"
    } else {
        ""
    };
    format!("\"{prefix}{}\"", s.replace('"', "\"\""))
}
fn write_tree(index: &Index, id: Id, out: &mut impl Write) -> std::io::Result<()> {
    let n = &index.nodes[id];
    write!(
        out,
        "{{\"name\":{},\"path\":{},\"sizeBytes\":{},\"isDirectory\":{},\"children\":[",
        serde_json::json!(n.name),
        serde_json::json!(index.path(id).display().to_string()),
        n.size,
        n.dir
    )?;
    for (pos, &child) in n.children.iter().enumerate() {
        if pos > 0 {
            out.write_all(b",")?
        }
        write_tree(index, child, out)?;
    }
    out.write_all(b"]}")
}
fn export(index: &Index, json: bool, file: std::fs::File) -> std::io::Result<()> {
    let mut out = BufWriter::new(file);
    if json {
        write_tree(index, 0, &mut out)?
    } else {
        writeln!(out, "path,name,type,size_bytes,size_human")?;
        for (i, n) in index.nodes.iter().enumerate() {
            writeln!(
                out,
                "{},{},{},{},{:.3} MiB",
                cell(&index.path(i).display().to_string()),
                cell(&n.name),
                if n.dir { "directory" } else { "file" },
                n.size,
                n.size as f64 / 1048576.
            )?;
        }
    }
    out.flush()
}
#[tauri::command]
pub async fn export_scan(
    app: tauri::AppHandle,
    state: tauri::State<'_, Scans>,
    run: String,
    json: bool,
) -> Result<bool, String> {
    let index = state.get(&run)?;
    work(move || {
        let format = if json { "json" } else { "csv" };
        let Some(dest) = app
            .dialog()
            .file()
            .add_filter(format, &[format])
            .set_file_name(format!("orbita-{}.{format}", index.time))
            .blocking_save_file()
        else {
            return Ok(false);
        };
        let path = dest.into_path().map_err(|e| e.to_string())?;
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        export(&index, json, file).map_err(|e| e.to_string())?;
        Ok(true)
    })
    .await
}
