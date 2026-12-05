//! 磁盘占用语义：稀疏文件、APFS 克隆、硬链接与重复组释放估算。
//!
//! 对齐 Go `internal/core/diskusage`：只读，不删除；非 APFS/不支持克隆探测的
//! 平台 CloneKnown=false，估算退化为已分配大小口径，不报错也不静默省略。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FileUsage {
    pub path: String,
    #[serde(rename = "logicalBytes")]
    pub logical_bytes: i64,
    #[serde(rename = "allocatedBytes")]
    pub allocated_bytes: i64,
    #[serde(rename = "sparseRatio")]
    pub sparse_ratio: f64,
    pub sparse: bool,
    #[serde(rename = "cloneKnown")]
    pub clone_known: bool,
    #[serde(rename = "cloneId", skip_serializing_if = "is_zero_u64")]
    pub clone_id: u64,
    #[serde(rename = "cloneRefs", skip_serializing_if = "is_zero_u32")]
    pub clone_refs: u32,
    #[serde(rename = "privateBytes", skip_serializing_if = "is_zero_i64")]
    pub private_bytes: i64,
    #[serde(rename = "mayShareBlocks", skip_serializing_if = "is_false")]
    pub may_share: bool,
    #[serde(rename = "sharesAllBlocks", skip_serializing_if = "is_false")]
    pub shares_all: bool,
    #[serde(rename = "hardLinks")]
    pub hard_links: u64,
    pub dev: u64,
    pub inode: u64,
}

fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}
fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}
fn is_zero_i64(v: &i64) -> bool {
    *v == 0
}
fn is_false(v: &bool) -> bool {
    !*v
}

impl FileUsage {
    /// 计算与平台无关的派生字段。
    pub fn fill(&mut self) {
        if self.logical_bytes > 0 && self.allocated_bytes < self.logical_bytes {
            self.sparse_ratio = 1.0 - self.allocated_bytes as f64 / self.logical_bytes as f64;
        }
        let hole = self.logical_bytes.saturating_sub(self.allocated_bytes);
        self.sparse = self.sparse_ratio >= 0.10 && hole >= 1 << 20;
    }

    pub fn human_bytes(&self) -> String {
        human(self.logical_bytes)
    }
}

pub fn human(b: i64) -> String {
    const UNIT: i64 = 1024;
    if b < UNIT {
        return format!("{b}B");
    }
    let mut div = UNIT;
    let mut exp = 0usize;
    let mut n = b / UNIT;
    while n >= UNIT {
        div *= UNIT;
        exp += 1;
        n /= UNIT;
    }
    let units = ['K', 'M', 'G', 'T', 'P', 'E'];
    format!(
        "{:.1}{}",
        b as f64 / div as f64,
        units[exp.min(units.len() - 1)]
    )
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VolumeInfo {
    #[serde(rename = "fsType")]
    pub fs_type: String,
    #[serde(rename = "apfs")]
    pub apfs: bool,
    #[serde(rename = "cloneAware")]
    pub clone_aware: bool,
}

/// 读取路径的占用事实，不跟随符号链接。
pub fn probe(path: &Path) -> std::io::Result<FileUsage> {
    let meta = std::fs::symlink_metadata(path)?;
    let mut u = FileUsage {
        path: path.to_string_lossy().into_owned(),
        logical_bytes: meta.len() as i64,
        ..FileUsage::default()
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        u.allocated_bytes = (meta.blocks() as i64).saturating_mul(512);
        u.hard_links = meta.nlink();
        u.dev = meta.dev();
        u.inode = meta.ino();
    }
    #[cfg(not(unix))]
    {
        u.allocated_bytes = meta.len() as i64;
        u.hard_links = 1;
    }
    if meta.file_type().is_file() {
        #[cfg(target_os = "macos")]
        clone_attrs(path, &mut u);
    }
    u.fill();
    Ok(u)
}

/// 返回路径所在卷的信息。
pub fn volume(path: &Path) -> std::io::Result<VolumeInfo> {
    #[cfg(target_os = "macos")]
    {
        use std::ffi::CString;
        let c = CString::new(path.to_string_lossy().as_bytes())
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
        let mut sf: libc::statfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statfs(c.as_ptr(), &mut sf) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        let name = sf
            .f_fstypename
            .iter()
            .take_while(|c| **c != 0)
            .map(|c| *c as u8 as char)
            .collect::<String>();
        let apfs = name == "apfs";
        Ok(VolumeInfo {
            fs_type: name,
            apfs,
            clone_aware: apfs,
        })
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use std::ffi::CString;
        let c = CString::new(path.to_string_lossy().as_bytes())
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
        let mut sf: libc::statfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statfs(c.as_ptr(), &mut sf) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(VolumeInfo {
            fs_type: "unix".into(),
            apfs: false,
            clone_aware: false,
        })
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(VolumeInfo {
            fs_type: "windows".into(),
            apfs: false,
            clone_aware: false,
        })
    }
}

#[cfg(target_os = "macos")]
fn clone_attrs(path: &Path, u: &mut FileUsage) {
    use std::ffi::CString;

    const ATTR_BIT_MAP_COUNT: u16 = 5;
    const ATTR_CMN_RETURNED_ATTRS: u32 = 0x8000_0000;
    const ATTR_CMNEXT_PRIVATESIZE: u32 = 0x0000_0008;
    const ATTR_CMNEXT_CLONEID: u32 = 0x0000_0100;
    const ATTR_CMNEXT_EXT_FLAGS: u32 = 0x0000_0200;
    const ATTR_CMNEXT_CLONE_REFCNT: u32 = 0x0000_1000;
    const FSOPT_NOFOLLOW: u32 = 0x0000_0001;
    const FSOPT_PACK_INVAL_ATTRS: u32 = 0x0000_0008;
    const FSOPT_ATTR_CMN_EXTENDED: u32 = 0x0000_0020;
    const EF_MAY_SHARE_BLOCKS: u32 = 0x0000_0001;
    const EF_SHARES_ALL_BLOCKS: u32 = 0x0000_0040;
    const REPLY_LEN: usize = 4 + 20 + 8 + 8 + 8 + 4;

    let Ok(c) = CString::new(path.to_string_lossy().as_bytes()) else {
        return;
    };
    let al = libc::attrlist {
        bitmapcount: ATTR_BIT_MAP_COUNT,
        reserved: 0,
        commonattr: ATTR_CMN_RETURNED_ATTRS,
        volattr: 0,
        dirattr: 0,
        fileattr: 0,
        forkattr: 0,
    };
    let mut buf = [0u8; 64];
    let ret = unsafe {
        libc::getattrlist(
            c.as_ptr(),
            &al as *const libc::attrlist as *mut libc::c_void,
            buf.as_mut_ptr() as *mut libc::c_void,
            buf.len(),
            FSOPT_NOFOLLOW | FSOPT_PACK_INVAL_ATTRS | FSOPT_ATTR_CMN_EXTENDED,
        )
    };
    if ret != 0 {
        return;
    }
    let le = |o: usize| u32::from_le_bytes(buf[o..o + 4].try_into().unwrap_or([0; 4]));
    if le(0) < REPLY_LEN as u32 {
        return;
    }
    // attrlist 布局：length | attribute_set(5×u32) | privatesize | cloneid | extflags | refcnt
    let returned = le(20);
    let want = ATTR_CMNEXT_PRIVATESIZE
        | ATTR_CMNEXT_CLONEID
        | ATTR_CMNEXT_EXT_FLAGS
        | ATTR_CMNEXT_CLONE_REFCNT;
    if returned & want == 0 {
        return;
    }
    u.private_bytes = i64::from_le_bytes(buf[24..32].try_into().unwrap_or([0; 8]));
    u.clone_id = u64::from_le_bytes(buf[32..40].try_into().unwrap_or([0; 8]));
    let flags = u64::from_le_bytes(buf[40..48].try_into().unwrap_or([0; 8])) as u32;
    u.clone_refs = le(48);
    u.may_share = flags & EF_MAY_SHARE_BLOCKS != 0;
    u.shares_all = flags & EF_SHARES_ALL_BLOCKS != 0;
    u.clone_known = true;
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SharedHint {
    AllClones,
    PartialClones,
    HardLinked,
    Independent,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Member {
    #[serde(flatten)]
    pub usage: FileUsage,
    #[serde(rename = "reclaimIfDeletedAlone")]
    pub reclaim_if_deleted_alone: i64,
    #[serde(rename = "reclaimExact")]
    pub reclaim_exact: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Group {
    pub sha256: String,
    #[serde(rename = "logicalBytes")]
    pub logical_bytes: i64,
    pub members: Vec<Member>,
    #[serde(rename = "sharedBlocksHint")]
    pub shared_hint: SharedHint,
    #[serde(rename = "reclaimKeepOne")]
    pub reclaim_keep_one: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Report {
    #[serde(rename = "schemaVersion")]
    pub schema_version: u32,
    pub volume: VolumeInfo,
    pub degraded: bool,
    pub groups: Vec<Group>,
}

/// 以「大小 → sha256」两级分组找出内容相同的普通文件。
pub fn find_duplicates(
    paths: &[PathBuf],
    min_bytes: i64,
) -> std::io::Result<std::collections::HashMap<String, Vec<String>>> {
    use std::collections::HashMap;

    let mut by_size: HashMap<i64, Vec<PathBuf>> = HashMap::new();
    for p in paths {
        let Ok(meta) = std::fs::symlink_metadata(p) else {
            continue;
        };
        if !meta.file_type().is_file() || (meta.len() as i64) < min_bytes {
            continue;
        }
        by_size
            .entry(meta.len() as i64)
            .or_default()
            .push(p.clone());
    }
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for ps in by_size.values() {
        if ps.len() < 2 {
            continue;
        }
        for p in ps {
            if let Ok(sum) = hash_file(p) {
                out.entry(sum)
                    .or_default()
                    .push(p.to_string_lossy().into_owned());
            }
        }
    }
    out.retain(|_, v| v.len() >= 2);
    Ok(out)
}

pub fn hash_file(path: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;

    let mut f = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// 为每个重复组探测磁盘占用并给出释放估算。
pub fn annotate(groups: std::collections::HashMap<String, Vec<String>>) -> Report {
    let mut r = Report {
        schema_version: SCHEMA_VERSION,
        ..Report::default()
    };
    let mut vol_set = false;
    for (sum, mut paths) in groups {
        paths.sort();
        let mut g = Group {
            sha256: sum,
            ..Group::default()
        };
        for p in &paths {
            let Ok(u) = probe(Path::new(p)) else {
                continue;
            };
            if !vol_set {
                if let Ok(v) = volume(Path::new(p)) {
                    r.volume = v;
                }
                vol_set = true;
            }
            g.logical_bytes = u.logical_bytes;
            g.members.push(Member {
                usage: u,
                reclaim_if_deleted_alone: 0,
                reclaim_exact: false,
            });
        }
        if g.members.len() < 2 {
            continue;
        }
        estimate(&mut g);
        if g.shared_hint == SharedHint::Unknown {
            r.degraded = true;
        }
        r.groups.push(g);
    }
    r.groups
        .sort_by_key(|g| std::cmp::Reverse(g.reclaim_keep_one));
    r
}

fn estimate(g: &mut Group) {
    use std::collections::{HashMap, HashSet};

    let mut inodes: HashMap<(u64, u64), i64> = HashMap::new();
    let mut clones: HashMap<u64, i64> = HashMap::new();
    let mut known = true;
    for m in &g.members {
        *inodes.entry((m.usage.dev, m.usage.inode)).or_default() += 1;
        if m.usage.clone_known {
            if m.usage.clone_refs > 1 && m.usage.may_share {
                *clones.entry(m.usage.clone_id).or_default() += 1;
            }
        } else {
            known = false;
        }
    }
    let hard_linked = inodes.len() < g.members.len();
    for m in &mut g.members {
        if m.usage.hard_links > 1 {
            m.reclaim_if_deleted_alone = 0;
            m.reclaim_exact = true;
        } else if m.usage.clone_known {
            m.reclaim_if_deleted_alone = m.usage.private_bytes;
            m.reclaim_exact = true;
        } else {
            m.reclaim_if_deleted_alone = m.usage.allocated_bytes;
            m.reclaim_exact = false;
        }
    }
    g.shared_hint = if !known {
        g.note = "当前平台或卷不支持克隆探测，释放量为已分配大小上限".into();
        SharedHint::Unknown
    } else if clones.len() == 1 && clones.values().sum::<i64>() == g.members.len() as i64 {
        g.note = "组内文件互为 APFS 克隆，删除副本几乎不释放空间".into();
        SharedHint::AllClones
    } else if !clones.is_empty() {
        SharedHint::PartialClones
    } else if hard_linked {
        SharedHint::HardLinked
    } else {
        SharedHint::Independent
    };

    let keep = &g.members[0];
    let mut seen: HashSet<(u64, u64)> = HashSet::new();
    seen.insert((keep.usage.dev, keep.usage.inode));
    let mut reclaim = 0i64;
    for m in &g.members[1..] {
        if !seen.insert((m.usage.dev, m.usage.inode)) {
            continue;
        }
        if m.usage.hard_links > 1 {
            continue;
        }
        if m.usage.clone_known {
            reclaim += m.usage.private_bytes;
        } else {
            reclaim += m.usage.allocated_bytes;
        }
    }
    g.reclaim_keep_one = reclaim;
}

impl Report {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into())
    }

    pub fn to_table(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "卷: {}  克隆探测: {}  降级: {}\n",
            self.volume.fs_type, self.volume.clone_aware, self.degraded
        ));
        for g in &self.groups {
            let sha = g.sha256.chars().take(12).collect::<String>();
            out.push_str(&format!(
                "\n[{:?}] {}  保留一个可释放≈{}  {}\n",
                g.shared_hint,
                sha,
                human(g.reclaim_keep_one),
                g.note
            ));
            out.push_str("  路径\t逻辑\t已分配\t稀疏\t克隆引用\t单独删除释放\n");
            for m in &g.members {
                let exact = if m.reclaim_exact { "" } else { "≈" };
                out.push_str(&format!(
                    "  {}\t{}\t{}\t{:.0}%\t{}\t{}{}\n",
                    m.usage.path,
                    human(m.usage.logical_bytes),
                    human(m.usage.allocated_bytes),
                    m.usage.sparse_ratio * 100.0,
                    m.usage.clone_refs,
                    exact,
                    human(m.reclaim_if_deleted_alone)
                ));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cachepal-du-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn probe_reports_blocks_and_hard_links() {
        let root = temp_dir("probe");
        let p = root.join("f.bin");
        std::fs::write(&p, vec![7u8; 4096]).unwrap();
        let u = probe(&p).unwrap();
        assert_eq!(u.logical_bytes, 4096);
        assert!(u.allocated_bytes >= 4096);
        assert!(u.hard_links >= 1);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn independent_duplicates_reclaim_allocated_bytes() {
        let root = temp_dir("dupes");
        let a = root.join("a.bin");
        let b = root.join("b.bin");
        std::fs::write(&a, vec![3u8; 8192]).unwrap();
        std::fs::write(&b, vec![3u8; 8192]).unwrap();
        let groups = find_duplicates(&[a.clone(), b.clone()], 1).unwrap();
        assert_eq!(groups.len(), 1);
        let report = annotate(groups);
        assert_eq!(report.groups.len(), 1);
        let g = &report.groups[0];
        assert!(g.reclaim_keep_one > 0);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn hard_links_reclaim_nothing() {
        let root = temp_dir("hard");
        let a = root.join("a.bin");
        let b = root.join("b.bin");
        std::fs::write(&a, vec![5u8; 8192]).unwrap();
        #[cfg(unix)]
        std::fs::hard_link(&a, &b).unwrap();
        #[cfg(not(unix))]
        std::fs::copy(&a, &b).unwrap();
        let groups = find_duplicates(&[a.clone(), b.clone()], 1).unwrap();
        let report = annotate(groups);
        if cfg!(unix) {
            assert_eq!(report.groups[0].reclaim_keep_one, 0);
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn table_and_json_have_stable_shape() {
        let report = Report {
            schema_version: SCHEMA_VERSION,
            ..Report::default()
        };
        assert!(report.to_json().contains("schemaVersion"));
        assert!(report.to_table().contains("卷:"));
    }
}
