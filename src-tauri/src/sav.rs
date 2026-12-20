use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn zlib_decode(b: &[u8]) -> Result<Vec<u8>, String> {
    let mut z = ZlibDecoder::new(b);
    let mut out = Vec::new();
    z.read_to_end(&mut out)
        .map_err(|e| format!("zlib 解压失败：{}", e))?;
    Ok(out)
}

fn zlib_encode(b: &[u8]) -> Result<Vec<u8>, String> {
    let mut e = ZlibEncoder::new(Vec::new(), Compression::default());
    e.write_all(b).map_err(|e| e.to_string())?;
    e.finish().map_err(|e| e.to_string())
}

/// 解出 gvas 明文。PlZ 用内置 zlib；PlM（Oodle）交给随包的 ooz.exe。
pub fn decompress(path: &Path, ooz: &Path) -> Result<Vec<u8>, String> {
    let d = fs::read(path).map_err(|e| format!("读取 {} 失败：{}", path.display(), e))?;
    if d.len() < 12 {
        return Err("文件太小，不像存档".into());
    }
    let us = u32::from_le_bytes(d[0..4].try_into().unwrap()) as usize;
    let magic = &d[8..11];

    let out = match magic {
        b"PlZ" => {
            let inner = zlib_decode(&d[12..])?;
            zlib_decode(&inner)?
        }
        b"PlM" => {
            if !ooz.exists() {
                return Err(format!("缺少解压组件 ooz.exe：{}", ooz.display()));
            }
            let td = std::env::temp_dir();
            let tag = format!("{}_{}", std::process::id(), nanos());
            let tin = td.join(format!("pal_in_{}.bin", tag));
            let tout = td.join(format!("pal_out_{}.gvas", tag));
            let mut buf = Vec::with_capacity(d.len() + 8);
            buf.extend_from_slice(&(us as u64).to_le_bytes());
            buf.extend_from_slice(&d[12..]);
            fs::write(&tin, &buf).map_err(|e| format!("写临时文件失败：{}", e))?;

            let mut cmd = Command::new(ooz);
            cmd.args(["-d", "-f", "-q"]).arg(&tin).arg(&tout);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            let st = cmd.output().map_err(|e| format!("调用 ooz 失败：{}", e))?;
            if !st.status.success() {
                let msg: String = String::from_utf8_lossy(&st.stderr).chars().take(200).collect();
                let _ = fs::remove_file(&tin);
                return Err(format!("Oodle 解压失败：{}", msg));
            }
            let b = fs::read(&tout).map_err(|e| format!("读取解压结果失败：{}", e))?;
            let _ = fs::remove_file(&tin);
            let _ = fs::remove_file(&tout);
            b
        }
        b"CNK" => return Err("这是 CNK 分块存档（新版格式），暂不支持".into()),
        _ => {
            return Err(format!(
                "未知存档格式：{:?}",
                String::from_utf8_lossy(magic)
            ))
        }
    };

    if out.len() != us {
        return Err(format!("解压长度不符 {} != {}", out.len(), us));
    }
    Ok(out)
}

/// 打包成 PlZ（双层 zlib）—— 游戏本体可正常读取，也是社区工具的通用做法。
pub fn compress_plz(buf: &[u8]) -> Result<Vec<u8>, String> {
    let inner = zlib_encode(buf)?;
    let outer = zlib_encode(&inner)?;
    let mut out = Vec::with_capacity(outer.len() + 12);
    out.extend_from_slice(&(buf.len() as u32).to_le_bytes());
    out.extend_from_slice(&(inner.len() as u32).to_le_bytes());
    out.extend_from_slice(b"PlZ");
    out.push(50);
    out.extend_from_slice(&outer);
    Ok(out)
}

pub struct Edit {
    pub offset: usize,
    pub old_count: i32,
    pub static_id: String,
    pub new_count: i32,
}

/// 在原 buffer 上就地改 count，校验不通过就整体拒绝。
pub fn apply_edits(buf: &mut [u8], edits: &[Edit]) -> Result<usize, String> {
    // 先全部校验，避免改一半
    for e in edits {
        if e.offset + 8 > buf.len() {
            return Err(format!("偏移越界：{}", e.offset));
        }
        let old = i32::from_le_bytes(buf[e.offset..e.offset + 4].try_into().unwrap());
        if old != e.old_count {
            return Err(format!(
                "存档已被游戏更新（{} 槽位原来 {} 个，现在 {} 个），请重新加载",
                e.static_id, e.old_count, old
            ));
        }
        let slen = i32::from_le_bytes(buf[e.offset + 4..e.offset + 8].try_into().unwrap());
        if !(1..=80).contains(&slen) {
            return Err(format!("槽位数据异常（字符串长度 {}）", slen));
        }
        let start = e.offset + 8;
        let end = start + slen as usize - 1;
        if end > buf.len() {
            return Err("槽位数据越界".into());
        }
        let sid = String::from_utf8_lossy(&buf[start..end]).into_owned();
        if sid != e.static_id {
            return Err(format!("物品不匹配：期望 {}，实际 {}", e.static_id, sid));
        }
    }
    for e in edits {
        if e.new_count < 0 {
            return Err("数量不能为负".into());
        }
        buf[e.offset..e.offset + 4].copy_from_slice(&e.new_count.to_le_bytes());
    }
    Ok(edits.len())
}

/// 备份 + 原子写入
pub fn write_save(level: &Path, buf: &[u8], backup_dir: &Path) -> Result<PathBuf, String> {
    let data = compress_plz(buf)?;
    fs::create_dir_all(backup_dir).map_err(|e| format!("创建备份目录失败：{}", e))?;
    let bak = backup_dir.join(format!("Level_{}.sav", timestamp()));
    fs::copy(level, &bak).map_err(|e| format!("备份原档失败：{}", e))?;

    let tmp = level.with_extension("tmp");
    fs::write(&tmp, &data).map_err(|e| format!("写临时文件失败：{}", e))?;
    fs::rename(&tmp, level).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("替换存档失败（游戏是否在运行？）：{}", e)
    })?;
    Ok(bak)
}

pub fn game_running() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq Palworld-Win64-Shipping.exe", "/NH"])
            .creation_flags(0x0800_0000)
            .output();
        if let Ok(o) = out {
            return String::from_utf8_lossy(&o.stdout).contains("Palworld");
        }
        false
    }
    #[cfg(not(windows))]
    false
}

fn nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// UTC+8 的 yyyymmdd_HHMMSS
fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
        + 8 * 3600;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (h, mi, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Howard Hinnant 的 civil_from_days
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}{:02}{:02}_{:02}{:02}{:02}", y, m, d, h, mi, s)
}

pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|x| x.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}
