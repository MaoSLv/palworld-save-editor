// GVAS（UE4/UE5 存档序列化格式）轻量读取器
// 只做「定位物品槽里的 count 字段」，不做完整反序列化；所有跳过的属性按 tag 里的 size 对齐。

pub type RR<T> = Result<T, String>;

pub struct SlotHit {
    pub container_id: String,
    pub offset: usize, // count 字段在整份 gvas 中的绝对偏移
    pub slot_index: i32,
    pub count: i32,
    pub static_id: String,
}

pub struct R<'a> {
    pub d: &'a [u8],
    pub p: usize,
}

impl<'a> R<'a> {
    pub fn new(d: &'a [u8]) -> Self {
        R { d, p: 0 }
    }
    fn need(&self, n: usize) -> RR<()> {
        if self.p + n <= self.d.len() {
            Ok(())
        } else {
            Err(format!("读取越界 {} + {} > {}", self.p, n, self.d.len()))
        }
    }
    pub fn u8(&mut self) -> RR<u8> {
        self.need(1)?;
        let v = self.d[self.p];
        self.p += 1;
        Ok(v)
    }
    pub fn i32(&mut self) -> RR<i32> {
        self.need(4)?;
        let v = i32::from_le_bytes(self.d[self.p..self.p + 4].try_into().unwrap());
        self.p += 4;
        Ok(v)
    }
    pub fn u32(&mut self) -> RR<u32> {
        self.need(4)?;
        let v = u32::from_le_bytes(self.d[self.p..self.p + 4].try_into().unwrap());
        self.p += 4;
        Ok(v)
    }
    pub fn u64(&mut self) -> RR<u64> {
        self.need(8)?;
        let v = u64::from_le_bytes(self.d[self.p..self.p + 8].try_into().unwrap());
        self.p += 8;
        Ok(v)
    }
    pub fn skip(&mut self, n: usize) -> RR<()> {
        self.need(n)?;
        self.p += n;
        Ok(())
    }
    pub fn fstr(&mut self) -> RR<String> {
        let n = self.i32()?;
        if n == 0 {
            return Ok(String::new());
        }
        if n > 0 {
            let n = n as usize;
            self.need(n)?;
            let b = &self.d[self.p..self.p + n];
            self.p += n;
            let s = if b.last() == Some(&0) { &b[..n - 1] } else { b };
            return Ok(String::from_utf8_lossy(s).into_owned());
        }
        // 负数长度 = UTF-16LE 字符串（中文昵称、世界名都会走这里）
        let units = (-n) as usize;
        self.need(units * 2)?;
        let b = &self.d[self.p..self.p + units * 2];
        self.p += units * 2;
        let mut v: Vec<u16> = Vec::with_capacity(units);
        for i in (0..b.len()).step_by(2) {
            v.push(u16::from_le_bytes([b[i], b[i + 1]]));
        }
        while v.last() == Some(&0) {
            v.pop();
        }
        Ok(String::from_utf16_lossy(&v))
    }
    pub fn guid(&mut self) -> RR<[u8; 16]> {
        self.need(16)?;
        let mut g = [0u8; 16];
        g.copy_from_slice(&self.d[self.p..self.p + 16]);
        self.p += 16;
        Ok(g)
    }
    pub fn opt_guid(&mut self) -> RR<()> {
        let f = self.u8()?;
        if f != 0 {
            self.skip(16)?;
        }
        Ok(())
    }
}

pub fn guid_str(b: &[u8; 16]) -> String {
    let h: Vec<String> = b.iter().map(|x| format!("{:02x}", x)).collect();
    format!(
        "{}-{}-{}-{}-{}",
        h[0..4].join(""),
        h[4..6].join(""),
        h[6..8].join(""),
        h[8..10].join(""),
        h[10..16].join("")
    )
}

pub fn skip_header(r: &mut R) -> RR<()> {
    let magic = r.u32()?;
    if magic != 0x5341_5647 {
        return Err(format!("不是 GVAS 数据（magic=0x{:08x}）", magic));
    }
    let ver = r.u32()?;
    if ver != 3 {
        return Err(format!("不支持的存档版本 {}", ver));
    }
    r.u32()?; // package_file_version_ue4
    r.u32()?; // package_file_version_ue5
    r.skip(6)?; // engine version major/minor/patch
    r.u32()?; // changelist
    r.fstr()?; // branch
    r.u32()?; // custom_version_format
    let n = r.u32()? as usize;
    r.skip(n * 20)?; // 每条 custom version = guid(16) + i32
    r.fstr()?; // save_game_class_name
    Ok(())
}

/// 遍历一段 tagged property 列表，直到 "None"。
pub fn each_prop<F>(r: &mut R, mut f: F) -> RR<()>
where
    F: FnMut(&mut R, &str, &str, u64) -> RR<()>,
{
    loop {
        let start = r.p;
        let name = r
            .fstr()
            .map_err(|e| format!("读属性名失败 @0x{:x}: {}", start, e))?;
        if name == "None" {
            return Ok(());
        }
        let ty = r
            .fstr()
            .map_err(|e| format!("读类型失败({}) @0x{:x}: {}", name, start, e))?;
        let size = r
            .u64()
            .map_err(|e| format!("读 size 失败({}) @0x{:x}: {}", name, start, e))?;
        if let Err(e) = f(r, &name, &ty, size) {
            return Err(format!(
                "{} ｜ 属性 {} (type={}, size={}, @0x{:x})",
                e, name, ty, size, start
            ));
        }
    }
}

pub fn skip_value(r: &mut R, ty: &str, size: u64) -> RR<()> {
    match ty {
        "BoolProperty" => {
            r.skip(1)?;
            r.opt_guid()?;
        }
        "ByteProperty" => {
            r.fstr()?;
            r.opt_guid()?;
            r.skip(size as usize)?;
        }
        "EnumProperty" => {
            r.fstr()?; // 枚举类型名
            r.opt_guid()?;
            r.skip(size as usize)?;
        }
        "StructProperty" => {
            let _st = r.fstr()?;
            r.skip(16)?;
            r.opt_guid()?;
            // 不管是二进制结构体（Guid/Vector…）还是 tagged 结构体，size 都是值区长度
            r.skip(size as usize)?;
        }
        "ArrayProperty" | "SetProperty" => {
            r.fstr()?;
            r.opt_guid()?;
            r.skip(size as usize)?;
        }
        "MapProperty" => {
            r.fstr()?;
            r.fstr()?;
            r.opt_guid()?;
            r.skip(size as usize)?;
        }
        _ => {
            // Int / Int64 / Float / Str / Name / Enum / UInt 系列
            r.opt_guid()?;
            r.skip(size as usize)?;
        }
    }
    Ok(())
}


/// 进入一个 StructProperty 的值区，返回 (结构体名, 末尾偏移)
pub fn enter_struct(r: &mut R, size: u64) -> RR<(String, usize)> {
    let st = r.fstr()?;
    r.skip(16)?; // struct_id
    r.opt_guid()?;
    let end = r.p + size as usize;
    Ok((st, end))
}

pub fn scan(buf: &[u8]) -> RR<Vec<SlotHit>> {
    let mut r = R::new(buf);
    skip_header(&mut r)?;
    let mut hits: Vec<SlotHit> = Vec::new();
    let mut found = false;

    each_prop(&mut r, |r, name, ty, size| {
        if name == "worldSaveData" && ty == "StructProperty" {
            found = true;
            let (_, end) = enter_struct(r, size)?;
            walk_world(r, &mut hits)?;
            if r.p != end {
                // 兜底对齐，避免后续属性错位
                r.p = end.min(r.d.len());
            }
            Ok(())
        } else {
            skip_value(r, ty, size)
        }
    })?;

    if !found {
        return Err("没有找到 worldSaveData，可能不是幻兽帕鲁的世界存档".into());
    }
    Ok(hits)
}

/// 角色（玩家/Pal）UID -> 昵称，取自 worldSaveData.CharacterSaveParameterMap
/// 键是 UID 的 guid 字符串（去横线、小写），值可以直接和 Players\*.sav 的文件名对上
pub fn nicknames(buf: &[u8]) -> std::collections::HashMap<String, String> {
    use std::collections::HashMap;
    let mut out: HashMap<String, String> = HashMap::new();
    let mut r = R::new(buf);
    if skip_header(&mut r).is_err() {
        return out;
    }
    let _ = each_prop(&mut r, |r, name, ty, size| {
        if name == "worldSaveData" && ty == "StructProperty" {
            let (_, end) = enter_struct(r, size)?;
            let _ = each_prop(r, |r, name, ty, size| {
                if name == "CharacterSaveParameterMap" && ty == "MapProperty" {
                    read_param_map(r, &mut out, size)
                } else {
                    skip_value(r, ty, size)
                }
            });
            r.p = end.min(r.d.len());
            Ok(())
        } else {
            skip_value(r, ty, size)
        }
    });
    out
}

fn read_param_map(
    r: &mut R,
    out: &mut std::collections::HashMap<String, String>,
    size: u64,
) -> RR<()> {
    let _kt = r.fstr()?;
    let _vt = r.fstr()?;
    r.opt_guid()?;
    let vstart = r.p;
    let _unknown = r.u32()?;
    let count = r.u32()?;
    for _ in 0..count {
        let mut uid = String::new();
        each_prop(r, |r, name, ty, size| {
            if name == "PlayerUId" && ty == "StructProperty" {
                let _ = r.fstr()?;
                r.skip(16)?;
                r.opt_guid()?;
                uid = uid_key(&r.guid()?);
                Ok(())
            } else {
                skip_value(r, ty, size)
            }
        })?;
        each_prop(r, |r, name, ty, size| {
            if name == "RawData" && ty == "ArrayProperty" {
                let _aty = r.fstr()?;
                r.opt_guid()?;
                let len = r.u32()? as usize;
                r.need(len)?;
                let start = r.p;
                if !uid.is_empty() {
                    if let Some(nick) = read_nickname(&r.d[start..start + len]) {
                        out.insert(uid.clone(), nick);
                    }
                }
                r.skip(len)
            } else {
                skip_value(r, ty, size)
            }
        })?;
    }
    if r.p != vstart + size as usize {
        r.p = (vstart + size as usize).min(r.d.len());
    }
    Ok(())
}

/// RawData 里是 character 数据：先有 SaveParameter 结构体，昵称在里面
fn read_nickname(b: &[u8]) -> Option<String> {
    let mut r = R::new(b);
    loop {
        let name = r.fstr().ok()?;
        if name == "None" {
            return None;
        }
        let ty = r.fstr().ok()?;
        let size = r.u64().ok()?;
        if name == "NickName" && ty == "StrProperty" {
            r.opt_guid().ok()?;
            return r.fstr().ok();
        }
        if name == "SaveParameter" && ty == "StructProperty" {
            let _st = r.fstr().ok()?;
            r.skip(16).ok()?;
            r.opt_guid().ok()?;
            let start = r.p;
            let end = (start + size as usize).min(r.d.len());
            if let Some(n) = read_nickname(&r.d[start..end]) {
                return Some(n);
            }
            r.p = end;
        } else {
            skip_value(&mut r, &ty, size).ok()?;
        }
    }
}

/// GVAS 里的 FGuid 存的是 4 个小端 u32，Players\*.sav 的文件名是它的大端十六进制写法
pub fn uid_key(g: &[u8; 16]) -> String {
    let mut s = String::with_capacity(32);
    for i in (0..16).step_by(4) {
        s.push_str(&format!(
            "{:02x}{:02x}{:02x}{:02x}",
            g[i + 3],
            g[i + 2],
            g[i + 1],
            g[i]
        ));
    }
    s
}

fn walk_world(r: &mut R, hits: &mut Vec<SlotHit>) -> RR<()> {
    each_prop(r, |r, name, ty, size| {
        if name == "ItemContainerSaveData" && ty == "MapProperty" {
            let _kt = r.fstr()?;
            let _vt = r.fstr()?;
            r.opt_guid()?;
            let vstart = r.p;
            let _unknown = r.u32()?;
            let count = r.u32()?;
            for i in 0..count {
                // map 的 key 是「带标签的结构体」，里面只有一个 ID: Guid
                let kpos = r.p;
                let cid = read_key_guid(r)
                    .map_err(|e| format!("第 {} 个容器 key 失败 @0x{:x}: {}", i, kpos, e))?;
                let vpos = r.p;
                let r2 = each_prop(r, |r, name, ty, size| {
                    if name == "Slots" && ty == "ArrayProperty" {
                        read_slots(r, &cid, hits, size)
                    } else {
                        skip_value(r, ty, size)
                    }
                });
                if let Err(e) = r2 {
                    return Err(format!("容器 {} 解析失败 @0x{:x}: {}", cid, vpos, e));
                }
            }
            if r.p != vstart + size as usize {
                r.p = (vstart + size as usize).min(r.d.len());
            }
            Ok(())
        } else {
            skip_value(r, ty, size)
        }
    })
}

fn read_key_guid(r: &mut R) -> RR<String> {
    let mut id = String::new();
    loop {
        let n = r.fstr()?;
        if n == "None" {
            break;
        }
        let t = r.fstr()?;
        let s = r.u64()?;
        if n == "ID" && t == "StructProperty" {
            let _ = r.fstr()?; // Guid
            r.skip(16)?; // struct_id
            r.opt_guid()?;
            let g = r.guid()?;
            id = guid_str(&g);
        } else {
            skip_value(r, &t, s)?;
        }
    }
    Ok(id)
}

fn read_slots(r: &mut R, cid: &str, hits: &mut Vec<SlotHit>, size: u64) -> RR<()> {
    let aty = r.fstr()?;
    r.opt_guid()?;
    let vstart = r.p;
    let vend = vstart + size as usize;
    let count = r.u32()?;
    if aty != "StructProperty" {
        r.p = vend.min(r.d.len());
        return Ok(());
    }
    // 数组头部：元素属性名/类型/size/结构体名/guid/1字节
    r.fstr()?;
    r.fstr()?;
    r.u64()?;
    r.fstr()?;
    r.skip(16)?;
    r.skip(1)?;
    let mut bad = 0usize;
    for _ in 0..count {
        each_prop(r, |r, name, ty, size| {
            if name == "RawData" && ty == "ArrayProperty" {
                let _rty = r.fstr()?;
                r.opt_guid()?;
                let n = r.u32()? as usize;
                r.need(n)?;
                let start = r.p;
                match parse_slot(&r.d[start..start + n]) {
                    Some((si, c, sid)) => hits.push(SlotHit {
                        container_id: cid.to_string(),
                        offset: start + 4,
                        slot_index: si,
                        count: c,
                        static_id: sid,
                    }),
                    None => bad += 1,
                }
                r.skip(n)
            } else {
                skip_value(r, ty, size)
            }
        })?;
    }
    let _ = bad;
    if r.p != vend {
        r.p = vend.min(r.d.len());
    }
    Ok(())
}

fn parse_slot(b: &[u8]) -> Option<(i32, i32, String)> {
    if b.len() < 12 + 32 {
        return None;
    }
    let slot_index = i32::from_le_bytes(b[0..4].try_into().ok()?);
    let count = i32::from_le_bytes(b[4..8].try_into().ok()?);
    let slen = i32::from_le_bytes(b[8..12].try_into().ok()?);
    if !(1..=80).contains(&slen) {
        return None;
    }
    let slen = slen as usize;
    if 12 + slen + 32 > b.len() {
        return None;
    }
    let raw = &b[12..12 + slen];
    if raw.last() != Some(&0) {
        return None;
    }
    let name = &raw[..slen - 1];
    if name.is_empty()
        || !name
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-' || *c == b'.')
    {
        return None;
    }
    if !(0..=999_999).contains(&count) {
        return None;
    }
    Some((slot_index, count, String::from_utf8_lossy(name).into_owned()))
}
