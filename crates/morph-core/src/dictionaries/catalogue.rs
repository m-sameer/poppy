use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};

use crate::dictionaries::import::Progress;
use crate::dictionaries::model::{DictionaryInfo, DictionaryMeta};
use crate::dictionaries::store::Library;
use crate::schema::MorphError;

const CATALOGUE_JSON: &str = include_str!("catalogue.json");

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogueFile {
    pub url: String,
    pub sha512: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogueItem {
    pub id: String,
    pub meta: DictionaryMeta,
    pub summary: String,
    pub files: Vec<CatalogueFile>,
}

/// Returns the curated catalogue of open-licence dictionaries with pinned SHA-512 checksums.
pub fn catalogue() -> Result<Vec<CatalogueItem>, MorphError> {
    serde_json::from_str(CATALOGUE_JSON).map_err(|e| MorphError::Internal {
        message: format!("corrupt embedded dictionary catalogue: {e}"),
    })
}

impl Library {
    /// Verifies SHA-512 checksums of every file in `downloaded` against the published catalogue entry,
    /// then imports them into the library with the catalogue's authoritative metadata.
    pub fn import_catalogue_item(
        &self,
        item_id: &str,
        downloaded: &Path,
        progress: &dyn Progress,
    ) -> Result<DictionaryInfo, MorphError> {
        let items = catalogue()?;
        let item = items.into_iter().find(|c| c.id == item_id).ok_or_else(|| {
            MorphError::DictionaryFormat {
                file: item_id.to_string(),
                reason: format!("unknown catalogue dictionary '{item_id}'"),
            }
        })?;

        for f in &item.files {
            let fname = f.url.rsplit('/').next().unwrap_or("");
            let local = downloaded.join(fname);
            if !local.is_file() {
                return Err(MorphError::DictionaryFormat {
                    file: fname.to_string(),
                    reason: "downloaded file is missing".to_string(),
                });
            }
            let actual = sha512_hex(&local)?;
            if !actual.eq_ignore_ascii_case(&f.sha512) {
                return Err(MorphError::DictionaryFormat {
                    file: fname.to_string(),
                    reason: "the download does not match its published checksum".to_string(),
                });
            }
        }

        let target = if item.files.len() == 1 {
            let fname = item.files[0].url.rsplit('/').next().unwrap_or("");
            downloaded.join(fname)
        } else {
            downloaded.to_path_buf()
        };

        self.import_with_meta_override(&target, Some(item.meta.language), Some(item.meta), progress)
    }
}

fn sha512_hex(path: &Path) -> Result<String, MorphError> {
    let file = File::open(path).map_err(|e| MorphError::Internal {
        message: format!("cannot read '{}': {e}", path.display()),
    })?;
    let mut reader = BufReader::new(file);
    let mut hasher = Sha512::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| MorphError::Internal {
            message: format!("read error hashing '{}': {e}", path.display()),
        })?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(128);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}
