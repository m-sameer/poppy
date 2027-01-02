<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/poppy-header-dark.svg" />
  <source media="(prefers-color-scheme: light)" srcset="assets/brand/poppy-header-light.svg" />
  <img alt="Poppy. Every word, taken apart. Arabic, German and Persian, offline." src="assets/brand/poppy-header-light.svg" width="100%" />
</picture>

<br />

**A popup dictionary that explains how a word is built, not only what it means.**

<!--[[[cog
import sys; sys.path.insert(0, 'scripts')
from readme_gen import build_badges
print(build_badges())
]]]-->
<p align="center">
  <a href="https://github.com/m-sameer/poppy/actions/workflows/ci.yml"><img src="https://github.com/m-sameer/poppy/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <img src="https://img.shields.io/badge/languages-3-800000" alt="languages: 3" />
  <img src="https://img.shields.io/badge/dictionaries-48-800000" alt="dictionaries: 48" />
  <img src="https://img.shields.io/badge/golden_tests-31-76542E" alt="golden tests: 31" />
  <img src="https://img.shields.io/badge/license-GPL_v3+-1E1C19" alt="license: GPL v3+" />
</p>
<!--[[[end]]] (sum: ygO+AdDowy)-->

[Install](#install) · [Examples](#examples) · [Features](#features) · [Dictionaries](#dictionaries) · [Build](#build-it-yourself) · [License](#license)

</div>

---

Select a word in any app and Poppy shows its parts, its dictionary form, its meaning and its grammar. Select a sentence and it shows how the words belong together. It runs on **macOS** and **Android** and in the **terminal**, and looks words up without a network connection.

## Examples

| | You select | Poppy takes it apart | Dictionary form | Grammar |
| :--- | :--- | :--- | :--- | :--- |
| **Arabic** | `وبكتابهم` | `و` and · `ب` with · `ك-ت-ب` in `فِعَال` · `هم` their | `كِتَاب` *book* | `N;MASC;SG;GEN;PSS3MP` |
| **German** | `Arbeitsvertragsrecht` | `Arbeit` · `s` · `vertrag` · `s` · `recht` | `Arbeitsvertragsrecht` *literally “work contract law”* | `N;NEUT;SG;NOM` |
| **German** | `aufgemacht` | `auf` · `ge` · `mach` · `t` | `aufmachen` *to open* | `V;V.PTCP;PST` |
| **Persian** | `کتابهایمان` | `کتاب` · `ها` · `ی` · `مان` our | `کتاب` *book* | `N;PL;PSS1P` |

Grammar can be shown in plain words or as [UniMorph](https://unimorph.github.io/) tags.

## Features

- **Arabic:** roots and patterns, attached particles and pronouns, and the traditional grammar (صرف) with all fourteen persons of a verb. Vowels come from [Ichkil](THIRD_PARTY_NOTICES.md), which also vowels names and words that are in no dictionary.
- **German:** compounds of any length with their linking letters, and separable verbs put back together.
- **Persian:** missing half-spaces restored, attached pronouns, ezafe and light verbs.
- **Sentences:** who does what, as links between the words. Uncertain links are marked.
- **Dictionaries:** your own files, or the ones below. Each opens at the dictionary form or the Arabic root, and you choose which appear under a word.
- **Type:** Arabic in Amiri or [Tashkeel Kitab](https://github.com/ieasybooks/tashkeel-kitab), with coloured vowel marks if you like.

Some extras need a model. Poppy downloads one only when you ask for it, and checks it before use:

| Extra | Size | License |
| :--- | ---: | :--- |
| Case endings and sentence links for Arabic (CAMeLBERT-Mix) | 110 MB | MIT |
| Arabic voice ([Bayan](https://github.com/Amawawdeh/bayan-arabic-tts)) | 212 MB | see its page |
| Meanings ranked by context (E5-Small) | 129 MB | MIT |

Sentences can be translated on the device. Explanations from an online model are off until you enter your own key.

## Install

### macOS

```bash
brew install --cask m-sameer/poppy/poppy   # the app
brew install m-sameer/poppy/poppy-cli      # the command line tool, optional
```

Select text anywhere and press `⌘⇧D`. More in [docs/install-macos.md](docs/install-macos.md).

### Android

Install the APK from the [latest release](https://github.com/m-sameer/poppy/releases/latest), select text in any app and tap **Poppy**. More in [docs/install-android.md](docs/install-android.md).

### Terminal

```bash
morph-cli analyze --packs ./packs "وبكتابهم"                  # one word
morph-cli sentence --packs ./packs "Er hat das Fenster aufgemacht."
morph-cli sarf --packs ./packs "كتب"                          # traditional Arabic grammar
morph-cli dict import ./my-dictionary.zip --lang ar           # add your own dictionary
morph-cli dict lookup --packs ./packs "وبكتابهم"
```

## Dictionaries

Poppy for macOS reads Yomitan, StarDict, TEI and WordNet files. It can also download these, from al-Khalīl's *Kitāb al-ʿAyn* to Lane, and checks each file by its SHA-512 sum:

<details>
<summary>All dictionaries</summary>

<!--[[[cog
import sys; sys.path.insert(0, 'scripts')
from readme_gen import build_dictionaries_table
print(build_dictionaries_table())
]]]-->
| Dictionary | Author | About | License |
| :--- | :--- | :--- | :--- |
| [An Arabic-English Lexicon](https://github.com/alpheios-project/lan) | Edward William Lane | Classical Arabic lexicon arranged by root (Perseus text with Alpheios corrections). | CC BY-SA 3.0 US |
| [An Advanced Learner's Arabic-English Dictionary](https://github.com/alpheios-project/sal) | H. Anthony Salmoné | Concise Arabic-English dictionary arranged by root (Perseus text). | CC BY-SA 3.0 US |
| [FreeDict Arabic-English](https://freedict.org/downloads/) | Arabeyes / FreeDict | Open Arabic-English dictionary (~53,000 headwords). | GPL-2.0-or-later |
| [FreeDict German-English](https://freedict.org/downloads/) | Frank Richter (Ding) / FreeDict | Comprehensive German-English dictionary (~517,000 headwords). | GPL-3.0-or-later / AGPL-3.0-or-later |
| [Kitāb al-ʿAyn](https://shamela.ws/book/1459) | al-Khalīl b. Aḥmad, d. 786 | General dictionary, in Arabic (5,698 entries). | Public domain |
| [Jamharat al-Lugha](https://shamela.ws/book/2504) | Ibn Durayd, d. 933 | General dictionary, in Arabic (4,737 entries). | Public domain |
| [Tahdhīb al-Lugha](https://shamela.ws/book/2503) | al-Azharī, d. 980 | General dictionary, in Arabic (5,510 entries). | Public domain |
| [al-Muḥīṭ fī l-Lugha](https://shamela.ws/book/78) | al-Ṣāḥib b. ʿAbbād, d. 995 | General dictionary, in Arabic (4,724 entries). | Public domain |
| [Mujmal al-Lugha](https://shamela.ws/book/3304) | Ibn Fāris, d. 1004 | General dictionary, in Arabic (5,564 entries). | Public domain |
| [al-Muḥkam wa-l-Muḥīṭ al-Aʿẓam](https://shamela.ws/book/3498) | Ibn Sīda, d. 1066 | General dictionary, in Arabic (6,120 entries). | Public domain |
| [Asās al-Balāgha](https://shamela.ws/book/5737) | al-Zamakhsharī, d. 1143 | General dictionary, in Arabic (3,702 entries). | Public domain |
| [Shams al-ʿUlūm](https://shamela.ws/book/6064) | Nashwān al-Ḥimyarī, d. 1178 | General dictionary, in Arabic (28,653 entries). | Public domain |
| [al-ʿUbāb al-Zākhir](https://shamela.ws/book/732) | al-Ṣaghānī, d. 1252 | General dictionary, in Arabic (1,571 entries). | Public domain |
| [al-Takmila wa-l-Dhayl wa-l-Ṣila](https://shamela.ws/book/5506) | al-Ṣaghānī, d. 1252 | General dictionary, in Arabic (8,692 entries). | Public domain |
| [al-Shawārid](https://shamela.ws/book/6072) | al-Ṣaghānī, d. 1252 | General dictionary, in Arabic (1,191 entries). | Public domain |
| [Mukhtār al-Ṣiḥāḥ](https://shamela.ws/book/6059) | Zayn al-Dīn al-Rāzī, d. 1268 | General dictionary, in Arabic (3,459 entries). | Public domain |
| [Lisān al-ʿArab](https://shamela.ws/book/1462) | Ibn Manẓūr, d. 1311 | General dictionary, in Arabic (9,035 entries). | Public domain |
| [al-Qāmūs al-Muḥīṭ](https://shamela.ws/book/2558) | al-Fīrūzābādī, d. 1414 | General dictionary, in Arabic (9,331 entries). | Public domain |
| [Tāj al-ʿArūs](https://shamela.ws/book/2502) | Murtaḍā al-Zabīdī, d. 1790 | General dictionary, in Arabic (11,593 entries). | Public domain |
| [Muʿjam Matn al-Lugha](https://shamela.ws/book/6546) | Aḥmad Riḍā, d. 1953 | General dictionary, in Arabic (3,085 entries). | Public domain |
| [Muʿjam Taymūr al-Kabīr](https://shamela.ws/book/8496) | Aḥmad Taymūr, d. 1930 | Colloquial Egyptian, in Arabic (4,039 entries). | Public domain |
| [Masāʾil Nāfiʿ b. al-Azraq](https://shamela.ws/book/6106) | ʿAbdullāh b. ʿAbbās, d. 687 | Words of the Quran, in Arabic (251 entries). | Public domain |
| [Tuḥfat al-Arīb](https://shamela.ws/book/4963) | Abū Ḥayyān al-Gharnāṭī, d. 1344 | Words of the Quran, in Arabic (1,106 entries). | Public domain |
| [al-Muhadhdhab](https://shamela.ws/book/6218) | al-Suyūṭī, d. 1505 | Words of the Quran, in Arabic (67 entries). | Public domain |
| [Mufradāt al-Qurʾān](https://shamela.ws/book/8044) | Ḥamīd al-Dīn al-Farāhī, d. 1930 | Words of the Quran, in Arabic (153 entries). | Public domain |
| [Gharīb al-Ḥadīth](https://shamela.ws/book/1186) | Abū ʿUbayd, d. 838 | Words of Hadith, in Arabic (1,253 entries). | Public domain |
| [Gharīb al-Ḥadīth (al-Ḥarbī)](https://shamela.ws/book/4875) | Ibrāhīm al-Ḥarbī, d. 898 | Words of Hadith, in Arabic (323 entries). | Public domain |
| [al-Gharībayn fī l-Qurʾān wa-l-Ḥadīth](https://shamela.ws/book/5232) | Abū ʿUbayd al-Harawī, d. 1011 | Words of Hadith, in Arabic (2,936 entries). | Public domain |
| [Majmaʿ al-Gharāʾib](https://shamela.ws/book/6861) | ʿAbd al-Ghāfir al-Fārisī, d. 1135 | Words of Hadith, in Arabic (3,094 entries). | Public domain |
| [al-Fāʾiq fī Gharīb al-Ḥadīth](https://shamela.ws/book/2498) | al-Zamakhsharī, d. 1143 | Words of Hadith, in Arabic (2,537 entries). | Public domain |
| [Mashāriq al-Anwār](https://shamela.ws/book/3846) | al-Qāḍī ʿIyāḍ, d. 1149 | Words of Hadith, in Arabic (2,515 entries). | Public domain |
| [al-Majmūʿ al-Mughīth](https://shamela.ws/book/5305) | Abū Mūsā al-Madīnī, d. 1185 | Words of Hadith, in Arabic (2,422 entries). | Public domain |
| [al-Nihāya fī Gharīb al-Ḥadīth](https://shamela.ws/book/6151) | Ibn al-Athīr, d. 1210 | Words of Hadith, in Arabic (4,277 entries). | Public domain |
| [Majmaʿ Biḥār al-Anwār](https://shamela.ws/book/4992) | al-Fattinī, d. 1578 | Words of Hadith, in Arabic (5,968 entries). | Public domain |
| [Ṭilbat al-Ṭalaba](https://shamela.ws/book/2082) | Abū Ḥafṣ al-Nasafī, d. 1142 | Words of law books, in Arabic (1,596 entries). | Public domain |
| [al-Mughrib fī Tartīb al-Muʿrib](https://shamela.ws/book/2990) | al-Muṭarrizī, d. 1213 | Words of law books, in Arabic (2,324 entries). | Public domain |
| [al-Miṣbāḥ al-Munīr](https://shamela.ws/book/4518) | al-Fayyūmī, d. 1368 | Words of law books, in Arabic (2,925 entries). | Public domain |
| [al-Taʿrīfāt](https://shamela.ws/book/2570) | al-Sharīf al-Jurjānī, d. 1413 | Technical terms, in Arabic (1,798 entries). | Public domain |
| [Muʿjam Maqālīd al-ʿUlūm](https://shamela.ws/book/2508) | al-Suyūṭī, d. 1505 | Technical terms, in Arabic (1,594 entries). | Public domain |
| [al-Tawqīf ʿalā Muhimmāt al-Taʿārīf](https://shamela.ws/book/3879) | al-Munāwī, d. 1622 | Technical terms, in Arabic (2,922 entries). | Public domain |
| [al-Kulliyyāt](https://shamela.ws/book/2506) | Abū l-Baqāʾ al-Kafawī, d. 1683 | Technical terms, in Arabic (1,227 entries). | Public domain |
| [Dastūr al-ʿUlamāʾ](https://shamela.ws/book/2507) | Aḥmadnagarī, 18th century | Technical terms, in Arabic (2,479 entries). | Public domain |
| [Kashshāf Iṣṭilāḥāt al-Funūn](https://shamela.ws/book/1649) | al-Tahānawī, d. 1777 | Technical terms, in Arabic (3,022 entries). | Public domain |
| [al-Aḍdād](https://shamela.ws/book/5288) | Ibn al-Anbārī, d. 940 | Words with two opposite meanings, in Arabic (333 entries). | Public domain |
| [al-Munajjad fī l-Lugha](https://shamela.ws/book/7416) | Kurāʿ al-Naml, d. 922 | Words with several meanings, in Arabic (739 entries). | Public domain |
| [Muʿjam Mā Istaʿjam](https://shamela.ws/book/4395) | al-Bakrī, d. 1094 | Places, in Arabic (3,667 entries). | Public domain |
| [Muʿjam al-Buldān](https://shamela.ws/book/6159) | Yāqūt al-Ḥamawī, d. 1229 | Places, in Arabic (11,964 entries). | Public domain |
| [Marāṣid al-Iṭṭilāʿ](https://shamela.ws/book/4298) | Ṣafī al-Dīn al-Baghdādī, d. 1338 | Places, in Arabic (10,825 entries). | Public domain |
<!--[[[end]]] (sum: X3sHdcZ7wD)-->

</details>

## Language packs

<!--[[[cog
import sys; sys.path.insert(0, 'scripts')
from readme_gen import build_packs_table
print(build_packs_table())
]]]-->
| Language | Words | Inflected forms | Origins | Examples | Size | One word | 128 words |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **Arabic** | 36,753 | 25,000 | 9,268 | 5,593 | 37 MB | 0.04 ms | 7.4 ms |
| **German** | 80,356 | 274,881 | 66,750 | 16,928 | 45 MB | 0.07 ms | 2.2 ms |
| **Persian** | 30,106 | 40,467 | 12,475 | 4,227 | 10 MB | 0.01 ms | 6.0 ms |
<!--[[[end]]] (sum: //MayOW4GQ)-->

The times are measured on an Apple M1 Pro. Continuous integration fails if any case takes more than 20 ms.

## How it works

```mermaid
flowchart LR
    ETL["data_pipeline (Python)<br/>open datasets to language packs"] --> CORE["morph-core (Rust)<br/>analysis, no network"]
    CORE --> CLI["morph-cli"]
    CORE --> UNIFFI["morph-uniffi"]
    UNIFFI --> MAC["macOS app<br/>SwiftUI"]
    UNIFFI --> IOS["iOS app<br/>SwiftUI, from source"]
    UNIFFI --> AND["Android app<br/>Jetpack Compose"]
```

No analysis is made up: every one comes from the data in a pack. Packs are files beside the program, never part of it, so their licenses stay separate. The details are in [SPEC.md](SPEC.md) and [docs/pack-format.md](docs/pack-format.md).

## Build it yourself

You need Rust, Python 3.11 or later, and Xcode or the Android SDK for the apps.

```bash
# Language packs
for lang in ar de fa; do
  python3 -m data_pipeline.build_pack --lang "$lang"
  python3 -m data_pipeline.common.enrich_pack --lang "$lang"
  python3 -m data_pipeline.common.verify_pack "packs/$lang.pack"
done

# macOS
./scripts/build-macos.sh && ./scripts/bundle-macos-app.sh

# Android
./scripts/build-android.sh && (cd apps/android && ./gradlew assembleDebug)
```

Tests, code style and commit messages are described in [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Poppy's code is under the [GNU GPL, version 3 or later](LICENSE). Releases up to 0.3.1 are also available under MIT or Apache-2.0. Each language pack keeps the licenses of its sources:

<details>
<summary>Datasets and their licenses</summary>

<!--[[[cog
import sys; sys.path.insert(0, 'scripts')
from readme_gen import build_licenses_table
print(build_licenses_table())
]]]-->
| Language | Datasets | Licenses |
| :--- | :--- | :--- |
| **Arabic** | CAMeL Morph MSA v1.0 (LREC-COLING 2024 open MSA DB), Apertium Arabic Morphological Dictionary (apertium-ara), UniMorph Arabic (ara), Kaikki.org Arabic Wiktionary (wiktextract), Maqāyīs al-Lugha, al-Ṣiḥāḥ, Mufradāt Alfāẓ al-Qurʾān, Ichkil v0.3.0 (Arabic vowelling model), Extended Quranic Treebank, Kaikki.org English Wiktionary (wiktextract) | CC BY 4.0; CC BY-SA 3.0; CC BY-SA 4.0 / GFDL; GPL-3.0; MIT; MIT / CC BY 4.0 (treebank); GPL (Quranic Arabic Corpus) |
| **German** | Kaikki.org German Wiktionary (wiktextract), UniMorph German (deu), DEMorphy / german-morph-dictionaries, CharSplit German Compound Splitter Model, Universal Dependencies v2.14 German-GSD (train), Universal Dependencies v2.14 German-GSD (dev), Universal Dependencies v2.14 German-GSD (test) | CC BY-SA 3.0; CC BY-SA 4.0; CC BY-SA 4.0 / GFDL; MIT |
| **Persian** | Kaikki.org Persian Wiktionary (wiktextract), Hazm Persian Verb Stems (verbs.dat), Hazm Persian Word Frequency Lexicon (words.dat), UniMorph Persian (fas), Apertium Persian Monodix (apertium-pes), Universal Dependencies Persian-PerDT (UD v2.14) (train), Universal Dependencies Persian-PerDT (UD v2.14) (dev), Universal Dependencies Persian-PerDT (UD v2.14) (test) | CC BY-SA 3.0; CC BY-SA 4.0; CC BY-SA 4.0 / GFDL; GPL-3.0; MIT |
<!--[[[end]]] (sum: kjxw7xjt0o)-->

</details>

---

[Specification](SPEC.md) · [Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Code of Conduct](CODE_OF_CONDUCT.md) · [Security](SECURITY.md) · [Third-party notices](THIRD_PARTY_NOTICES.md) · [Citation](CITATION.cff)
