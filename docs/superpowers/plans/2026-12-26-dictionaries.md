# Dictionaries Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let readers on macOS download or import dictionaries and see them under every word, found by Poppy's base form.

**Architecture:** A new `dictionaries` module in `morph-core` imports each source format into one SQLite file per dictionary and looks words up. `morph-uniffi` exposes it. The macOS app downloads, manages and draws.

**Tech Stack:** Rust (rusqlite, serde_json, flate2, plus new pure-Rust `quick-xml`, `zip`, `tar`, `lzma-rs`, `sha2`), UniFFI 0.28, SwiftUI/AppKit.

**Spec:** `docs/superpowers/specs/2026-12-26-dictionaries-design.md`

## Global Constraints

- `AGENTS.md` applies in full: no network in `morph-core`, no morphology or SQLite in the apps, no edits to `tests/golden_tests.json`, no swallowed errors.
- Languages: `de`, `en`, `ar`, `fa`, `ur` only.
- Looking a word up in all installed dictionaries takes under 20 ms p99; analysis latency does not change.
- macOS 13 or later. Studied-language text is wrapped in U+2068 … U+2069.
- Never offer Steingass or Platts from DSAL, Hans Wehr, or any other source without a verified open licence.
- Commit steps apply only once the maintainer has agreed to commits on this branch.

## Review Focus

1. A Yomitan file without `sourceLanguage`: Poppy asks for the language, never guesses (Task 2).
2. Headwords spelled with vowels or another keyboard's letters (`كِتَاب`, `کتاب`): still found (Task 1).
3. A cut-off file, or Cancel halfway: no half dictionary remains and the others keep working (Task 2).
4. Importing the same dictionary again: replaced in place, order kept, no duplicate (Task 1).
5. StarDict entries in HTML or compressed as `.dict.dz`: clean text, no tags (Task 3).

---

### Task 1: The library: storage, order and lookup

**Files:**

- Create: `crates/morph-core/src/dictionaries/{mod.rs,model.rs,store.rs}`
- Modify: `crates/morph-core/src/lib.rs` (`pub mod dictionaries;`), `crates/morph-core/src/schema.rs` (error variants)
- Test: `crates/morph-core/tests/dictionaries.rs`

**Interfaces — Produces:**

```rust
pub enum RunStyle { Plain, Italic, Bold }
pub struct Run { pub text: String, pub style: RunStyle, pub studied: bool }   // studied = in the dictionary's language
pub enum BlockKind { Sense, Example, Note, Text }
pub struct Block { pub kind: BlockKind, pub number: Option<String>, pub runs: Vec<Run> }
pub struct NewEntry { pub headword: String, pub variants: Vec<String>, pub root: Option<String>,
                      pub word_class: Option<String>, pub source_id: Option<String>, pub score: i64, pub blocks: Vec<Block> }
pub struct DictionaryMeta { pub title: String, pub language: Language, pub edition: Option<String>, pub author: Option<String>,
                            pub license: Option<String>, pub url: Option<String>, pub format: String }
pub struct DictionaryInfo { pub id: String, pub meta: DictionaryMeta, pub entry_count: u64, pub size_bytes: u64, pub enabled: bool }
pub struct DictionaryEntry { pub headword: String, pub word_class: Option<String>, pub source_id: Option<String>, pub blocks: Vec<Block> }
pub struct DictionaryResult { pub dictionary: DictionaryInfo, pub preview: String, pub entries: Vec<DictionaryEntry> }
pub struct LookupTerms { pub language: Language, pub lemma: String, pub lemma_unvocalized: Option<String>,
                         pub surface: String, pub root: Option<String> }

pub fn lookup_key(text: &str, language: Language) -> String
impl Library {
    pub fn open(dir: &Path) -> Result<Library, MorphError>          // creates the folder
    pub fn damaged(&self) -> Vec<(String, String)>                  // (file name, reason)
    pub fn list(&self) -> Vec<DictionaryInfo>                       // reader's order
    pub fn add(&self, meta: DictionaryMeta, entries: &mut dyn Iterator<Item = Result<NewEntry, MorphError>>) -> Result<DictionaryInfo, MorphError>
    pub fn set_enabled(&self, id: &str, on: bool) -> Result<(), MorphError>
    pub fn set_order(&self, ids: &[String]) -> Result<(), MorphError>
    pub fn remove(&self, id: &str) -> Result<(), MorphError>
    pub fn lookup(&self, terms: &LookupTerms) -> Result<Vec<DictionaryResult>, MorphError>
}
pub fn citation(info: &DictionaryInfo, entry: &DictionaryEntry, accessed: &str) -> String
// new MorphError variants: DictionaryFormat { file: String, reason: String }, Cancelled
```

**Decisions:**

- `lookup_key`: `normalize_for_language` (Urdu: `normalize_urdu(text, false)`), minus ZWNJ, lowercased for `de`/`en`, whitespace collapsed.
- `id`: lowercase title and language code, joined by `-`, every other character replaced by `-`. The same id replaces the old file and keeps its place and on/off state. New dictionaries go last.
- `Library` is `Send + Sync` (`Mutex` around its state). Write to `<id>.poppydict.part`, then rename; delete the part file on any error. Entries go in one transaction, blocks as zlib JSON.
- Tables: `meta(key, value)`, `entries(id, headword, word_class, source_id, score, blocks_z)`, `keys(key, kind, entry_id)` with `kind` `'word'` or `'root'`, indexed on `(key, kind)`.
- `lookup` tries lemma, unvowelled lemma, surface, then root; the first that matches within a dictionary wins. Entries whose headword equals the lemma exactly come first, then by score, then source order. At most 20 entries per dictionary. Dictionaries of other languages or switched off are skipped.
- `preview`: text of the first `Sense` block (else the first block), cut at a word boundary to 90 characters plus `…`.

- [ ] **Step 1: Write failing tests** (temporary directory per test):
  - `finds_vowelled_and_foreign_keyboard_spellings`: entry `كِتَاب`; terms with lemma `كتاب`, and with `کتاب`, each return 1 entry (`ar`).
  - `exact_vowels_come_first`: entries `عَلَم` then `عِلْم`; lemma `عِلْم` gives `entries[0].headword == "عِلْم"`.
  - `root_is_used_when_the_word_is_missing`: entry `كَتَبَ` with root `كتب`; lemma `مكتوب`, root `ك-ت-ب` finds it. Root keys drop hyphens.
  - `importing_again_replaces_and_keeps_place`: add A, B, A; `list()` titles are `["A", "B"]` and A has the new entry count.
  - `failed_import_leaves_nothing`: an iterator that yields an `Err` second; `add` returns it, `list()` is empty, the folder has no `.part` file.
  - `damaged_file_does_not_hide_others`: overwrite A's file with `junk`, reopen; B still answers and `damaged()` names A's file.
  - `order_and_switch_survive_reopening`.
  - `citation_names_edition_licence_and_entry`: equals `“ذَا”, An Arabic-English Lexicon, ed. 1863 (Edward William Lane), entry n13601, CC BY-SA 3.0 US, https://example.org, accessed 2026-12-26.`; missing parts are left out with their punctuation.
- [ ] **Step 2:** `cargo test -p morph-core --test dictionaries` → fails to compile (`dictionaries` missing).
- [ ] **Step 3:** Implement the interface above.
- [ ] **Step 4:** Same command → all pass; `cargo clippy --workspace --all-targets -- -D warnings` is clean.
- [ ] **Step 5:** Commit `feat(core): dictionary library with ordered lookup`.

### Task 2: Importing, and the Yomitan format

**Files:**

- Create: `crates/morph-core/src/dictionaries/{import.rs,yomitan.rs}`
- Modify: `crates/morph-core/Cargo.toml` (`quick-xml`, `zip` with deflate only, `tar`, `lzma-rs`, `sha2`)
- Test: `crates/morph-core/tests/dictionaries.rs`

**Interfaces:**

- Consumes: Task 1's `Library::add`, `NewEntry`, `Block`, `DictionaryMeta`.
- Produces:

```rust
pub enum Format { Yomitan, StarDict, Tei, WordNet }
pub struct Preview { pub format: Format, pub title: String, pub language: Option<Language>, pub license: Option<String> }
pub trait Progress: Send + Sync { fn update(&self, entries_done: u64) -> bool }   // false = cancel
impl Library {
    pub fn inspect(&self, path: &Path) -> Result<Preview, MorphError>
    pub fn import(&self, path: &Path, language: Option<Language>, progress: &dyn Progress) -> Result<DictionaryInfo, MorphError>
}
```

**Decisions:**

- Accepts a file or a folder. Archives: `.zip`, `.tar.gz`, `.tar.xz`, `.gz`. Extract archives other than Yomitan's to a temporary folder inside the library folder, using only each member's file name, and always delete it. Refuse more than 4 GB unpacked.
- Recognise by content: `index.json` → Yomitan; `.ifo` → StarDict; root element `TEI` or `TEI.2` → TEI; `LexicalResource` → WordNet. Anything else: `DictionaryFormat` with reason `not a Yomitan, StarDict, TEI or WordNet dictionary`.
- `import` with no language in the call or the file: `DictionaryFormat` with reason `language not stated`. A language outside the five: reason `Poppy does not support <code>`. Accept two- and three-letter codes (`deu`/`ger`, `eng`, `ara`, `fas`/`per`/`pes`, `urd`).
- `Progress::update` is called every 1,000 entries; `false` gives `MorphError::Cancelled`.
- Yomitan term banks v3 are `[term, reading, definition tags, rules, score, glossary, sequence, term tags]`; v1 and v2 are refused with the version named. `reading` becomes a variant. Each glossary item is one `Sense` block. Structured content is flattened: `li` starts a block, `b`/`i` and `fontWeight`/`fontStyle` set the style, `br` is a space, `img` and `rt` are dropped. Items that are `[uninflected, rules]` arrays are skipped. A file with no term bank is refused: `no word entries (frequency, pitch and kanji dictionaries are not supported)`. `license` comes from `attribution`.

- [ ] **Step 1: Write failing tests** (build zips in the test):
  - `yomitan_entry_becomes_blocks`: glossary `["book", {"type":"structured-content","content":[{"tag":"ul","content":[{"tag":"li","content":"a letter"},{"tag":"li","content":{"tag":"i","content":"rare"}}]}]}]` gives three `Sense` texts `book`, `a letter`, `rare`, the last in italic.
  - `language_is_asked_for_not_guessed`: index without `sourceLanguage`: `inspect().language == None`, `import(None)` fails with `language not stated`, `import(Some(Ar))` works.
  - `cut_off_zip_leaves_nothing`: first half of a valid zip fails with `DictionaryFormat`; `list()` is empty and no temporary files remain.
  - `cancel_leaves_nothing`: 2,500 entries, `update` returns `false`; result is `Cancelled`, `list()` is empty.
  - `frequency_only_file_is_refused` and `unknown_file_is_refused`, checking the reasons above.
- [ ] **Step 2:** `cargo test -p morph-core --test dictionaries` → the new tests fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Tests and clippy pass; `cargo tree -p morph-core` shows no HTTP client and no C library besides SQLite.
- [ ] **Step 5:** Commit `feat(core): import Yomitan dictionaries`.

### Task 3: StarDict

**Files:** Create `crates/morph-core/src/dictionaries/stardict.rs`, `crates/morph-core/src/dictionaries/markup.rs`; test in `crates/morph-core/tests/dictionaries.rs`.

**Interfaces:**

- Consumes: Task 2's format detection.
- Produces: `pub(crate) fn blocks_from_markup(text: &str) -> Vec<Block>` in `markup.rs` (HTML, XDXF and Pango to blocks: `li`, `p`, `div`, `br` and `def` start a block, `b`/`i` set the style, entities are decoded, unknown tags are dropped but their text kept, unclosed tags tolerated).

**Decisions:** `.ifo` starts with `StarDict's dict ifo file`, version `2.4.2` or `3.0.0`. `.idx` (or `.idx.gz`): NUL-ended word, offset (32-bit, or 64-bit with `idxoffsetbits=64`), 32-bit size, big-endian. `.dict` or `.dict.dz` (gzip). `.syn` words become variants. Read types `m`, `t`, `y`, `x`, `h`, `g`; skip others by their length. With `sametypesequence`, letters are absent and the last field has no end mark. `m` text: one `Text` block per line. Offsets beyond the file: `DictionaryFormat`. The format does not state a language, so the reader is asked.

- [ ] **Step 1: Write failing tests:** `stardict_plain_with_synonym` (`.syn` word finds the entry); `stardict_html_dictzip_has_no_tags` (`<b>Buch</b>, <i>n.</i><br>book &amp; volume` in a gzipped `.dict.dz` gives runs without `<` and with `book & volume`); `stardict_offset_past_end_is_refused`; `stardict_64_bit_offsets`.
- [ ] **Step 2:** Run → fail. **Step 3:** Implement. **Step 4:** Tests and clippy pass.
- [ ] **Step 5:** Commit `feat(core): import StarDict dictionaries`.

### Task 4: TEI (FreeDict and Lane) and WordNet

**Files:** Create `crates/morph-core/src/dictionaries/{tei.rs,wordnet.rs}`; test in `crates/morph-core/tests/dictionaries.rs`.

**Interfaces:** Consumes Task 2's detection. Produces nothing new.

**Decisions:**

- Stream with `quick-xml`; never hold a whole file (German is 450 MB). External entities are not loaded.
- TEI P5 `entry`: `form/orth` headword, further `orth` variants, `gramGrp/pos` and `gen` word class, each `sense` one block of its `cit[@type="trans"]/quote` joined with `; `, `cit[@type="example"]` an `Example` (quote, then `—` and its translation), `note` and `usg` a `Note`, `xr` skipped. `xml:id` is the source id. Title, edition, author and `availability` (first `ref` text, else its text to 120 characters) come from the header. Language: `xml:lang` on `text`/`body`/`orth`, else a FreeDict file name such as `deu-eng.tei`.
- TEI P4 `entryFree` (Lane): `key` is the headword, `id` the source id, the enclosing `div2[@type="root"]/head` the root. Text runs in order; `hi[@rend="ital"]` italic, `foreign[@lang="ar"]` studied, `milestone[@unit="sense"]` starts a new `Sense`, `pb` dropped. A folder of many XML files is one dictionary, read in name order.
- WordNet LMF: first pass maps synset id to definition and examples; second pass joins each `LexicalEntry`'s senses, one `Sense` per sense plus up to 2 `Example` blocks. Metadata from `Lexicon` (`label`, `version`, `license`, `url`).

- [ ] **Step 1: Write failing tests** with excerpts of at most 30 lines from the real files, embedded in the test with a source comment: `freedict_senses_and_header` (`أعقف` → `Aduncous`, `Adunque`; edition `0.6.3`); `lane_finds_by_root_and_marks_arabic` (id `n13600`, headword `ذ`, first run `The ninth letter of the alphabet;` italic, `ذَالٌ` studied); `wordnet_joins_definition_and_examples` (`able` → its definition, 2 examples).
- [ ] **Step 2:** Run → fail. **Step 3:** Implement. **Step 4:** Tests and clippy pass.
- [ ] **Step 5:** Commit `feat(core): import TEI and WordNet dictionaries`.

### Task 5: Catalogue, command line and speed

**Files:**

- Create: `crates/morph-core/src/dictionaries/{catalogue.rs,catalogue.json}`
- Modify: `crates/morph-cli/src/main.rs`, `crates/morph-core/benches/latency_bench.rs`, `SPEC.md` (§9.1 and a new §12 "Dictionaries"), `THIRD_PARTY_NOTICES.md`

**Interfaces — Produces:**

```rust
pub struct CatalogueFile { pub url: String, pub sha512: String, pub size_bytes: u64 }
pub struct CatalogueItem { pub id: String, pub meta: DictionaryMeta, pub summary: String, pub files: Vec<CatalogueFile> }
pub fn catalogue() -> Result<Vec<CatalogueItem>, MorphError>
impl Library { pub fn import_catalogue_item(&self, item_id: &str, downloaded: &Path, progress: &dyn Progress) -> Result<DictionaryInfo, MorphError> }
```

`downloaded` is a folder holding the files under their URL file names. Every hash is checked before reading; a mismatch gives `DictionaryFormat` with reason `the download does not match its published checksum`. Catalogue metadata overrides the file's.

- [ ] **Step 1:** Read the licence in the headers of FreeDict `eng-ara` and `eng-deu`. Leave out either one if it is not GPL, AGPL, CC BY or CC BY-SA, and tell the maintainer.
- [ ] **Step 2:** Write `catalogue.json` for the dictionaries in the spec's table: FreeDict `src` archives with the URL, size and checksum in `https://freedict.org/freedict-database.json`; `https://en-word.net/static/english-wordnet-2026.xml.gz`; Lane's 38 `db/lexica/ara/lan/u*.xml` files from `raw.githubusercontent.com/alpheios-project/lan/7dd04e1182c13a4b0883978867d2a3b04616542a/`. Hash the last two with `shasum -a 512`.
- [ ] **Step 3:** Write failing tests `catalogue_is_complete` (each item has a licence, an `https` URL and a 128-character hash per file; none mentions `dsal`, `steingass`, `platts` or `wehr`) and `wrong_download_is_refused`; implement; pass.
- [ ] **Step 4:** Add `morph-cli dict list|inspect <path>|import <path> [--lang xx]|lookup <word> [--lang xx]`, each with `--library <dir>`.
- [ ] **Step 5:** Import all six for real. Record entry counts, time and size. Each count must be within 1% of the publisher's headword count, or the difference explained. Peak memory stays under 500 MB (`/usr/bin/time -l`). `dict lookup وبكتابهم --lang ar` shows Lane and FreeDict for `كتاب`.
- [ ] **Step 6:** Add a benchmark of `lookup` with all six enabled (skipped when they are not installed): upper estimate under 10 ms. `scripts/check-latency.sh` still passes.
- [ ] **Step 7:** Update `SPEC.md` and the notices with each source, licence and pinned version. Commit `feat: catalogue of open dictionaries`.

### Task 6: Bridge to the apps

**Files:** Modify `crates/morph-uniffi/src/lib.rs`; create `apps/macos/Sources/Bridge/DictionaryLibraryBridge.swift`; test in `crates/morph-uniffi/src/lib.rs`.

**Interfaces — Produces:** a `DictionaryLibrary` UniFFI object that delegates to Tasks 1–5, records mirroring their structs, and:

```rust
#[uniffi::export(callback_interface)] pub trait ImportProgress: Send + Sync { fn update(&self, entries_done: u64) -> bool; }
pub fn lookup(&self, parse: CandidateParse, surface: String) -> Result<Vec<DictionaryResult>, MorphError>
```

`lookup` builds `LookupTerms` from the parse, so apps hold no matching rules.

- [ ] **Step 1:** Failing test `lookup_uses_the_reading_not_the_written_word`: a library with `كتاب`, the first reading of `وبكتابهم` from `packs/`, one result.
- [ ] **Step 2:** Implement; `cargo test --workspace` and clippy pass; `./scripts/build-macos.sh` succeeds.
- [ ] **Step 3:** Commit `feat(uniffi): expose the dictionary library`.

### Task 7: Dictionaries in the reading view

**Files:**

- Create: `apps/macos/Sources/UI/Reading/DictionarySection.swift`, and its symlink in `apps/ios/Sources/PoppyCore/Reading/`
- Modify: `apps/macos/Sources/UI/Reading/ReadingView.swift` (after the meaning and form, before "Classical dictionaries"), `apps/macos/Sources/UI/PopupContentView.swift`, `apps/macos/Sources/PoppyApp.swift`
- Test: `apps/macos/Tests/DictionarySectionTests.swift`

**Interfaces:**

- Consumes: Task 6's `lookup` and `citation`.
- Produces: `ReadingView` gains `dictionaryResults: [DictionaryResult] = []` and `copyCitation: (DictionaryResult, DictionaryEntry) -> Void = { _, _ in }`, so iOS still compiles. `PopupViewModel` gains `@Published var dictionaryResults` and `var lookUpDictionaries: (CandidateParse, String) async throws -> [DictionaryResult]`.

**Decisions:** Look up off the main thread after the reading is on screen, again whenever the reading or word changes; drop an answer that belongs to an earlier word. Rows look like `ClassicalSection`'s: name in link colour, the one-line preview below it, "Read"/"Hide". An open row shows headword, word class, numbered senses, indented examples, then edition and licence in quiet text with a "Copy citation" button. One row is open at a time. A lookup error shows one line, "Dictionaries couldn't be searched: …". VoiceOver reads the row as name, preview, and "Open" or "Closed".

- [ ] **Step 1:** Failing tests: `lateAnswerForAnEarlierWordIsDropped`; `changingTheReadingLooksUpAgain`; `noSectionWithoutResults`; `studiedRunsAreIsolated` (text wrapped in U+2068 … U+2069).
- [ ] **Step 2:** Implement; `swift test` in `apps/macos` passes.
- [ ] **Step 3:** `./scripts/build-ios.sh` succeeds.
- [ ] **Step 4:** Commit `feat(macos): dictionaries under every word`.

### Task 8: The Dictionaries window

**Files:**

- Create: `apps/macos/Sources/UI/DictionariesView.swift`, `apps/macos/Sources/UI/DictionariesModel.swift`, `apps/macos/Sources/Dictionaries/DictionaryDownloader.swift`
- Modify: `apps/macos/Package.swift` (add `Dictionaries` to `sources`), `apps/macos/Sources/PoppyApp.swift` (menu item "Dictionaries…" above "Quick Guide…"), `README.md`, `SECURITY.md`, `CHANGELOG.md`
- Test: `apps/macos/Tests/DictionariesModelTests.swift`

**Interfaces:** Consumes Task 6. Produces `DictionaryDownloader.download(_ item: CatalogueItem, progress: @escaping (Double) -> Void) async throws -> URL` (a temporary folder, deleted by the caller after importing).

**Decisions:** One window, two parts. "Your dictionaries": a list to drag into order, a switch and a delete button (with confirmation) per row, licence and size below the name. "Get more": the catalogue by language with size, licence and Download; for Persian and Urdu the line "No open dictionary is available yet. You can import your own." "Import a file…" opens a panel, and a drop on the window works too. When the language is unknown, a picker asks "Which language does this dictionary explain?". Downloads and imports show progress with Cancel. Errors name the dictionary and stay until dismissed. The network is used only after Download is pressed, with no identifying headers.

- [ ] **Step 1:** Failing tests with a fake library and downloader: `unknownLanguageAsksBeforeImporting`; `cancelDeletesTheDownload`; `failedDownloadKeepsTheListAndSaysWhich`; `installedItemsAreNotOfferedAgain`.
- [ ] **Step 2:** Implement; `swift test` passes.
- [ ] **Step 3:** Reword the offline claims in `README.md` and `SECURITY.md`: lookups never use the network; dictionaries are downloaded only when asked. Add the changelog entry.
- [ ] **Step 4:** Run the app: download Lane, import a Yomitan file, look up `وبكتابهم` in another app, open Lane, copy a citation, reorder, switch off, restart. Check light and dark mode and VoiceOver.
- [ ] **Step 5:** Run every check in `AGENTS.md` §5 for Rust and macOS and report the output. Commit `feat(macos): download and import dictionaries`.
