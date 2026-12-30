use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use flate2::read::MultiGzDecoder;

use crate::dictionaries::import::{display_name, Format, Preview};
use crate::dictionaries::markup::blocks_from_markup;
use crate::dictionaries::model::{Block, BlockKind, DictionaryMeta, NewEntry, Run};
use crate::schema::{Language, MorphError};

struct Ifo {
    title: String,
    author: Option<String>,
    website: Option<String>,
    idx_offset_bits: u32,
    same_type_sequence: Option<String>,
}

pub(crate) fn find_ifo(path: &Path) -> Option<PathBuf> {
    if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("ifo") {
        return Some(path.to_path_buf());
    }
    if path.is_dir() {
        let mut ifos: Vec<PathBuf> = fs::read_dir(path)
            .ok()?
            .filter_map(|e| e.ok().map(|de| de.path()))
            .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("ifo"))
            .collect();
        ifos.sort();
        return ifos.into_iter().next();
    }
    None
}

pub(crate) fn inspect_stardict(target: &Path) -> Result<Preview, MorphError> {
    let fname = display_name(target);
    let ifo_path = find_ifo(target).ok_or_else(|| fmt_err(&fname, "missing .ifo file"))?;
    let ifo = parse_ifo(&ifo_path)?;
    // StarDict does not state a language, so the reader is always asked.
    Ok(Preview {
        format: Format::StarDict,
        title: ifo.title,
        language: None,
        license: None,
    })
}

pub(crate) fn read_stardict(
    target: &Path,
    language: Language,
) -> Result<(DictionaryMeta, Vec<NewEntry>), MorphError> {
    let fname = display_name(target);
    let ifo_path = find_ifo(target).ok_or_else(|| fmt_err(&fname, "missing .ifo file"))?;
    let ifo = parse_ifo(&ifo_path)?;
    let stem = ifo_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("dict");
    let dir = ifo_path.parent().unwrap_or(Path::new("."));

    let idx_bytes = read_plain_or_gz(dir, stem, "idx", "idx.gz", &fname)?;
    let dict_bytes = read_plain_or_gz(dir, stem, "dict", "dict.dz", &fname)?;
    let synonyms = read_synonyms(dir, stem, &fname)?;

    let offset_len = if ifo.idx_offset_bits == 64 { 8 } else { 4 };
    let mut pos = 0usize;
    let mut idx_records: Vec<(String, u64, usize)> = Vec::new();
    while pos < idx_bytes.len() {
        let Some(nul_rel) = idx_bytes[pos..].iter().position(|&b| b == 0) else {
            return Err(fmt_err(&fname, "corrupt .idx: unterminated headword"));
        };
        let word = String::from_utf8_lossy(&idx_bytes[pos..pos + nul_rel]).to_string();
        pos += nul_rel + 1;
        if pos + offset_len + 4 > idx_bytes.len() {
            return Err(fmt_err(&fname, "corrupt .idx: truncated offset/size"));
        }
        let offset = if offset_len == 8 {
            u64::from_be_bytes(idx_bytes[pos..pos + 8].try_into().unwrap())
        } else {
            u32::from_be_bytes(idx_bytes[pos..pos + 4].try_into().unwrap()) as u64
        };
        pos += offset_len;
        let size = u32::from_be_bytes(idx_bytes[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        idx_records.push((word, offset, size));
    }

    let mut entries = Vec::with_capacity(idx_records.len());
    for (idx_i, (headword, offset, size)) in idx_records.into_iter().enumerate() {
        let start = usize::try_from(offset)
            .map_err(|_| fmt_err(&fname, "entry offset exceeds addressable range"))?;
        let end = start
            .checked_add(size)
            .ok_or_else(|| fmt_err(&fname, "entry offset/size overflow"))?;
        if end > dict_bytes.len() {
            return Err(fmt_err(
                &fname,
                "entry offset points past end of .dict file",
            ));
        }
        let slice = &dict_bytes[start..end];
        let blocks = decode_payload(slice, ifo.same_type_sequence.as_deref())?;
        if blocks.is_empty() {
            continue;
        }
        let variants = synonyms.get(&(idx_i as u32)).cloned().unwrap_or_default();
        entries.push(NewEntry {
            headword,
            variants,
            root: None,
            word_class: None,
            source_id: None,
            score: 0,
            blocks,
        });
    }

    let meta = DictionaryMeta {
        title: ifo.title,
        language,
        edition: None,
        author: ifo.author,
        license: None,
        url: ifo.website,
        format: Format::StarDict.as_str().to_string(),
    };
    Ok((meta, entries))
}

fn parse_ifo(path: &Path) -> Result<Ifo, MorphError> {
    let fname = display_name(path);
    let text = fs::read_to_string(path).map_err(|e| fmt_err(&fname, &e.to_string()))?;
    let mut lines = text.lines();
    let header = lines.next().unwrap_or("").trim();
    if header != "StarDict's dict ifo file" {
        return Err(fmt_err(&fname, "invalid StarDict .ifo header"));
    }
    let mut kv: HashMap<String, String> = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once('=') {
            kv.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    let version = kv.get("version").map(|s| s.as_str()).unwrap_or("");
    if version != "2.4.2" && version != "3.0.0" {
        return Err(fmt_err(
            &fname,
            &format!("unsupported StarDict version '{version}'"),
        ));
    }
    let title = kv
        .get("bookname")
        .cloned()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fname.clone());
    let idx_offset_bits = kv
        .get("idxoffsetbits")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(32);
    Ok(Ifo {
        title,
        author: kv.get("author").cloned().filter(|s| !s.is_empty()),
        website: kv.get("website").cloned().filter(|s| !s.is_empty()),
        idx_offset_bits,
        same_type_sequence: kv
            .get("sametypesequence")
            .cloned()
            .filter(|s| !s.is_empty()),
    })
}

fn read_plain_or_gz(
    dir: &Path,
    stem: &str,
    plain_ext: &str,
    gz_ext: &str,
    fname: &str,
) -> Result<Vec<u8>, MorphError> {
    let plain = dir.join(format!("{stem}.{plain_ext}"));
    if plain.is_file() {
        return fs::read(&plain).map_err(|e| fmt_err(fname, &e.to_string()));
    }
    let gz = dir.join(format!("{stem}.{gz_ext}"));
    if gz.is_file() {
        let file = File::open(&gz).map_err(|e| fmt_err(fname, &e.to_string()))?;
        let mut dec = MultiGzDecoder::new(file);
        let mut buf = Vec::new();
        dec.read_to_end(&mut buf)
            .map_err(|e| fmt_err(fname, &format!("corrupt {gz_ext} stream: {e}")))?;
        return Ok(buf);
    }
    Err(fmt_err(
        fname,
        &format!("missing .{plain_ext} or .{gz_ext} file"),
    ))
}

fn read_synonyms(
    dir: &Path,
    stem: &str,
    fname: &str,
) -> Result<HashMap<u32, Vec<String>>, MorphError> {
    let syn_path = dir.join(format!("{stem}.syn"));
    if !syn_path.is_file() {
        return Ok(HashMap::new());
    }
    let bytes = fs::read(&syn_path).map_err(|e| fmt_err(fname, &e.to_string()))?;
    let mut map: HashMap<u32, Vec<String>> = HashMap::new();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let Some(nul_rel) = bytes[pos..].iter().position(|&b| b == 0) else {
            break;
        };
        let word = String::from_utf8_lossy(&bytes[pos..pos + nul_rel]).to_string();
        pos += nul_rel + 1;
        if pos + 4 > bytes.len() {
            break;
        }
        let target_idx = u32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap());
        pos += 4;
        if !word.is_empty() {
            map.entry(target_idx).or_default().push(word);
        }
    }
    Ok(map)
}

fn decode_payload(data: &[u8], same_type_seq: Option<&str>) -> Result<Vec<Block>, MorphError> {
    let mut blocks = Vec::new();
    if let Some(seq) = same_type_seq {
        let types: Vec<u8> = seq.bytes().collect();
        let mut pos = 0usize;
        for (i, &t) in types.iter().enumerate() {
            let is_last = i + 1 == types.len();
            let field = if is_last {
                let s = &data[pos..];
                pos = data.len();
                s
            } else if t.is_ascii_lowercase() {
                let end = data[pos..]
                    .iter()
                    .position(|&b| b == 0)
                    .map(|r| pos + r)
                    .unwrap_or(data.len());
                let s = &data[pos..end];
                pos = (end + 1).min(data.len());
                s
            } else {
                if pos + 4 > data.len() {
                    break;
                }
                let len = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
                pos += 4;
                let end = (pos + len).min(data.len());
                let s = &data[pos..end];
                pos = end;
                s
            };
            push_typed_field(t, field, &mut blocks);
        }
    } else {
        let mut pos = 0usize;
        while pos < data.len() {
            let t = data[pos];
            pos += 1;
            let field = if t.is_ascii_lowercase() {
                let end = data[pos..]
                    .iter()
                    .position(|&b| b == 0)
                    .map(|r| pos + r)
                    .unwrap_or(data.len());
                let s = &data[pos..end];
                pos = (end + 1).min(data.len());
                s
            } else {
                if pos + 4 > data.len() {
                    break;
                }
                let len = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
                pos += 4;
                let end = (pos + len).min(data.len());
                let s = &data[pos..end];
                pos = end;
                s
            };
            push_typed_field(t, field, &mut blocks);
        }
    }
    Ok(blocks)
}

fn push_typed_field(kind: u8, bytes: &[u8], blocks: &mut Vec<Block>) {
    let text = String::from_utf8_lossy(bytes);
    match kind {
        b'm' | b't' | b'y' => {
            for line in text.lines() {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    blocks.push(Block {
                        kind: BlockKind::Text,
                        number: None,
                        runs: vec![Run::plain(trimmed)],
                    });
                }
            }
        }
        b'x' | b'h' | b'g' => {
            blocks.extend(blocks_from_markup(&text));
        }
        _ => {}
    }
}

fn fmt_err(file: &str, reason: &str) -> MorphError {
    MorphError::DictionaryFormat {
        file: file.to_string(),
        reason: reason.to_string(),
    }
}
