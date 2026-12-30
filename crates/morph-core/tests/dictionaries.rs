use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use flate2::write::GzEncoder;
use flate2::Compression;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use morph_core::dictionaries::import::NoopProgress;
use morph_core::dictionaries::{
    catalogue, citation, Block, BlockKind, DictionaryEntry, DictionaryInfo, DictionaryMeta, Format,
    Library, LookupTerms, NewEntry, Progress, Run, RunStyle,
};
use morph_core::schema::{Language, MorphError};

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_dir(name: &str) -> PathBuf {
    let n = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "poppy-dict-test-{}-{}-{n}",
        std::process::id(),
        name
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn sample_meta(title: &str, lang: Language) -> DictionaryMeta {
    DictionaryMeta {
        title: title.to_string(),
        language: lang,
        edition: Some("1.0".to_string()),
        author: Some("Tester".to_string()),
        license: Some("CC BY-SA 4.0".to_string()),
        url: Some("https://example.org".to_string()),
        format: "test".to_string(),
    }
}

fn simple_entry(hw: &str, sense: &str) -> NewEntry {
    NewEntry {
        headword: hw.to_string(),
        variants: vec![],
        root: None,
        word_class: None,
        source_id: None,
        score: 0,
        blocks: vec![Block {
            kind: BlockKind::Sense,
            number: None,
            runs: vec![Run::plain(sense)],
        }],
    }
}

// --- Task 1 tests ---

#[test]
fn finds_vowelled_and_foreign_keyboard_spellings() {
    let dir = temp_dir("vowelled");
    let lib = Library::open(&dir).unwrap();
    let entries = vec![Ok(simple_entry("كِتَاب", "book"))];
    lib.add(
        sample_meta("TestAr", Language::Ar),
        &mut entries.into_iter(),
    )
    .unwrap();

    for query in ["كتاب", "کتاب"] {
        let res = lib
            .lookup(&LookupTerms {
                language: Language::Ar,
                lemma: query.to_string(),
                lemma_unvocalized: None,
                surface: query.to_string(),
                root: None,
            })
            .unwrap();
        assert_eq!(res.len(), 1, "expected match for {query}");
        assert_eq!(res[0].entries.len(), 1);
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn exact_vowels_come_first() {
    let dir = temp_dir("exact-vowels");
    let lib = Library::open(&dir).unwrap();
    let entries = vec![
        Ok(simple_entry("عَلَم", "flag")),
        Ok(simple_entry("عِلْم", "knowledge")),
    ];
    lib.add(
        sample_meta("Vowels", Language::Ar),
        &mut entries.into_iter(),
    )
    .unwrap();

    let res = lib
        .lookup(&LookupTerms {
            language: Language::Ar,
            lemma: "عِلْم".to_string(),
            lemma_unvocalized: Some("علم".to_string()),
            surface: "علم".to_string(),
            root: None,
        })
        .unwrap();
    assert_eq!(res[0].entries[0].headword, "عِلْم");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn root_is_used_when_the_word_is_missing() {
    let dir = temp_dir("root-fallback");
    let lib = Library::open(&dir).unwrap();
    let mut e = simple_entry("كَتَبَ", "to write");
    e.root = Some("كتب".to_string());
    lib.add(
        sample_meta("LaneTest", Language::Ar),
        &mut vec![Ok(e)].into_iter(),
    )
    .unwrap();

    let res = lib
        .lookup(&LookupTerms {
            language: Language::Ar,
            lemma: "مكتوب".to_string(),
            lemma_unvocalized: None,
            surface: "مكتوب".to_string(),
            root: Some("ك-ت-ب".to_string()),
        })
        .unwrap();
    assert_eq!(res.len(), 1);
    assert_eq!(res[0].entries[0].headword, "كَتَبَ");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn importing_again_replaces_and_keeps_place() {
    let dir = temp_dir("replace-order");
    let lib = Library::open(&dir).unwrap();
    lib.add(
        sample_meta("A", Language::De),
        &mut vec![Ok(simple_entry("Haus", "house"))].into_iter(),
    )
    .unwrap();
    lib.add(
        sample_meta("B", Language::De),
        &mut vec![Ok(simple_entry("Buch", "book"))].into_iter(),
    )
    .unwrap();
    lib.add(
        sample_meta("A", Language::De),
        &mut vec![
            Ok(simple_entry("Haus", "house")),
            Ok(simple_entry("Baum", "tree")),
        ]
        .into_iter(),
    )
    .unwrap();

    let list = lib.list();
    let titles: Vec<&str> = list.iter().map(|d| d.meta.title.as_str()).collect();
    assert_eq!(titles, vec!["A", "B"]);
    assert_eq!(list[0].entry_count, 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn failed_import_leaves_nothing() {
    let dir = temp_dir("failed-import");
    let lib = Library::open(&dir).unwrap();
    let items: Vec<Result<NewEntry, MorphError>> = vec![
        Ok(simple_entry("Haus", "house")),
        Err(MorphError::Cancelled),
    ];
    let err = lib
        .add(sample_meta("Fail", Language::De), &mut items.into_iter())
        .unwrap_err();
    assert!(matches!(err, MorphError::Cancelled));
    assert!(lib.list().is_empty());
    let has_part = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().ends_with(".part"));
    assert!(!has_part);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn damaged_file_does_not_hide_others() {
    let dir = temp_dir("damaged");
    let lib = Library::open(&dir).unwrap();
    let a = lib
        .add(
            sample_meta("A", Language::De),
            &mut vec![Ok(simple_entry("Haus", "house"))].into_iter(),
        )
        .unwrap();
    lib.add(
        sample_meta("B", Language::De),
        &mut vec![Ok(simple_entry("Haus", "home"))].into_iter(),
    )
    .unwrap();
    drop(lib);

    fs::write(dir.join(format!("{}.poppydict", a.id)), b"junk").unwrap();
    let reopened = Library::open(&dir).unwrap();
    assert_eq!(reopened.damaged().len(), 1);
    assert!(reopened.damaged()[0].0.contains(&a.id));
    let res = reopened
        .lookup(&LookupTerms {
            language: Language::De,
            lemma: "Haus".to_string(),
            lemma_unvocalized: None,
            surface: "Haus".to_string(),
            root: None,
        })
        .unwrap();
    assert_eq!(res.len(), 1);
    assert_eq!(res[0].dictionary.meta.title, "B");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn order_and_switch_survive_reopening() {
    let dir = temp_dir("persist-order");
    let lib = Library::open(&dir).unwrap();
    let a = lib
        .add(
            sample_meta("A", Language::De),
            &mut vec![Ok(simple_entry("Haus", "house"))].into_iter(),
        )
        .unwrap();
    let b = lib
        .add(
            sample_meta("B", Language::De),
            &mut vec![Ok(simple_entry("Haus", "home"))].into_iter(),
        )
        .unwrap();
    lib.set_order(&[b.id.clone(), a.id.clone()]).unwrap();
    lib.set_enabled(&a.id, false).unwrap();
    drop(lib);

    let reopened = Library::open(&dir).unwrap();
    let list = reopened.list();
    assert_eq!(list[0].id, b.id);
    assert_eq!(list[1].id, a.id);
    assert!(!list[1].enabled);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn citation_names_edition_licence_and_entry() {
    let info = DictionaryInfo {
        id: "lane-ar".to_string(),
        meta: DictionaryMeta {
            title: "An Arabic-English Lexicon".to_string(),
            language: Language::Ar,
            edition: Some("1863".to_string()),
            author: Some("Edward William Lane".to_string()),
            license: Some("CC BY-SA 3.0 US".to_string()),
            url: Some("https://example.org".to_string()),
            format: "tei".to_string(),
        },
        entry_count: 1,
        size_bytes: 100,
        enabled: true,
    };
    let entry = DictionaryEntry {
        headword: "ذَا".to_string(),
        word_class: None,
        source_id: Some("n13601".to_string()),
        blocks: vec![],
    };
    assert_eq!(
        citation(&info, &entry, "2026-12-26"),
        "“ذَا”, An Arabic-English Lexicon, ed. 1863 (Edward William Lane), entry n13601, CC BY-SA 3.0 US, https://example.org, accessed 2026-12-26."
    );
}

// --- Task 2 tests (Yomitan) ---

fn write_zip(path: &PathBuf, files: &[(&str, &[u8])]) {
    let f = File::create(path).unwrap();
    let mut zw = ZipWriter::new(f);
    let opts = SimpleFileOptions::default();
    for (name, content) in files {
        zw.start_file(*name, opts).unwrap();
        zw.write_all(content).unwrap();
    }
    zw.finish().unwrap();
}

#[test]
fn yomitan_entry_becomes_blocks() {
    let dir = temp_dir("yomitan-blocks");
    let zip_path = dir.join("yom.zip");
    let index = r#"{"title":"YomTest","format":3,"sourceLanguage":"ar","attribution":"CC BY 4.0"}"#;
    let bank = r#"[["كتاب","", "n", "", 10, ["book", {"type":"structured-content","content":[{"tag":"ul","content":[{"tag":"li","content":"a letter"},{"tag":"li","content":{"tag":"i","content":"rare"}}]}]}], 1, ""]]"#;
    write_zip(
        &zip_path,
        &[
            ("index.json", index.as_bytes()),
            ("term_bank_1.json", bank.as_bytes()),
        ],
    );

    let lib = Library::open(&dir).unwrap();
    lib.import(&zip_path, None, &NoopProgress).unwrap();
    let res = lib
        .lookup(&LookupTerms {
            language: Language::Ar,
            lemma: "كتاب".to_string(),
            lemma_unvocalized: None,
            surface: "كتاب".to_string(),
            root: None,
        })
        .unwrap();
    let blocks = &res[0].entries[0].blocks;
    let texts: Vec<String> = blocks.iter().map(|b| b.plain_text()).collect();
    assert_eq!(texts, vec!["book", "a letter", "rare"]);
    assert_eq!(blocks[2].runs[0].style, RunStyle::Italic);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn language_is_asked_for_not_guessed() {
    let dir = temp_dir("yomitan-nolang");
    let zip_path = dir.join("nolang.zip");
    let index = r#"{"title":"NoLang","format":3}"#;
    let bank = r#"[["كتاب","", "n", "", 0, ["book"], 1, ""]]"#;
    write_zip(
        &zip_path,
        &[
            ("index.json", index.as_bytes()),
            ("term_bank_1.json", bank.as_bytes()),
        ],
    );

    let lib = Library::open(&dir).unwrap();
    let prev = lib.inspect(&zip_path).unwrap();
    assert_eq!(prev.format, Format::Yomitan);
    assert_eq!(prev.language, None);

    let err = lib.import(&zip_path, None, &NoopProgress).unwrap_err();
    assert!(
        matches!(err, MorphError::DictionaryFormat { ref reason, .. } if reason.contains("language not stated"))
    );

    let info = lib
        .import(&zip_path, Some(Language::Ar), &NoopProgress)
        .unwrap();
    assert_eq!(info.meta.language, Language::Ar);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cut_off_zip_and_cancel_leave_nothing() {
    let dir = temp_dir("cutoff-cancel");
    let zip_path = dir.join("full.zip");
    let mut rows = Vec::new();
    for i in 0..2500 {
        rows.push(format!(r#"["word{i}","","n","",0,["def {i}"],{i},""]"#));
    }
    let bank = format!("[{}]", rows.join(","));
    let index = r#"{"title":"BigYom","format":3,"sourceLanguage":"de"}"#;
    write_zip(
        &zip_path,
        &[
            ("index.json", index.as_bytes()),
            ("term_bank_1.json", bank.as_bytes()),
        ],
    );

    // Cut-off zip
    let raw = fs::read(&zip_path).unwrap();
    let cut_path = dir.join("cut.zip");
    fs::write(&cut_path, &raw[..raw.len() / 2]).unwrap();
    let lib = Library::open(&dir).unwrap();
    assert!(matches!(
        lib.import(&cut_path, None, &NoopProgress),
        Err(MorphError::DictionaryFormat { .. })
    ));
    assert!(lib.list().is_empty());

    // Cancel halfway
    struct CancelImmediately;
    impl Progress for CancelImmediately {
        fn update(&self, _done: u64) -> bool {
            false
        }
    }
    assert!(matches!(
        lib.import(&zip_path, None, &CancelImmediately),
        Err(MorphError::Cancelled)
    ));
    assert!(lib.list().is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn frequency_only_and_unknown_files_are_refused() {
    let dir = temp_dir("refused");
    let freq_zip = dir.join("freq.zip");
    write_zip(
        &freq_zip,
        &[
            (
                "index.json",
                br#"{"title":"Freq","format":3,"sourceLanguage":"de"}"#,
            ),
            ("term_meta_bank_1.json", b"[]"),
        ],
    );
    let lib = Library::open(&dir).unwrap();
    let err = lib.import(&freq_zip, None, &NoopProgress).unwrap_err();
    assert!(
        matches!(err, MorphError::DictionaryFormat { ref reason, .. } if reason.contains("no word entries"))
    );

    let junk = dir.join("notes.txt");
    fs::write(&junk, b"hello world").unwrap();
    let err2 = lib.inspect(&junk).unwrap_err();
    assert!(
        matches!(err2, MorphError::DictionaryFormat { ref reason, .. } if reason.contains("not a Yomitan, StarDict, TEI or WordNet dictionary"))
    );
    let _ = fs::remove_dir_all(&dir);
}

// --- Task 3 tests (StarDict) ---

#[test]
fn stardict_html_dictzip_and_synonym() {
    let dir = temp_dir("stardict");
    let sd_dir = dir.join("sd");
    fs::create_dir_all(&sd_dir).unwrap();
    let payload = b"<b>Buch</b>, <i>n.</i><br>book &amp; volume";
    fs::write(
        sd_dir.join("test.ifo"),
        "StarDict's dict ifo file\nversion=2.4.2\nbookname=SDTest\nwordcount=1\nidxfilesize=13\nsametypesequence=h\n",
    )
    .unwrap();
    let mut idx = Vec::new();
    idx.extend_from_slice(b"Buch\0");
    idx.extend_from_slice(&0u32.to_be_bytes());
    idx.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    fs::write(sd_dir.join("test.idx"), &idx).unwrap();

    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(payload).unwrap();
    fs::write(sd_dir.join("test.dict.dz"), gz.finish().unwrap()).unwrap();

    let mut syn = Vec::new();
    syn.extend_from_slice(b"Buecher\0");
    syn.extend_from_slice(&0u32.to_be_bytes());
    fs::write(sd_dir.join("test.syn"), &syn).unwrap();

    let lib = Library::open(&dir).unwrap();
    lib.import(&sd_dir, Some(Language::De), &NoopProgress)
        .unwrap();

    let res = lib
        .lookup(&LookupTerms {
            language: Language::De,
            lemma: "Buecher".to_string(),
            lemma_unvocalized: None,
            surface: "Buecher".to_string(),
            root: None,
        })
        .unwrap();
    assert_eq!(res.len(), 1);
    let joined: String = res[0].entries[0]
        .blocks
        .iter()
        .map(|b| b.plain_text())
        .collect::<Vec<_>>()
        .join(" | ");
    assert!(!joined.contains('<'));
    assert!(joined.contains("book & volume"));
    let _ = fs::remove_dir_all(&dir);
}

// --- Task 4 tests (TEI FreeDict & Lane, WordNet) ---

#[test]
fn freedict_lane_and_wordnet_importers() {
    let dir = temp_dir("tei-wn");
    let lib = Library::open(&dir).unwrap();

    // FreeDict TEI P5 excerpt
    let fd_path = dir.join("ara-eng.tei");
    fs::write(
        &fd_path,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<TEI xmlns="http://www.tei-c.org/ns/1.0">
  <teiHeader><fileDesc><titleStmt><title>FreeDict Arabic-English</title></titleStmt>
  <editionStmt><edition>0.6.3</edition></editionStmt>
  <publicationStmt><availability><p><ref>GPL-2.0-or-later</ref></p></availability></publicationStmt>
  </fileDesc></teiHeader>
  <text xml:lang="ar"><body>
    <entry><form><orth>أعقف</orth></form>
      <sense><cit type="trans"><quote>Aduncous</quote></cit><cit type="trans"><quote>Adunque</quote></cit></sense>
    </entry>
  </body></text>
</TEI>"#,
    )
    .unwrap();
    let fd_info = lib.import(&fd_path, None, &NoopProgress).unwrap();
    assert_eq!(fd_info.meta.edition.as_deref(), Some("0.6.3"));
    let fd_res = lib
        .lookup(&LookupTerms {
            language: Language::Ar,
            lemma: "أعقف".to_string(),
            lemma_unvocalized: None,
            surface: "أعقف".to_string(),
            root: None,
        })
        .unwrap();
    let fd_txt = fd_res[0].entries[0].blocks[0].plain_text();
    assert!(fd_txt.contains("Aduncous") && fd_txt.contains("Adunque"));

    // Lane TEI P4 excerpt
    let lane_path = dir.join("u0630.xml");
    fs::write(
        &lane_path,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<TEI.2><teiHeader><fileDesc><titleStmt><title>Lane Lexicon</title></titleStmt></fileDesc></teiHeader>
<text><body><div1><div2 type="root"><head>ذ</head>
<entryFree id="n13600" key="ذ"><hi rend="ital">The ninth letter of the alphabet;</hi> called <foreign lang="ar">ذَالٌ</foreign></entryFree>
</div2></div1></body></text></TEI.2>"#,
    )
    .unwrap();
    lib.import(&lane_path, Some(Language::Ar), &NoopProgress)
        .unwrap();
    let lane_res = lib
        .lookup(&LookupTerms {
            language: Language::Ar,
            lemma: "ذ".to_string(),
            lemma_unvocalized: None,
            surface: "ذ".to_string(),
            root: Some("ذ".to_string()),
        })
        .unwrap();
    let lane_entry = &lane_res[0].entries[0];
    assert_eq!(lane_entry.source_id.as_deref(), Some("n13600"));
    assert_eq!(lane_entry.blocks[0].runs[0].style, RunStyle::Italic);
    assert!(lane_entry.blocks[0]
        .runs
        .iter()
        .any(|r| r.studied && r.text.contains("ذَالٌ")));

    // WordNet LMF excerpt
    let wn_path = dir.join("wn.xml");
    fs::write(
        &wn_path,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<LexicalResource><Lexicon id="dewn" label="MiniWN" language="de" version="2026" license="CC BY 4.0">
  <LexicalEntry id="e1"><Lemma writtenForm="fähig" partOfSpeech="a"/><Sense id="s1" synset="ss1"/></LexicalEntry>
  <Synset id="ss1"><Definition>having the means or skill</Definition><Example>Ex 1</Example><Example>Ex 2</Example></Synset>
</Lexicon></LexicalResource>"#,
    )
    .unwrap();
    lib.import(&wn_path, None, &NoopProgress).unwrap();
    let wn_res = lib
        .lookup(&LookupTerms {
            language: Language::De,
            lemma: "fähig".to_string(),
            lemma_unvocalized: None,
            surface: "fähig".to_string(),
            root: None,
        })
        .unwrap();
    assert_eq!(wn_res[0].entries[0].blocks.len(), 3); // 1 sense + 2 examples
    let _ = fs::remove_dir_all(&dir);
}

// --- Task 5 tests (Catalogue) ---

#[test]
fn catalogue_is_complete_and_wrong_download_is_refused() {
    let items = catalogue().unwrap();
    assert!(!items.is_empty());
    for item in &items {
        assert!(item
            .meta
            .license
            .as_deref()
            .map(|s| !s.is_empty())
            .unwrap_or(false));
        assert!(!item.files.is_empty());
        let json_str = serde_json::to_string(item).unwrap().to_ascii_lowercase();
        for forbidden in ["dsal", "steingass", "platts", "wehr"] {
            assert!(
                !json_str.contains(forbidden),
                "forbidden source {forbidden} in catalogue"
            );
        }
        for f in &item.files {
            assert!(f.url.starts_with("https://"));
            assert_eq!(f.sha512.len(), 128);
        }
    }

    let dir = temp_dir("wrong-hash");
    let dl = dir.join("dl");
    fs::create_dir_all(&dl).unwrap();
    let first = &items[1]; // freedict-arabic-english-ar (1 file)
    let fname = first.files[0].url.rsplit('/').next().unwrap();
    fs::write(dl.join(fname), b"tampered bytes").unwrap();

    let lib = Library::open(&dir).unwrap();
    let err = lib
        .import_catalogue_item(&first.id, &dl, &NoopProgress)
        .unwrap_err();
    assert!(matches!(
        err,
        MorphError::DictionaryFormat { ref reason, .. } if reason.contains("checksum")
    ));
    let _ = fs::remove_dir_all(&dir);
}
