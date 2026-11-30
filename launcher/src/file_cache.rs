//! Local digest memoization. Cached files are reused only while OS change metadata matches.
use crate::backend;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    bytes: u64,
    modified: Option<[u64; 2]>,
    change: Option<[i64; 4]>,
}
fn stamp(path: &Path) -> Result<Stamp> {
    let meta = fs::metadata(path)?;
    ensure!(meta.is_file(), "Map file is missing.");
    let modified = meta
        .modified()
        .ok()
        .and_then(|v| v.duration_since(UNIX_EPOCH).ok())
        .map(|v| [v.as_secs(), v.subsec_nanos() as u64]);
    #[cfg(windows)]
    let change = {
        use std::os::windows::io::AsRawHandle;
        #[repr(C)]
        #[derive(Default)]
        struct Basic {
            created: i64,
            accessed: i64,
            written: i64,
            changed: i64,
            attributes: u32,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetFileInformationByHandleEx(
                handle: *mut std::ffi::c_void,
                class: i32,
                info: *mut std::ffi::c_void,
                size: u32,
            ) -> i32;
        }
        let file = fs::File::open(path)?;
        let mut basic = Basic::default();
        // FileBasicInfo (0), FILE_BASIC_INFO. A failed/unsupported query disables cache hits.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                0,
                (&mut basic as *mut Basic).cast(),
                std::mem::size_of::<Basic>() as u32,
            )
        };
        (ok != 0 && basic.changed > 0).then_some([
            basic.created,
            basic.written,
            basic.changed,
            basic.attributes as i64,
        ])
    };
    #[cfg(unix)]
    let change = {
        use std::os::unix::fs::MetadataExt;
        Some([
            meta.dev() as i64,
            meta.ino() as i64,
            meta.ctime(),
            meta.ctime_nsec(),
        ])
    };
    #[cfg(not(any(windows, unix)))]
    let change = None;
    Ok(Stamp {
        bytes: meta.len(),
        modified,
        change,
    })
}
#[derive(Serialize, Deserialize)]
struct Entry {
    stamp: Stamp,
    digest: String,
}
#[derive(Serialize, Deserialize)]
pub struct VerifiedFiles {
    schema: u8,
    entries: BTreeMap<PathBuf, Entry>,
    #[serde(skip)]
    dirty: bool,
    #[cfg(test)]
    #[serde(skip)]
    pub reads: usize,
}
impl Default for VerifiedFiles {
    fn default() -> Self {
        Self {
            schema: 1,
            entries: BTreeMap::new(),
            dirty: false,
            #[cfg(test)]
            reads: 0,
        }
    }
}
impl VerifiedFiles {
    pub fn load(path: &Path) -> Self {
        if fs::metadata(path).is_ok_and(|m| m.len() <= 8_000_000) {
            if let Ok(cache) = backend::load::<Self>(path) {
                if cache.schema == 1 && cache.entries.len() <= 4096 {
                    return cache;
                }
            }
        }
        Self::default()
    }
    pub fn digest(&mut self, path: &Path) -> Result<String> {
        crate::tasks::check()?;
        let key = path
            .canonicalize()
            .context("A map file is missing. Repair or download that version again.")?;
        let before = stamp(&key)?;
        if before.change.is_some() && before.modified.is_some() {
            if let Some(hit) = self.entries.get(&key) {
                if hit.stamp == before
                    && hit.digest.len() == 64
                    && hit.digest.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    return Ok(hit.digest.clone());
                }
            }
        }
        let digest = backend::sha256(&key)?;
        #[cfg(test)]
        {
            self.reads += 1;
        }
        ensure!(
            before == stamp(&key)?,
            "A map changed while it was being checked. Let Steam finish its downloads and try again."
        );
        if self.entries.len() >= 4096 && !self.entries.contains_key(&key) {
            self.entries.clear();
        }
        self.entries.insert(
            key,
            Entry {
                stamp: before,
                digest: digest.clone(),
            },
        );
        self.dirty = true;
        Ok(digest)
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        if self.dirty {
            backend::save(path, self)?;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_cache_reuses_unchanged_files_and_rechecks_replaced_or_missing_files() {
        let root = std::env::temp_dir().join(format!("commons-digest-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let p = root.join("map.pak");
        let cache_file = root.join("cache.json");
        fs::write(&p, b"first").unwrap();
        let mut first = VerifiedFiles::default();
        let digest = first.digest(&p).unwrap();
        assert_eq!(first.reads, 1);
        first.save(&cache_file).unwrap();
        let mut warm = VerifiedFiles::load(&cache_file);
        assert_eq!(warm.digest(&p).unwrap(), digest);
        assert_eq!(warm.reads, 0);
        let old_time = fs::metadata(&p).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        fs::write(&p, b"other").unwrap();
        fs::File::options()
            .write(true)
            .open(&p)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(old_time))
            .unwrap();
        assert_ne!(warm.digest(&p).unwrap(), digest);
        assert_eq!(warm.reads, 1);
        fs::remove_file(&p).unwrap();
        assert!(warm.digest(&p).is_err());
        fs::write(&cache_file, b"broken cache").unwrap();
        assert!(VerifiedFiles::load(&cache_file).entries.is_empty());
        fs::remove_dir_all(root).unwrap();
    }
}
