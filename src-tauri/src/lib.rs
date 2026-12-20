mod gvas;
mod sav;
mod worlds;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::Manager;

#[derive(Serialize)]
struct ItemEntry {
    offset: u64,
    player: String,
    container_label: String,
    container_id: String,
    slot: i32,
    static_id: String,
    count: i32,
}

#[derive(Serialize)]
struct LoadResult {
    items: Vec<ItemEntry>,
    meta: worlds::WorldInfo,
    game_running: bool,
    warnings: Vec<String>,
}

#[derive(Serialize)]
struct SaveResult {
    changed: usize,
    backup: String,
}

#[derive(Deserialize)]
struct EditDto {
    offset: usize,
    old_count: i32,
    static_id: String,
    new_count: i32,
}

fn resolve_ooz(app: &tauri::AppHandle) -> PathBuf {
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Ok(p) = app
        .path()
        .resolve("resources/ooz.exe", tauri::path::BaseDirectory::Resource)
    {
        cands.push(p);
    }
    if let Ok(p) = app.path().resource_dir() {
        cands.push(p.join("resources").join("ooz.exe"));
        cands.push(p.join("ooz.exe"));
    }
    if cfg!(debug_assertions) {
        cands.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join("ooz.exe"));
    }
    cands.push(sav::exe_dir().join("ooz.exe"));
    cands.push(sav::exe_dir().join("resources").join("ooz.exe"));
    for c in &cands {
        if c.exists() {
            return c.clone();
        }
    }
    cands.remove(0)
}

#[tauri::command]
fn list_worlds(app: tauri::AppHandle) -> Result<Vec<worlds::WorldInfo>, String> {
    Ok(worlds::list(&resolve_ooz(&app)))
}

/// 扫描用户指定的目录（可以是世界目录本身，也可以是它的上级）
#[tauri::command]
fn scan_dir(app: tauri::AppHandle, path: String) -> Result<Vec<worlds::WorldInfo>, String> {
    let p = PathBuf::from(&path);
    if !p.exists() {
        return Err(format!("找不到目录：{}", path));
    }
    let found = worlds::scan(&p, &resolve_ooz(&app));
    if found.is_empty() {
        return Err("这个目录里没有存档（找不到 Level.sav）".into());
    }
    Ok(found)
}

/// 打开系统文件夹选择框
#[tauri::command]
fn pick_dir() -> Option<String> {
    rfd::FileDialog::new()
        .set_title("选择存档文件夹（包含 Level.sav 的世界目录）")
        .pick_folder()
        .map(|p| p.to_string_lossy().into_owned())
}

/// 在资源管理器里打开目录
#[tauri::command]
fn reveal(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    let target = if p.is_dir() {
        p
    } else {
        p.parent().map(|x| x.to_path_buf()).unwrap_or(p)
    };
    std::process::Command::new("explorer")
        .arg(target)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn load_items(app: tauri::AppHandle, dir: String) -> Result<LoadResult, String> {
    let d = PathBuf::from(&dir);
    let ooz = resolve_ooz(&app);
    let level = d.join("Level.sav");
    if !level.exists() {
        return Err("这个目录里没有 Level.sav".into());
    }
    let buf = sav::decompress(&level, &ooz)?;
    let hits = gvas::scan(&buf)?;
    let nicks = gvas::nicknames(&buf);
    let info = worlds::info_for(&d, &ooz, false);
    let host = info.host.clone();
    let cmap = worlds::player_containers(&d, &ooz, &host, &nicks);

    let mut warnings: Vec<String> = Vec::new();
    let mut items = Vec::with_capacity(hits.len());
    for h in hits {
        let (player, label) = match cmap.get(&h.container_id) {
            Some((p, l)) => (p.clone(), l.clone()),
            None => (
                "其它容器".to_string(),
                format!(
                    "容器 {}",
                    &h.container_id[..8.min(h.container_id.len())]
                ),
            ),
        };
        items.push(ItemEntry {
            offset: h.offset as u64,
            player,
            container_label: label,
            container_id: h.container_id,
            slot: h.slot_index,
            static_id: h.static_id,
            count: h.count,
        });
    }
    if items.is_empty() {
        warnings.push("没有解析到任何物品槽，存档格式可能变了，请反馈".into());
    }

    Ok(LoadResult {
        items,
        meta: info,
        game_running: sav::game_running(),
        warnings,
    })
}

#[tauri::command]
fn save_world(
    app: tauri::AppHandle,
    dir: String,
    edits: Vec<EditDto>,
) -> Result<SaveResult, String> {
    let d = PathBuf::from(&dir);
    let level = d.join("Level.sav");
    let ooz = resolve_ooz(&app);
    let mut buf = sav::decompress(&level, &ooz)?;

    let list: Vec<sav::Edit> = edits
        .into_iter()
        .map(|e| sav::Edit {
            offset: e.offset,
            old_count: e.old_count,
            static_id: e.static_id,
            new_count: e.new_count,
        })
        .collect();

    let changed = sav::apply_edits(&mut buf, &list)?;
    let backups = sav::exe_dir().join("backups");
    let bak = sav::write_save(&level, &buf, &backups)?;
    Ok(SaveResult {
        changed,
        backup: bak.to_string_lossy().into_owned(),
    })
}

/// 命令行自检：pal-save-editor --scan <世界目录>
pub fn cli_scan(dir: &str) {
    let d = PathBuf::from(dir);
    let ooz = if cfg!(debug_assertions) {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join("ooz.exe")
    } else {
        sav::exe_dir().join("ooz.exe")
    };
    let level = d.join("Level.sav");
    let scan = sav::decompress(&level, &ooz).and_then(|b| {
        let hits = gvas::scan(&b)?;
        let nicks = gvas::nicknames(&b);
        Ok((hits, nicks))
    });
    match scan {
        Ok((hits, nicks)) => {
            let (w, host, lv, day) = worlds::read_meta(&d, &ooz);
            let cmap = worlds::player_containers(&d, &ooz, &host, &nicks);
            eprintln!("昵称表: {:?}", nicks);
            eprintln!(
                "世界 {} · {} Lv{} 第{}天 ｜ 槽位 {} 个 ｜ 玩家容器映射 {} 个",
                w,
                host,
                lv,
                day,
                hits.len(),
                cmap.len()
            );
            let mut rows: Vec<serde_json::Value> = Vec::new();
            for h in hits {
                let (player, label) = cmap
                    .get(&h.container_id)
                    .cloned()
                    .unwrap_or(("其它容器".into(), "?".into()));
                rows.push(serde_json::json!({
                    "cid": h.container_id,
                    "player": player,
                    "label": label,
                    "slot": h.slot_index,
                    "id": h.static_id,
                    "count": h.count,
                    "offset": h.offset,
                }));
            }
            println!("{}", serde_json::to_string_pretty(&rows).unwrap());
        }
        Err(e) => println!("ERROR: {}", e),
    }
}

/// 命令行自检：pal-save-editor --patch <世界目录> <offset> <旧数量> <新数量> <物品ID>
pub fn cli_patch(dir: &str, offset: usize, old: i32, new: i32, sid: &str) {
    let d = PathBuf::from(dir);
    let level = d.join("Level.sav");
    let ooz = if cfg!(debug_assertions) {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join("ooz.exe")
    } else {
        sav::exe_dir().join("ooz.exe")
    };
    let mut buf = match sav::decompress(&level, &ooz) {
        Ok(b) => b,
        Err(e) => return println!("ERROR decompress: {}", e),
    };
    let before = buf.clone();
    let edits = vec![sav::Edit {
        offset,
        old_count: old,
        static_id: sid.to_string(),
        new_count: new,
    }];
    match sav::apply_edits(&mut buf, &edits) {
        Ok(n) => {
            let diff: Vec<usize> = (0..buf.len()).filter(|i| before[*i] != buf[*i]).collect();
            println!("改动 {} 处，字节差异 {:?}", n, &diff[..diff.len().min(12)]);
            match sav::write_save(&level, &buf, &sav::exe_dir().join("backups")) {
                Ok(b) => println!("写回成功，备份 {}", b.display()),
                Err(e) => println!("写回失败: {}", e),
            }
        }
        Err(e) => println!("ERROR apply: {}", e),
    }
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            list_worlds,
            scan_dir,
            pick_dir,
            reveal,
            load_items,
            save_world
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
