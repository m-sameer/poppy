use std::collections::HashSet;
use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use morph_core::normalize::normalize_arabic;
use morph_core::schema::{CandidateParse, Language, MorphemeType};
use morph_core::tokenize::tokenize_sentence;
use morph_core::vocalize::{candidates::regular_form, features};
use morph_core::Engine;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct GoldenSuite {
    cases: Vec<GoldenCase>,
}

#[derive(Debug, Deserialize)]
struct GoldenCase {
    id: String,
    language: String,
    /// Query kind: `"analyze"` (default; single-surface morphological query,
    /// `surface` + `context`) or `"sentence"` (full-sentence analysis,
    /// `surface` is the whole text; syntax assertions via `expected_syntax`).
    #[serde(default)]
    query_type: Option<String>,
    surface: String,
    context: String,
    expected_top_k_lemmas: Vec<String>,
    expected_morphemes: Vec<ExpectedMorpheme>,
    expected_unimorph_tags: Vec<String>,
    /// Per-token dependency expectations for `query_type: "sentence"` cases:
    /// `head` is the 0-based index within the sentence (root tokens point to
    /// themselves), `relation` is the UD label.
    #[serde(default)]
    expected_syntax: Vec<ExpectedTokenSyntax>,
}

#[derive(Debug, Deserialize)]
struct ExpectedMorpheme {
    #[serde(rename = "type")]
    mtype: String,
    surface: String,
}

#[derive(Debug, Deserialize)]
struct ExpectedTokenSyntax {
    head: u32,
    relation: String,
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        print_usage();
        return ExitCode::from(2);
    }

    match args[0].as_str() {
        "analyze" => cmd_analyze(&args[1..]),
        "sentence" => cmd_sentence(&args[1..]),
        "info" => cmd_info(&args[1..]),
        "root" => cmd_root(&args[1..]),
        "syntax-features" => cmd_syntax_features(&args[1..]),
        "sarf" => cmd_sarf(&args[1..]),
        "dict" => cmd_dict(&args[1..]),
        "tokenize" => cmd_tokenize(&args[1..]),
        "vowel-candidates" => cmd_vowel_candidates(&args[1..]),
        "golden" => cmd_golden(&args[1..]),
        "-h" | "--help" | "help" => {
            print_usage();
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("Unknown subcommand: {other}");
            print_usage();
            ExitCode::from(2)
        }
    }
}

fn print_usage() {
    eprintln!(
        "Usage:\n  \
         morph-cli info --packs <DIR>\n  \
         morph-cli analyze --packs <DIR> [--lang <CODE>] [--context <TEXT>] [--max <K>] [--json] <SURFACE>\n  \
         morph-cli sentence --packs <DIR> [--lang <CODE>] [--max <K>] [--json] <TEXT>\n  \
         morph-cli root --packs <DIR> <ARABIC ROOT, e.g. ك-ت-ب>\n  \
         morph-cli syntax-features --packs <DIR> --lang <CODE> < <TAB-SEPARATED SENTENCES>\n  \
         morph-cli sarf --packs <DIR> [--max <K>] <ARABIC WORD>\n  \
         morph-cli dict <list|inspect|import|lookup> [--library <DIR>] [--packs <DIR>] [--lang <CODE>] [ARG]\n  \
         morph-cli tokenize < <ONE SENTENCE PER LINE>\n  \
         morph-cli vowel-candidates --packs <DIR> < <WORD [TAB KNOWN FORM]...>
  morph-cli golden --packs <DIR> --oracle <GOLDEN_JSON> --langs <de,ar,...> [--max <K>]"
    );
}

/// Manage and query external dictionaries (`list`, `inspect`, `import`, `lookup`).
fn cmd_dict(args: &[String]) -> ExitCode {
    use morph_core::dictionaries::import::NoopProgress;
    use morph_core::dictionaries::{Library, LookupTerms};

    let Some(sub) = args.first().map(|s| s.as_str()) else {
        print_usage();
        return ExitCode::from(2);
    };
    let mut lib_dir = PathBuf::from("dictionaries");
    let mut packs_dir = PathBuf::from("packs");
    let mut lang_opt: Option<Language> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--library" if i + 1 < args.len() => {
                lib_dir = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--packs" if i + 1 < args.len() => {
                packs_dir = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--lang" if i + 1 < args.len() => {
                lang_opt = Language::parse_code(&args[i + 1]);
                i += 2;
            }
            other => {
                positional.push(other.to_string());
                i += 1;
            }
        }
    }

    let lib = match Library::open(&lib_dir) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("dict open failed: {e}");
            return ExitCode::FAILURE;
        }
    };

    match sub {
        "list" => {
            for d in lib.list() {
                println!(
                    "{}\t{}\t{}\t{} entries\t{} bytes\t{}",
                    d.id,
                    d.meta.language.as_code(),
                    d.meta.title,
                    d.entry_count,
                    d.size_bytes,
                    if d.enabled { "on" } else { "off" }
                );
            }
            for (f, reason) in lib.damaged() {
                eprintln!("damaged: {f}: {reason}");
            }
            ExitCode::SUCCESS
        }
        "inspect" => {
            let Some(path) = positional.first() else {
                eprintln!("dict inspect requires <PATH>");
                return ExitCode::from(2);
            };
            match lib.inspect(&PathBuf::from(path)) {
                Ok(p) => {
                    println!(
                        "format={:?} title=\"{}\" language={:?} license={:?}",
                        p.format, p.title, p.language, p.license
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("dict inspect failed: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "import" => {
            let Some(path) = positional.first() else {
                eprintln!("dict import requires <PATH>");
                return ExitCode::from(2);
            };
            match lib.import(&PathBuf::from(path), lang_opt, &NoopProgress) {
                Ok(info) => {
                    println!(
                        "Imported {} ({}): {} entries, {} bytes",
                        info.meta.title, info.id, info.entry_count, info.size_bytes
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("dict import failed: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "lookup" => {
            let Some(word) = positional.first() else {
                eprintln!("dict lookup requires <WORD>");
                return ExitCode::from(2);
            };
            let terms = if let Ok(engine) = Engine::open(&packs_dir) {
                if let Ok(resp) = engine.analyze(word, lang_opt, 1) {
                    if let Some(p) = resp.parses.first() {
                        LookupTerms {
                            language: p.language,
                            lemma: p.lemma.clone(),
                            lemma_unvocalized: p.lemma_unvocalized.clone(),
                            surface: word.clone(),
                            root: p.root.clone(),
                        }
                    } else {
                        LookupTerms {
                            language: lang_opt.unwrap_or(Language::De),
                            lemma: word.clone(),
                            lemma_unvocalized: None,
                            surface: word.clone(),
                            root: None,
                        }
                    }
                } else {
                    LookupTerms {
                        language: lang_opt.unwrap_or(Language::De),
                        lemma: word.clone(),
                        lemma_unvocalized: None,
                        surface: word.clone(),
                        root: None,
                    }
                }
            } else {
                LookupTerms {
                    language: lang_opt.unwrap_or(Language::De),
                    lemma: word.clone(),
                    lemma_unvocalized: None,
                    surface: word.clone(),
                    root: None,
                }
            };
            match lib.lookup(&terms) {
                Ok(results) if results.is_empty() => {
                    println!("No dictionary entries for {word}.");
                    ExitCode::SUCCESS
                }
                Ok(results) => {
                    for r in results {
                        println!("=== {} ({}) ===", r.dictionary.meta.title, r.entries.len());
                        for e in r.entries {
                            println!("  {}", e.headword);
                            for b in e.blocks {
                                println!("    - {}", b.plain_text());
                            }
                        }
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("dict lookup failed: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        other => {
            eprintln!("Unknown dict subcommand: {other}");
            ExitCode::from(2)
        }
    }
}

/// Print what the medieval dictionaries say about an Arabic root.
fn cmd_root(args: &[String]) -> ExitCode {
    let (packs_dir, root) = match args {
        [flag, dir, root] if flag == "--packs" => (PathBuf::from(dir), root),
        [root] => (PathBuf::from("packs"), root),
        _ => {
            print_usage();
            return ExitCode::from(2);
        }
    };
    match Engine::open(&packs_dir).and_then(|engine| engine.classical_articles(root)) {
        Ok(articles) if articles.is_empty() => {
            println!("No article on {root}.");
            ExitCode::SUCCESS
        }
        Ok(articles) => {
            for article in articles {
                println!("{} ({})\n{}\n", article.title, article.author, article.text);
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("root failed: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Read tab-separated tokens from stdin, one sentence per line, and print
/// `<upos_mask>:<coarse_mask>:<chosen_mask>:<spelling>` per token. Feeds `data_pipeline/syntax/engine_features.py`.
fn cmd_syntax_features(args: &[String]) -> ExitCode {
    let mut packs_dir = PathBuf::from("packs");
    let mut lang = None;
    for pair in args.chunks(2) {
        match pair {
            [flag, value] if flag == "--packs" => packs_dir = PathBuf::from(value),
            [flag, value] if flag == "--lang" => lang = Language::parse_code(value),
            _ => {
                print_usage();
                return ExitCode::from(2);
            }
        }
    }
    let Some(lang) = lang else {
        eprintln!("syntax-features needs --lang <CODE>");
        return ExitCode::from(2);
    };
    let run = || -> Result<(), Box<dyn std::error::Error>> {
        let engine = Engine::open(&packs_dir)?;
        let mut out = std::io::BufWriter::new(std::io::stdout().lock());
        for line in std::io::stdin().lines() {
            let line = line?;
            let tokens: Vec<&str> = line.split('\t').collect();
            let row: Vec<String> = engine
                .syntax_features(&tokens, lang)?
                .iter()
                .map(|w| {
                    let f = w.lexical;
                    format!(
                        "{}:{}:{}:{}",
                        f.upos_mask, f.coarse_mask, f.chosen_mask, w.spelling
                    )
                })
                .collect();
            writeln!(out, "{}", row.join("\t"))?;
        }
        Ok(out.flush()?)
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("syntax-features failed: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Print the traditional morphology of each reading of an Arabic word, as JSON lines.
fn cmd_sarf(args: &[String]) -> ExitCode {
    let mut packs_dir = PathBuf::from("packs");
    let mut max = 1;
    let mut words: Vec<&String> = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--packs" => packs_dir = rest.next().map(PathBuf::from).unwrap_or_default(),
            "--max" => max = rest.next().and_then(|n| n.parse().ok()).unwrap_or(max),
            _ => words.push(arg),
        }
    }
    let run = || -> Result<(), Box<dyn std::error::Error>> {
        let engine = Engine::open(&packs_dir)?;
        for word in words {
            // A number is an entry of the pack; used to check every verb at once.
            if let Ok(id) = word.parse::<i64>() {
                println!(
                    "{}",
                    serde_json::to_string(&(id, engine.sarf(id, &[], None)?))?
                );
                continue;
            }
            for parse in engine.analyze(word, Some(Language::Ar), max)?.parses {
                let Some(id) = parse.origin.lemma_id else {
                    continue;
                };
                let sarf = engine.sarf(id, &parse.unimorph_tags, parse.pattern.as_deref())?;
                println!("{}", serde_json::to_string(&(&parse.lemma, sarf))?);
            }
        }
        Ok(())
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("sarf failed: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Read one sentence per line from stdin and print the byte range of every word Poppy sees in
/// it, as `<start>:<end>` separated by tabs. Feeds `data_pipeline/syntax/treebank.py`.
fn cmd_tokenize(args: &[String]) -> ExitCode {
    if !args.is_empty() {
        print_usage();
        return ExitCode::from(2);
    }
    let run = || -> std::io::Result<()> {
        let mut out = std::io::BufWriter::new(std::io::stdout().lock());
        for line in std::io::stdin().lines() {
            let row: Vec<String> = tokenize_sentence(&line?, None)
                .iter()
                .map(|t| format!("{}:{}", t.span.byte_start, t.span.byte_end))
                .collect();
            writeln!(out, "{}", row.join("\t"))?;
        }
        out.flush()
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("tokenize failed: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Read Arabic words from stdin and print, per word, the model inputs and every marked form
/// the pack allows. A second tab-separated column lists forms seen in vowelled texts. Feeds
/// `data_pipeline/vocalize/`.
fn cmd_vowel_candidates(args: &[String]) -> ExitCode {
    let packs_dir = match args {
        [] => PathBuf::from("packs"),
        [flag, value] if flag == "--packs" => PathBuf::from(value),
        _ => {
            print_usage();
            return ExitCode::from(2);
        }
    };
    let run = || -> Result<(), Box<dyn std::error::Error>> {
        let engine = Engine::open(&packs_dir)?;
        let mut out = std::io::BufWriter::new(std::io::stdout().lock());
        for line in std::io::stdin().lines() {
            let line = line?;
            let mut cells = line.split('\t');
            let word = cells.next().unwrap_or_default();
            let found = engine.vocalization_candidates(word)?;
            let mut forms: Vec<_> = found
                .iter()
                .map(|c| serde_json::json!([c.marked, features::form_features(c), c.parse.score]))
                .collect();
            for attested in cells.map(regular_form) {
                let row = features::attested_features(&attested);
                forms.push(serde_json::json!([attested, row, 0.0]));
            }
            let row = serde_json::json!({
                "word": features::word_features(word),
                "classes": features::class_features(&found),
                "forms": forms,
            });
            writeln!(out, "{row}")?;
        }
        Ok(out.flush()?)
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("vowel-candidates failed: {err}");
            ExitCode::FAILURE
        }
    }
}

fn cmd_sentence(args: &[String]) -> ExitCode {
    let mut packs_dir = PathBuf::from("packs");
    let mut lang_hint: Option<Language> = None;
    let mut max_parses: u8 = 3;
    let mut as_json = false;
    let mut text: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--packs" if i + 1 < args.len() => {
                packs_dir = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--lang" if i + 1 < args.len() => {
                lang_hint = Language::parse_code(&args[i + 1]);
                i += 2;
            }
            "--max" if i + 1 < args.len() => {
                max_parses = args[i + 1].parse().unwrap_or(3);
                i += 2;
            }
            "--json" => {
                as_json = true;
                i += 1;
            }
            arg if !arg.starts_with("--") && text.is_none() => {
                text = Some(arg.to_string());
                i += 1;
            }
            _ => i += 1,
        }
    }

    let Some(sentence) = text else {
        eprintln!("Missing <TEXT> argument for sentence");
        print_usage();
        return ExitCode::from(2);
    };

    let engine = match Engine::open(&packs_dir) {
        Ok(e) => e,
        Err(err) => {
            eprintln!("Error opening packs: {err}");
            return ExitCode::FAILURE;
        }
    };

    let resp = match engine.analyze_sentence(&sentence, lang_hint, max_parses) {
        Ok(r) => r,
        Err(err) => {
            eprintln!("Sentence analysis error: {err}");
            return ExitCode::FAILURE;
        }
    };

    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&resp).expect("serialize sentence response")
        );
        return ExitCode::SUCCESS;
    }

    println!(
        "Script: {:?} | Dominant: {:?} | Tokens: {} | {} µs",
        resp.detected_script,
        resp.dominant_language,
        resp.tokens.len(),
        resp.elapsed_us
    );
    for tok in &resp.tokens {
        if let Some(top) = tok.parses.first() {
            println!(
                "  [{}] {} -> {} ({:?}) — {}",
                tok.index, tok.surface, top.lemma, top.pos, top.gloss
            );
            if let Some(etym) = &top.etymology {
                println!("      etym: {}", etym.summary);
            }
            if let Some(ex) = top.literary_examples.first() {
                println!("      ex ({:?}): {}", ex.kind, ex.text.replace('\n', " / "));
            }
        } else {
            println!("  [{}] {} -> (no parses)", tok.index, tok.surface);
        }
        if let Some(syn) = &tok.syntax {
            let head_surface = resp
                .tokens
                .get(syn.head as usize)
                .map(|h| h.surface.as_str())
                .unwrap_or("?");
            println!(
                "      dep: {} -> [{}] {}",
                syn.relation, syn.head, head_surface
            );
        }
    }
    ExitCode::SUCCESS
}

fn cmd_info(args: &[String]) -> ExitCode {
    let mut packs_dir = PathBuf::from("packs");
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--packs" && i + 1 < args.len() {
            packs_dir = PathBuf::from(&args[i + 1]);
            i += 2;
        } else {
            i += 1;
        }
    }

    let engine = match Engine::open(&packs_dir) {
        Ok(e) => e,
        Err(err) => {
            eprintln!("Error opening packs: {err}");
            return ExitCode::FAILURE;
        }
    };

    for info in engine.loaded_packs() {
        println!(
            "{} v{} (schema {}) | {:.2} MB | {}",
            info.language.as_code(),
            info.pack_version,
            info.schema_version,
            info.size_bytes as f64 / (1024.0 * 1024.0),
            info.licenses_summary
        );
    }
    ExitCode::SUCCESS
}

fn cmd_analyze(args: &[String]) -> ExitCode {
    let mut packs_dir = PathBuf::from("packs");
    let mut lang_hint: Option<Language> = None;
    let mut context = String::new();
    let mut max_parses: u8 = 10;
    let mut as_json = false;
    let mut surface: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--packs" if i + 1 < args.len() => {
                packs_dir = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--lang" if i + 1 < args.len() => {
                lang_hint = Language::parse_code(&args[i + 1]);
                i += 2;
            }
            "--context" if i + 1 < args.len() => {
                context = args[i + 1].clone();
                i += 2;
            }
            "--max" if i + 1 < args.len() => {
                max_parses = args[i + 1].parse().unwrap_or(10);
                i += 2;
            }
            "--json" => {
                as_json = true;
                i += 1;
            }
            other if !other.starts_with("--") => {
                surface = Some(other.to_string());
                i += 1;
            }
            other => {
                eprintln!("Unknown option: {other}");
                return ExitCode::from(2);
            }
        }
    }

    let Some(surface) = surface else {
        eprintln!("Missing <SURFACE> argument.");
        print_usage();
        return ExitCode::from(2);
    };

    let engine = match Engine::open(&packs_dir) {
        Ok(e) => e,
        Err(err) => {
            eprintln!("Error opening packs: {err}");
            return ExitCode::FAILURE;
        }
    };

    let resp = match engine.analyze_with_context(&surface, &context, None, lang_hint, max_parses) {
        Ok(r) => r,
        Err(err) => {
            eprintln!("Analysis failed: {err}");
            return ExitCode::FAILURE;
        }
    };

    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&resp).expect("serialize AnalysisResponse")
        );
    } else {
        println!(
            "Query: {} (norm: {}, script: {:?}, {} µs)",
            resp.query_surface, resp.normalized_surface, resp.detected_script, resp.elapsed_us
        );
        for p in &resp.parses {
            let chips: Vec<String> = p
                .morphemes
                .iter()
                .map(|m| format!("[{:?}:{} ({})]", m.morpheme_type, m.surface, m.gloss))
                .collect();
            println!(
                "  #{:2} [{} {:.2}] {} ({:?}) — \"{}\" | tags=[{}]",
                p.rank,
                p.language.as_code(),
                p.score,
                p.lemma,
                p.pos,
                p.gloss,
                p.unimorph_tags.join(";")
            );
            println!("      morphemes: {}", chips.join(" + "));
            if let Some(n) = &p.notes {
                println!("      note: {n}");
            }
            let reading: Vec<&str> = [&p.vocalized, &p.translit]
                .into_iter()
                .flatten()
                .map(String::as_str)
                .collect();
            if !reading.is_empty() {
                println!("      reading: {}", reading.join(" / "));
            }
            println!(
                "      evidence: {:?} — {}",
                p.evidence,
                if p.sources.is_empty() {
                    "no source recorded".to_string()
                } else {
                    p.sources.join("; ")
                }
            );
        }
    }

    ExitCode::SUCCESS
}

fn cmd_golden(args: &[String]) -> ExitCode {
    let mut packs_dir = PathBuf::from("packs");
    let mut oracle_path = PathBuf::from("tests/golden_tests.json");
    let mut langs_filter: HashSet<String> = HashSet::new();
    let mut max_parses: u8 = 10;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--packs" if i + 1 < args.len() => {
                packs_dir = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--oracle" if i + 1 < args.len() => {
                oracle_path = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--langs" if i + 1 < args.len() => {
                for l in args[i + 1].split(',') {
                    let trimmed = l.trim().to_ascii_lowercase();
                    if !trimmed.is_empty() {
                        langs_filter.insert(trimmed);
                    }
                }
                i += 2;
            }
            "--max" if i + 1 < args.len() => {
                max_parses = args[i + 1].parse().unwrap_or(10);
                i += 2;
            }
            _ => {
                i += 1;
            }
        }
    }

    let raw = match fs::read_to_string(&oracle_path) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("Failed reading oracle {}: {err}", oracle_path.display());
            return ExitCode::FAILURE;
        }
    };
    let suite: GoldenSuite = match serde_json::from_str(&raw) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("Failed parsing oracle JSON: {err}");
            return ExitCode::FAILURE;
        }
    };

    let engine = match Engine::open(&packs_dir) {
        Ok(e) => e,
        Err(err) => {
            eprintln!("Failed opening packs: {err}");
            return ExitCode::FAILURE;
        }
    };

    let mut total = 0usize;
    let mut passed = 0usize;
    let mut latencies_us: Vec<u64> = Vec::new();

    for case in &suite.cases {
        if !langs_filter.is_empty() && !langs_filter.contains(&case.language) {
            continue;
        }
        total += 1;
        let lang = Language::parse_code(&case.language);
        if case.query_type.as_deref() == Some("sentence") {
            let tokens = match engine.analyze_sentence(&case.surface, lang, max_parses) {
                Ok(r) => r.tokens,
                Err(err) => {
                    eprintln!("[FAIL] {} ({}): engine error: {err}", case.id, case.surface);
                    continue;
                }
            };
            match verify_sentence_case(case, &tokens) {
                Ok(()) => {
                    passed += 1;
                    println!(
                        "[PASS] {} ({} — sentence, {} tokens)",
                        case.id,
                        case.language,
                        tokens.len()
                    );
                }
                Err(reason) => {
                    eprintln!("[FAIL] {} ({}): {reason}", case.id, case.surface);
                    for t in &tokens {
                        if let Some(syn) = &t.syntax {
                            let head_surface = tokens
                                .get(syn.head as usize)
                                .map(|h| h.surface.as_str())
                                .unwrap_or("?");
                            eprintln!(
                                "       got [{}] {} -> [{}] {} ({})",
                                t.index, t.surface, syn.head, syn.relation, head_surface
                            );
                        } else {
                            eprintln!("       got [{}] {} -> (no syntax)", t.index, t.surface);
                        }
                    }
                }
            }
            continue;
        }

        let resp =
            match engine.analyze_with_context(&case.surface, &case.context, None, lang, max_parses)
            {
                Ok(r) => r,
                Err(err) => {
                    eprintln!("[FAIL] {} ({}): engine error: {err}", case.id, case.surface);
                    continue;
                }
            };
        latencies_us.push(resp.elapsed_us);

        let result = verify_case(case, &resp.parses);
        match result {
            Ok(()) => {
                passed += 1;
                println!(
                    "[PASS] {} ({}) — {} parses in {} µs",
                    case.id,
                    case.surface,
                    resp.parses.len(),
                    resp.elapsed_us
                );
            }
            Err(reason) => {
                eprintln!("[FAIL] {} ({}): {reason}", case.id, case.surface);
                for p in resp.parses.iter().take(5) {
                    let ms: Vec<String> = p
                        .morphemes
                        .iter()
                        .map(|m| format!("{:?}:{}", m.morpheme_type, m.surface))
                        .collect();
                    eprintln!(
                        "       got #{}: lemma={} ({:?}) tags=[{}] morphs=[{}]",
                        p.rank,
                        p.lemma,
                        p.pos,
                        p.unimorph_tags.join(";"),
                        ms.join(" + ")
                    );
                }
            }
        }
    }

    latencies_us.sort_unstable();
    let median = latencies_us
        .get(latencies_us.len() / 2)
        .copied()
        .unwrap_or(0);
    let p99_idx = ((latencies_us.len() as f64) * 0.99).ceil() as usize;
    let p99 = latencies_us
        .get(
            p99_idx
                .saturating_sub(1)
                .min(latencies_us.len().saturating_sub(1)),
        )
        .copied()
        .unwrap_or(0);

    println!("\nGolden summary: {passed}/{total} passed | median={median} µs | p99={p99} µs");

    if passed == total && total > 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn verify_case(case: &GoldenCase, parses: &[CandidateParse]) -> Result<(), String> {
    if parses.is_empty() {
        return Err("no parses returned".to_string());
    }

    let is_ar = case.language == "ar";

    // 1. Check expected_top_k_lemmas:
    // For Arabic, expected_top_k_lemmas lists vocalized + unvocalized pairs (e.g. ["كِتَاب", "كتاب"]
    // or for ambiguous ar-07: ["كِتَاب", "كَتَبَ", "كتاب", "كتب"]). Group by normalized form and
    // require every distinct expected lemma group to appear in top-k parses.
    let mut expected_groups: Vec<String> = Vec::new();
    for exp in &case.expected_top_k_lemmas {
        let key = if is_ar {
            normalize_arabic(exp)
        } else {
            exp.clone()
        };
        if !expected_groups.contains(&key) {
            expected_groups.push(key);
        }
    }

    let mut missing_lemmas = Vec::new();
    for group in &expected_groups {
        let found = parses.iter().any(|p| {
            if is_ar {
                normalize_arabic(&p.lemma) == *group
                    || p.lemma_unvocalized
                        .as_deref()
                        .is_some_and(|u| normalize_arabic(u) == *group)
            } else {
                p.lemma == *group
            }
        });
        if !found {
            missing_lemmas.push(group.clone());
        }
    }
    if !missing_lemmas.is_empty() {
        return Err(format!(
            "missing expected lemma(s) in top-k: {:?}",
            missing_lemmas
        ));
    }

    // 2 & 3. Find a parse matching expected_morphemes AND expected_unimorph_tags.
    let mut morph_matched = false;
    let mut tag_matched = false;

    for p in parses {
        let m_ok = morphemes_match(&case.expected_morphemes, &p.morphemes);
        let t_ok = case
            .expected_unimorph_tags
            .iter()
            .all(|et| p.unimorph_tags.iter().any(|at| at == et));
        if m_ok {
            morph_matched = true;
        }
        if t_ok {
            tag_matched = true;
        }
        if m_ok && t_ok {
            return Ok(());
        }
    }

    if !morph_matched {
        let exp_desc: Vec<String> = case
            .expected_morphemes
            .iter()
            .map(|m| format!("{}:{}", m.mtype, m.surface))
            .collect();
        return Err(format!(
            "no parse matched expected_morphemes [{}]",
            exp_desc.join(" + ")
        ));
    }
    if !tag_matched {
        return Err(format!(
            "no parse matched expected_unimorph_tags {:?}",
            case.expected_unimorph_tags
        ));
    }
    Err(
        "morphemes and unimorph_tags matched different parses rather than the same parse"
            .to_string(),
    )
}

fn verify_sentence_case(
    case: &GoldenCase,
    tokens: &[morph_core::schema::TokenAnalysis],
) -> Result<(), String> {
    if case.expected_syntax.is_empty() {
        return Err("sentence case has no expected_syntax".to_string());
    }
    if case.expected_syntax.len() > tokens.len() {
        return Err(format!(
            "expected_syntax has {} entries but the sentence produced {} tokens",
            case.expected_syntax.len(),
            tokens.len()
        ));
    }
    for (i, exp) in case.expected_syntax.iter().enumerate() {
        let tok = &tokens[i];
        let Some(syn) = &tok.syntax else {
            return Err(format!(
                "token {i} '{}' has no syntax (pack missing the syntax component or sentence < 2 tokens)",
                tok.surface
            ));
        };
        if syn.head != exp.head {
            return Err(format!(
                "token {i} '{}': head {} ({}), expected {} ({})",
                tok.surface,
                syn.head,
                tokens
                    .get(syn.head as usize)
                    .map(|h| h.surface.as_str())
                    .unwrap_or("?"),
                exp.head,
                tokens
                    .get(exp.head as usize)
                    .map(|h| h.surface.as_str())
                    .unwrap_or("?")
            ));
        }
        if syn.relation != exp.relation {
            return Err(format!(
                "token {i} '{}': relation '{}', expected '{}'",
                tok.surface, syn.relation, exp.relation
            ));
        }
    }
    Ok(())
}

fn morphemes_match(expected: &[ExpectedMorpheme], actual: &[morph_core::schema::Morpheme]) -> bool {
    if expected.len() != actual.len() {
        return false;
    }
    expected.iter().zip(actual.iter()).all(|(e, a)| {
        MorphemeType::parse_str(&e.mtype) == a.morpheme_type && e.surface == a.surface
    })
}
