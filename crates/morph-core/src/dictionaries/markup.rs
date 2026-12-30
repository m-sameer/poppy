use crate::dictionaries::model::{Block, BlockKind, Run, RunStyle};

/// Converts HTML, XDXF, and Pango markup (as used in StarDict `h`/`x`/`g` payloads)
/// into clean styled `Block`s with all tags stripped and entities decoded.
pub(crate) fn blocks_from_markup(text: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut current: Vec<Run> = Vec::new();
    let mut bold_depth: usize = 0;
    let mut italic_depth: usize = 0;

    let bytes = text.as_bytes();
    let mut i = 0;
    let mut seg_start = 0;

    while i < bytes.len() {
        if bytes[i] == b'<' {
            if i > seg_start {
                let decoded = decode_entities(&text[seg_start..i]);
                push_text(&mut current, &decoded, style_for(bold_depth, italic_depth));
            }
            if let Some(close_rel) = text[i..].find('>') {
                let tag_body = text[i + 1..i + close_rel].trim();
                let is_closing = tag_body.starts_with('/');
                let name_raw = if is_closing {
                    tag_body[1..].trim()
                } else {
                    tag_body
                };
                let tag_name = name_raw
                    .split(|c: char| c.is_whitespace() || c == '/')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();

                match tag_name.as_str() {
                    "b" | "strong" => {
                        if is_closing {
                            bold_depth = bold_depth.saturating_sub(1);
                        } else {
                            bold_depth += 1;
                        }
                    }
                    "i" | "em" => {
                        if is_closing {
                            italic_depth = italic_depth.saturating_sub(1);
                        } else {
                            italic_depth += 1;
                        }
                    }
                    "br" => flush_block(&mut current, &mut blocks),
                    "li" | "p" | "div" | "def" => {
                        flush_block(&mut current, &mut blocks);
                    }
                    _ => {}
                }
                i += close_rel + 1;
                seg_start = i;
                continue;
            }
        }
        i += 1;
    }

    if seg_start < text.len() {
        let decoded = decode_entities(&text[seg_start..]);
        push_text(&mut current, &decoded, style_for(bold_depth, italic_depth));
    }
    flush_block(&mut current, &mut blocks);
    blocks
}

fn style_for(bold: usize, italic: usize) -> RunStyle {
    if bold > 0 {
        RunStyle::Bold
    } else if italic > 0 {
        RunStyle::Italic
    } else {
        RunStyle::Plain
    }
}

fn push_text(runs: &mut Vec<Run>, text: &str, style: RunStyle) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = runs.last_mut() {
        if last.style == style && !last.studied {
            last.text.push_str(text);
            return;
        }
    }
    runs.push(Run::styled(text, style, false));
}

fn flush_block(runs: &mut Vec<Run>, blocks: &mut Vec<Block>) {
    if runs.is_empty() {
        return;
    }
    let taken = std::mem::take(runs);
    if taken.iter().any(|r| !r.text.trim().is_empty()) {
        blocks.push(Block {
            kind: BlockKind::Sense,
            number: None,
            runs: taken,
        });
    }
}

fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            let ent = &after[..semi];
            let replacement = match ent {
                "amp" => Some("&".to_string()),
                "lt" => Some("<".to_string()),
                "gt" => Some(">".to_string()),
                "quot" => Some("\"".to_string()),
                "apos" => Some("'".to_string()),
                "nbsp" => Some(" ".to_string()),
                s if s.starts_with("#x") || s.starts_with("#X") => u32::from_str_radix(&s[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string()),
                s if s.starts_with('#') => s[1..]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string()),
                _ => None,
            };
            if let Some(rep) = replacement {
                out.push_str(&rep);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}
