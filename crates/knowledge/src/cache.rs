use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{Section, UnreadableReason};

pub(crate) const VERSION: u32 = 1;

pub(crate) type CacheMap = BTreeMap<String, CacheEntry>;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CacheEntry {
    pub size: u64,
    pub modified: u64,
    pub version: u32,
    pub result: CachedResult,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CachedResult {
    pub sections: Option<Vec<Section>>,
    pub reason: Option<UnreadableReason>,
}

impl CachedResult {
    pub(crate) fn from_outcome(outcome: &Result<Vec<Section>, UnreadableReason>) -> Self {
        match outcome {
            Ok(sections) => Self {
                sections: Some(sections.clone()),
                reason: None,
            },
            Err(reason) => Self {
                sections: None,
                reason: Some(*reason),
            },
        }
    }

    pub(crate) fn into_outcome(self) -> Option<Result<Vec<Section>, UnreadableReason>> {
        if let Some(sections) = self.sections {
            Some(Ok(sections))
        } else {
            self.reason.map(Err)
        }
    }

    pub(crate) fn is_cacheable(&self) -> bool {
        !matches!(
            self.reason,
            Some(UnreadableReason::Timeout | UnreadableReason::Denied)
        )
    }
}

pub(crate) fn load(cache_dir: &Path) -> CacheMap {
    let path = cache_dir.join("cache.json");
    let data = match fs::read(&path) {
        Ok(data) => data,
        Err(_) => return CacheMap::new(),
    };
    let mut map: CacheMap = match serde_json::from_slice(&data) {
        Ok(map) => map,
        Err(_) => return CacheMap::new(),
    };
    map.retain(|_, entry| {
        entry.result.is_cacheable()
            && (entry.result.sections.is_some() || entry.result.reason.is_some())
    });
    map
}

pub(crate) fn save(cache_dir: &Path, entries: &mut CacheMap) {
    entries.retain(|path, entry| {
        entry.result.is_cacheable()
            && fs::metadata(Path::new(path))
                .map(|meta| meta.is_file())
                .unwrap_or(false)
    });
    let _ = save_inner(cache_dir, entries);
}

fn save_inner(cache_dir: &Path, entries: &CacheMap) -> io::Result<()> {
    fs::create_dir_all(cache_dir)?;
    fs::set_permissions(cache_dir, fs::Permissions::from_mode(0o700))?;
    let json = serde_json::to_vec(entries).map_err(io::Error::other)?;
    let mut temp = tempfile::Builder::new()
        .prefix(".cache-")
        .tempfile_in(cache_dir)?;
    temp.as_file()
        .set_permissions(fs::Permissions::from_mode(0o600))?;
    temp.write_all(&json)?;
    temp.flush()?;
    temp.persist(cache_dir.join("cache.json"))
        .map_err(|err| err.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_guarda_timeout_ni_denied() {
        for reason in [UnreadableReason::Timeout, UnreadableReason::Denied] {
            let result = CachedResult::from_outcome(&Err(reason));
            assert!(!result.is_cacheable());
        }
        for reason in [
            UnreadableReason::Scanned,
            UnreadableReason::Damaged,
            UnreadableReason::Locked,
        ] {
            let result = CachedResult::from_outcome(&Err(reason));
            assert!(result.is_cacheable());
        }
    }
}
