# Dictionaries: many sources behind every lookup

Approved by the maintainer 2026-12-26. Part 1 of 3; "Ask AI" and the everyday tools (pointing, Anki, audio, history) get their own designs.

## Why

Poppy should be the dictionary for the whole system, as Yomitan is for the browser, for people who read closely and do not want to leave the page. Today each word has one built-in entry, plus three medieval dictionaries for Arabic.

## Goals

- Download open dictionaries, or import your own: Yomitan, StarDict and TEI.
- Put them in order, switch them off, delete them.
- Every dictionary is searched with the base form (and Arabic root) Poppy finds: `وبكتابهم` opens `كتاب`.
- Every entry names its edition and licence and can be copied as a citation.
- The five languages: `de`, `en`, `ar`, `fa`, `ur`. macOS first; Android and iOS follow with their own plans.

**Not goals:** other languages; pictures, audio and Yomitan's own styling inside entries; frequency and pitch dictionaries; editing entries; syncing.
**Would be a failure:** a wall of text under every word; a slower popup; shipping a dictionary whose licence does not allow it.

## Approaches considered

|                                                            | Gain                                                                | Cost                                                |
| :--------------------------------------------------------- | :------------------------------------------------------------------ | :-------------------------------------------------- |
| Compile more dictionaries into the language packs          | One download                                                        | Slower lookups, large phone downloads, no imports   |
| Convert dictionaries ourselves and host the results        | Fastest to install                                                  | Hosting, and a release for every update             |
| **One importer for downloads and personal files (chosen)** | One code path; originals come from their publishers, pinned by hash | The first import takes time (German: 450 MB of XML) |

## How it works

- **Where:** `morph-core::dictionaries`, pure Rust with no network. The app downloads; the engine checks the hash and imports.
- **Storage:** one SQLite file per dictionary in `~/Library/Application Support/Poppy/Dictionaries/`, plus `library.json` for order and on/off. A damaged file affects only itself and is reported by name.
- **Entries** are stored as plain blocks (sense, example, note, text) with italic, bold and studied-language runs. No HTML reaches the apps.
- **Matching:** base form, then the unvowelled form, then the word as written; then the Arabic root, for dictionaries arranged by root. Spelling is folded with the engine's own per-language rules. Entries whose vowels match the reading come first.
- **Language:** taken from the file. If the file does not say, the reader is asked. It is never guessed.

## The reading view

Poppy's meaning stays first. Below it, "Dictionaries" lists one closed row per dictionary that has the word: name, and the start of its first meaning on one line. A row opens in place. Nothing appears when no dictionary has the word.

Reasons: an open wall of competing entries adds load without helping to pick a meaning, and a one-line preview lets readers choose without opening each. Rows open in place so the text and its explanation stay together (the split-attention effect of cognitive load theory).

## First downloads

| Dictionary                                                                       | Licence                              | Notes                    |
| :------------------------------------------------------------------------------- | :----------------------------------- | :----------------------- |
| Lane, _An Arabic-English Lexicon_ (1863), Perseus text with Alpheios corrections | CC BY-SA 3.0 US                      | By root; 38 files, 58 MB |
| FreeDict Arabic-English 0.6.3 (Arabeyes)                                         | GPL-2.0-or-later                     | 52,996 headwords         |
| FreeDict English-Arabic 0.6.3                                                    | As in the file's header; check first | 87,424 headwords         |
| FreeDict German-English 1.9-fd1 (Ding)                                           | GPL-3.0 and AGPL-3.0                 | 517,534 headwords        |
| FreeDict English-German 1.9-fd1 (Ding)                                           | As in the file's header; check first | 460,315 headwords        |
| Open English WordNet 2026                                                        | CC BY 4.0                            | English definitions      |

**Persian and Urdu have none yet.** FreeDict has no dictionary for either. Chicago's digital Steingass and Platts link to CC BY-NC-ND 2.0, so Poppy must not offer them. Readers can import their own files.

## Left to the builder

Colours and spacing follow `ReadingStyle`; exact wording follows the app's plain style.
