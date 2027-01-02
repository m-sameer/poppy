# Third-Party Notices & Linguistic Dataset Attribution

Poppy's source code (`crates/`, `data_pipeline/`, `apps/`, `scripts/`) is free software under the **GNU General Public License, version 3 or later** (see [`LICENSE`](LICENSE)). Releases up to 0.3.1 were published under MIT OR Apache-2.0 and stay available on those terms.

Compiled offline language packs (`packs/<lang>.pack/`) are standalone data artifacts loaded dynamically from disk at runtime—never embedded into compiled binaries—to preserve clean data/code license isolation. Every compiled pack includes its own `LICENSE-<lang>.txt` and `manifest.json` with exact dataset provenance and SHA-256 checksums.

## Linguistic Datasets

| Language                          | Dataset                                                                                      | License                                                                       | Attribution                                                                                      |
| :-------------------------------- | :------------------------------------------------------------------------------------------- | :---------------------------------------------------------------------------- | :----------------------------------------------------------------------------------------------- |
| German (`de`)                     | Kaikki.org German Wiktionary (`wiktextract`)                                                 | CC BY-SA 4.0 / GFDL                                                           | Wiktionary contributors via Kaikki.org (Tatu Ylonen)                                             |
| German (`de`)                     | UniMorph `deu`                                                                               | CC BY-SA 3.0                                                                  | UniMorph Project (`unimorph/deu`)                                                                |
| German (`de`)                     | DEMorphy / `german-morph-dictionaries`                                                       | MIT / CC BY-SA 4.0                                                            | Duygu Altinok (`DuyguA/german-morph-dictionaries`)                                               |
| German (`de`)                     | CharSplit                                                                                    | MIT                                                                           | Don Tuggener (`dtuggener/CharSplit`)                                                             |
| English (`en`)                    | Kaikki.org English Wiktionary (`wiktextract`)                                                | CC BY-SA 4.0 / GFDL                                                           | Wiktionary contributors via Kaikki.org (Tatu Ylonen)                                             |
| English (`en`)                    | UniMorph `eng`                                                                               | CC BY-SA 3.0                                                                  | UniMorph Project (`unimorph/eng`)                                                                |
| English (`en`)                    | Universal Dependencies English-EWT r2.14 (trains the sentence links; attests everyday words) | CC BY-SA 4.0                                                                  | Universal Dependencies, `UD_English-EWT`; built on the English Web Treebank                      |
| Arabic (`ar`)                     | CAMeL Morph open MSA database                                                                | CC BY 4.0                                                                     | CAMeL Lab, NYU Abu Dhabi (`CAMeL-Lab/camel_morph`)                                               |
| Arabic (`ar`)                     | Apertium `apertium-ara`                                                                      | GPL-3.0                                                                       | Apertium Project (`apertium/apertium-ara`)                                                       |
| Arabic (`ar`)                     | UniMorph `ara`                                                                               | CC BY-SA 3.0                                                                  | UniMorph Project (`unimorph/ara`)                                                                |
| Arabic (`ar`)                     | Kaikki.org Arabic Wiktionary (`wiktextract`)                                                 | CC BY-SA 4.0 / GFDL                                                           | Wiktionary contributors via Kaikki.org (Tatu Ylonen)                                             |
| Arabic (`ar`)                     | Ichkil v0.3.0 (vowelling model, weights converted to int8)                                   | MIT                                                                           | Maaouia BenHamed (`ichkil/ichkil`)                                                               |
| Arabic (`ar`)                     | Extended Quranic Treebank (trains the sentence links)                                        | MIT / CC BY 4.0 as published; derived from the Quranic Arabic Corpus, GNU GPL | Treebank authors; Quranic Arabic Corpus by Kais Dukes (`corpus.quran.com`)                       |
| Arabic (`ar`)                     | Maqāyīs al-Lugha, al-Ṣiḥāḥ, Mufradāt Alfāẓ al-Qurʾān                                         | Public domain texts; digital copy GPL-3.0                                     | Ibn Fāris, al-Jawharī, al-Rāghib al-Iṣfahānī; copy from `wizsk/arabic_lexicons`                  |
| Arabic (`ar`), optional downloads | 44 classical dictionaries from the Shamela library                                           | Public domain texts; dataset MIT                                              | Authors listed in `data_pipeline/lexica/books.py`; `AuthenticIlm/Shamela4_Full_DB`, `shamela.ws` |
| Arabic (`ar`), optional download  | Salmoné, _An Advanced Learner's Arabic-English Dictionary_                                   | CC BY-SA 3.0 US                                                               | Perseus Digital Library, Tufts University; `alpheios-project/sal`                                |
| Persian (`fa`)                    | Hazm (`verbs.dat`, `words.dat`)                                                              | MIT                                                                           | Roshan Research / Sobhe (`roshan-research/hazm`)                                                 |
| Persian (`fa`)                    | Apertium `apertium-pes`                                                                      | GPL-3.0                                                                       | Apertium Project (`apertium/apertium-pes`)                                                       |
| Persian (`fa`)                    | UniMorph `fas`                                                                               | CC BY-SA 3.0                                                                  | UniMorph Project (`unimorph/fas`)                                                                |
| Persian (`fa`)                    | Kaikki.org Persian Wiktionary (`wiktextract`)                                                | CC BY-SA 4.0 / GFDL                                                           | Wiktionary contributors via Kaikki.org (Tatu Ylonen)                                             |
| Persian (`fa`)                    | Universal Dependencies Persian-PerDT r2.14 (trains the sentence links)                       | CC BY-SA 4.0                                                                  | Universal Dependencies, `UD_Persian-PerDT`; built on the Persian Dependency Treebank (Dadegan)   |
| Urdu (`ur`)                       | Apertium `apertium-urd`                                                                      | GPL-3.0                                                                       | Apertium Project (`apertium/apertium-urd`)                                                       |
| Urdu (`ur`)                       | UniMorph `urd`                                                                               | CC BY-SA 3.0                                                                  | UniMorph Project (`unimorph/urd`)                                                                |
| Urdu (`ur`)                       | Kaikki.org Urdu Wiktionary (`wiktextract`)                                                   | CC BY-SA 4.0 / GFDL                                                           | Wiktionary contributors via Kaikki.org (Tatu Ylonen)                                             |

## Fonts

Bundled unmodified in the apps under the SIL Open Font License 1.1 (`assets/fonts/OFL.txt`):

| Font                    | Used for                           | Copyright                                   |
| :---------------------- | :--------------------------------- | :------------------------------------------ |
| Amiri 1.003             | Arabic                             | The Amiri Project Authors                   |
| IranNastaliq 1.5        | Persian                            | Information Technology Organization of Iran |
| Gulzar 1.002            | Urdu                               | The Gulzar Project Authors                  |
| Noto Sans Arabic Medium | Arabic grammar terms at label size | The Noto Project Authors                    |

## Explicitly Excluded Datasets

To ensure Poppy remains 100% open-source and redistributable, the following non-open datasets are **strictly prohibited** and enforced via automated blocklists in `data_pipeline/common/download.py` and `data_pipeline/common/verify_pack.py`:

- **LDC SAMA / CAMeL `calima-msa-s31`** (proprietary LDC license)
- **CLE Urdu Lexical Data** (academic/non-commercial restriction)
