use crate::gvas::{guid_str, skip_value, R};
use crate::sav;
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Serialize, Clone, Default)]
pub struct WorldInfo {
    pub dir: String,
    /// 存档唯一 ID（Steam 存档就是世界文件夹名那个 GUID）
    pub id: String,
    pub world: String,
    pub host: String,
    pub level: i32,
    pub day: i32,
    pub mtime: u64,
    pub size: u64,
    pub players: usize,
    /// 是否来自用户手动添加的目录
    pub custom: bool,
}

pub const CONTAINER_LABELS: &[(&str, &str)] = &[
    ("CommonContainerId", "背包"),
    ("DropSlotContainerId", "丢弃栏"),
    ("EssentialContainerId", "关键物品"),
    ("WeaponLoadOutContainerId", "武器栏"),
    ("PlayerEquipArmorContainerId", "护甲栏"),
    ("FoodEquipContainerId", "食物栏"),
];

pub fn root() -> Option<PathBuf> {
    std::env::var("LOCALAPPDATA")
        .ok()
        .map(|p| PathBuf::from(p).join("Pal").join("Saved").join("SaveGames"))
}

fn play_time(level: &Path) -> u64 {
    fs::metadata(level)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 读取单个世界目录的完整信息
pub fn info_for(dir: &Path, ooz: &Path, custom: bool) -> WorldInfo {
    let level = dir.join("Level.sav");
    let size = fs::metadata(&level).map(|m| m.len()).unwrap_or(0);
    let players = fs::read_dir(dir.join("Players"))
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    let n = e.file_name().to_string_lossy().to_string();
                    n.ends_with(".sav") && !n.ends_with("_dps.sav") && !n.starts_with(".")
                })
                .count()
        })
        .unwrap_or(0);
    let meta = read_meta(dir, ooz);
    WorldInfo {
        dir: dir.to_string_lossy().into_owned(),
        id: dir
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        world: meta.0,
        host: meta.1,
        level: meta.2,
        day: meta.3,
        mtime: play_time(&level),
        size,
        players,
        custom,
    }
}

pub fn list(ooz: &Path) -> Vec<WorldInfo> {
    let mut out = Vec::new();
    let Some(base) = root() else { return out };
    let Ok(steam_dirs) = fs::read_dir(&base) else {
        return out;
    };
    for steam in steam_dirs.flatten() {
        let Ok(worlds) = fs::read_dir(steam.path()) else {
            continue;
        };
        for w in worlds.flatten() {
            let dir = w.path();
            if !dir.join("Level.sav").exists() {
                continue;
            }
            out.push(info_for(&dir, ooz, false));
        }
    }
    out.sort_by(|a, b| b.mtime.cmp(&a.mtime));
    out
}

/// 扫描用户手动指定的目录：目录本身是世界，或它的子目录 / 孙目录是世界
pub fn scan(base: &Path, ooz: &Path) -> Vec<WorldInfo> {
    let mut out = Vec::new();
    if base.join("Level.sav").exists() {
        out.push(info_for(base, ooz, true));
    } else {
        let Ok(level1) = fs::read_dir(base) else {
            return out;
        };
        for a in level1.flatten() {
            let pa = a.path();
            if !pa.is_dir() {
                continue;
            }
            if pa.join("Level.sav").exists() {
                out.push(info_for(&pa, ooz, true));
                continue;
            }
            let Ok(level2) = fs::read_dir(&pa) else {
                continue;
            };
            for b in level2.flatten() {
                let pb = b.path();
                if pb.is_dir() && pb.join("Level.sav").exists() {
                    out.push(info_for(&pb, ooz, true));
                }
            }
        }
    }
    out.sort_by(|a, b| b.mtime.cmp(&a.mtime));
    out.dedup_by(|a, b| a.dir == b.dir);
    out
}

pub fn read_meta(dir: &Path, ooz: &Path) -> (String, String, i32, i32) {
    let mut m = WorldInfo::default();
    let Ok(buf) = sav::decompress(&dir.join("LevelMeta.sav"), ooz) else {
        return ("?".into(), "?".into(), 0, 0);
    };
    let mut r = R::new(&buf);
    if crate::gvas::skip_header(&mut r).is_err() {
        return ("?".into(), "?".into(), 0, 0);
    }
    loop {
        let Ok(name) = r.fstr() else { break };
        if name == "None" {
            break;
        }
        let Ok(ty) = r.fstr() else { break };
        let Ok(size) = r.u64() else { break };
        if name == "SaveData" && ty == "StructProperty" {
            let _ = r.fstr();
            let _ = r.skip(16);
            let _ = r.opt_guid();
            loop {
                let Ok(n) = r.fstr() else { break };
                if n == "None" {
                    break;
                }
                let Ok(t) = r.fstr() else { break };
                let Ok(s) = r.u64() else { break };
                match t.as_str() {
                    "StrProperty" => {
                        let _ = r.opt_guid();
                        if let Ok(v) = r.fstr() {
                            match n.as_str() {
                                "WorldName" => m.world = v,
                                "HostPlayerName" => m.host = v,
                                _ => {}
                            }
                        }
                    }
                    "IntProperty" => {
                        let _ = r.opt_guid();
                        if let Ok(v) = r.i32() {
                            match n.as_str() {
                                "HostPlayerLevel" => m.level = v,
                                "InGameDay" => m.day = v,
                                _ => {}
                            }
                        }
                    }
                    _ => {
                        let _ = skip_value(&mut r, &t, s);
                    }
                }
            }
        } else {
            let _ = skip_value(&mut r, &ty, size);
        }
    }
    if m.world.is_empty() {
        m.world = "未命名世界".into();
    }
    (m.world, m.host, m.level, m.day)
}

/// 容器 GUID -> (玩家名, 容器名)
/// nicknames: UID（去横线小写）-> 昵称，来自 Level.sav 的角色参数表
pub fn player_containers(
    dir: &Path,
    ooz: &Path,
    host: &str,
    nicknames: &HashMap<String, String>,
) -> HashMap<String, (String, String)> {
    let mut map: HashMap<String, (String, String)> = HashMap::new();
    let pdir = dir.join("Players");
    let Ok(entries) = fs::read_dir(&pdir) else {
        return map;
    };
    for e in entries.flatten() {
        let p = e.path();
        let fname = p.file_name().and_then(|x| x.to_str()).unwrap_or("");
        if !fname.ends_with(".sav") || fname.ends_with("_dps.sav") {
            continue;
        }
        let Ok(buf) = sav::decompress(&p, ooz) else {
            continue;
        };
        let mut r = R::new(&buf);
        if crate::gvas::skip_header(&mut r).is_err() {
            continue;
        }
        let mut uid = String::new();
        let mut found: Vec<(String, String)> = Vec::new();

        loop {
            let Ok(name) = r.fstr() else { break };
            if name == "None" {
                break;
            }
            let Ok(ty) = r.fstr() else { break };
            let Ok(size) = r.u64() else { break };
            if name != "SaveData" || ty != "StructProperty" {
                let _ = skip_value(&mut r, &ty, size);
                continue;
            }
            let _ = r.fstr();
            let _ = r.skip(16);
            let _ = r.opt_guid();
            let end = r.p + size as usize;
            loop {
                let Ok(n) = r.fstr() else { break };
                if n == "None" {
                    break;
                }
                let Ok(t) = r.fstr() else { break };
                let Ok(s) = r.u64() else { break };
                match (n.as_str(), t.as_str()) {
                    ("PlayerUId", "StructProperty") => {
                        let _ = r.fstr();
                        let _ = r.skip(16);
                        let _ = r.opt_guid();
                        if let Ok(g) = r.guid() {
                            uid = guid_str(&g);
                        }
                    }
                    ("InventoryInfo", "StructProperty") => {
                        let _ = r.fstr();
                        let _ = r.skip(16);
                        let _ = r.opt_guid();
                        let iend = r.p + s as usize;
                        loop {
                            let Ok(field) = r.fstr() else { break };
                            if field == "None" {
                                break;
                            }
                            let Ok(ft) = r.fstr() else { break };
                            let Ok(fs_) = r.u64() else { break };
                            if ft == "StructProperty" {
                                if let Some(cid) = container_id_of(&mut r, fs_) {
                                    if let Some((_, label)) =
                                        CONTAINER_LABELS.iter().find(|(k, _)| *k == field)
                                    {
                                        found.push((cid, label.to_string()));
                                    }
                                }
                            } else {
                                let _ = skip_value(&mut r, &ft, fs_);
                            }
                        }
                        if r.p != iend {
                            r.p = iend.min(r.d.len());
                        }
                    }
                    ("PalStorageContainerId", "StructProperty") => {
                        if let Some(cid) = container_id_of(&mut r, s) {
                            found.push((cid, "帕鲁终端仓库".into()));
                        }
                    }
                    _ => {
                        let _ = skip_value(&mut r, &t, s);
                    }
                }
            }
            if r.p != end {
                r.p = end.min(r.d.len());
            }
        }

        // 存档文件名就是玩家 UID（UE 字节序），0000...0001 恒为主机玩家
        let is_host = fname.starts_with("0000000000000000") || uid.ends_with("0001");
        let player = if is_host {
            if host.is_empty() {
                "主机玩家".to_string()
            } else {
                host.to_string()
            }
        } else {
            // 文件名就是 UID（大写十六进制、无横线），拿它去角色表里换真实昵称
            let key = fname.trim_end_matches(".sav").to_lowercase();
            match nicknames.get(&key) {
                Some(n) if !n.trim().is_empty() => n.clone(),
                _ => format!("玩家 {}", &fname[..8.min(fname.len())]),
            }
        };
        for (cid, label) in found {
            map.entry(cid).or_insert((player.clone(), label));
        }
    }
    map
}

/// 读一个 PalContainerId（tagged 结构体，内含 ID: Guid）
fn container_id_of(r: &mut R, size: u64) -> Option<String> {
    let _ = r.fstr().ok()?; // PalContainerId
    let _ = r.skip(16).ok()?;
    let _ = r.opt_guid().ok()?;
    let end = r.p + size as usize;
    let mut id = None;
    loop {
        let n = r.fstr().ok()?;
        if n == "None" {
            break;
        }
        let t = r.fstr().ok()?;
        let s = r.u64().ok()?;
        if n == "ID" && t == "StructProperty" {
            let _ = r.fstr().ok()?;
            let _ = r.skip(16).ok()?;
            let _ = r.opt_guid().ok()?;
            let g = r.guid().ok()?;
            id = Some(guid_str(&g));
        } else {
            skip_value(r, &t, s).ok()?;
        }
    }
    if r.p != end {
        r.p = end.min(r.d.len());
    }
    id
}
