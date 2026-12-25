//! Traditional Arabic morphology (ṣarf) for one dictionary entry (`SPEC.md §4.2.1`).
//!
//! Every form is built from the pack's own stems, endings and compatibility tables, the ones
//! the analyzer reads words with. Verbal nouns, participles and the vowels of a basic verb come
//! from `sarf_verbs`. Nothing is shown when the pack has no data for it.

use std::collections::HashMap;

use unicode_normalization::UnicodeNormalization;

use crate::labels;
use crate::pack::{ArabicAffixRow, ArabicTables, SarfEntry, SarfStem};
use crate::schema::{Language, PartOfSpeech, Sarf, SarfFact, SarfForm, SarfPerson};

/// The fourteen persons in the order every ṣarf table uses: feature tags, English, pronoun, name.
const PERSONS: [(&[&str], &str, &str, &str); 14] = [
    (&["3", "MASC", "SG"], "he", "هُوَ", "مفرد مذكر غائب"),
    (
        &["3", "MASC", "DU"],
        "they two (m.)",
        "هُمَا",
        "مثنى مذكر غائب",
    ),
    (&["3", "MASC", "PL"], "they (m.)", "هُمْ", "جمع مذكر غائب"),
    (&["3", "FEM", "SG"], "she", "هِيَ", "مفرد مؤنث غائب"),
    (
        &["3", "FEM", "DU"],
        "they two (f.)",
        "هُمَا",
        "مثنى مؤنث غائب",
    ),
    (&["3", "FEM", "PL"], "they (f.)", "هُنَّ", "جمع مؤنث غائب"),
    (&["2", "MASC", "SG"], "you (m.)", "أَنْتَ", "مفرد مذكر مخاطب"),
    (&["2", "DU"], "you two", "أَنْتُمَا", "مثنى مخاطب"),
    (
        &["2", "MASC", "PL"],
        "you all (m.)",
        "أَنْتُمْ",
        "جمع مذكر مخاطب",
    ),
    (&["2", "FEM", "SG"], "you (f.)", "أَنْتِ", "مفرد مؤنث مخاطب"),
    (&["2", "DU"], "you two", "أَنْتُمَا", "مثنى مخاطب"),
    (
        &["2", "FEM", "PL"],
        "you all (f.)",
        "أَنْتُنَّ",
        "جمع مؤنث مخاطب",
    ),
    (&["1", "SG"], "I", "أَنَا", "متكلم وحده"),
    (&["1", "PL"], "we", "نَحْنُ", "متكلم مع غيره"),
];
const HE: &[&str] = PERSONS[0].0;
const YOU: &[&str] = PERSONS[6].0;

/// Pack pattern of a derived verb: its باب, Western number, and past and present measure.
fn verb_family(pattern: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match pattern {
        "فَعَّل" => ("التفعيل", "II", "فَعَّلَ يُفَعِّلُ"),
        "فاعَل" => ("المفاعلة", "III", "فَاعَلَ يُفَاعِلُ"),
        "أَفْعَل" => ("الإفعال", "IV", "أَفْعَلَ يُفْعِلُ"),
        "تَفَعّل" => ("التفعُّل", "V", "تَفَعَّلَ يَتَفَعَّلُ"),
        "تَفاعَل" => ("التفاعُل", "VI", "تَفَاعَلَ يَتَفَاعَلُ"),
        "اِنْفَعَل" => ("الانفعال", "VII", "اِنْفَعَلَ يَنْفَعِلُ"),
        "اِفْتَعَل" => ("الافتعال", "VIII", "اِفْتَعَلَ يَفْتَعِلُ"),
        "اِفْعَلّ" => ("الافعلال", "IX", "اِفْعَلَّ يَفْعَلُّ"),
        "اِسْتَفْعَل" => ("الاستفعال", "X", "اِسْتَفْعَلَ يَسْتَفْعِلُ"),
        "اِفْعَوْعَل" => ("الافعيعال", "XII", "اِفْعَوْعَلَ يَفْعَوْعِلُ"),
        "فَعْلَل" => ("الفعللة", "Iq", "فَعْلَلَ يُفَعْلِلُ"),
        "تَفَعْلَل" => ("التفعلُل", "IIq", "تَفَعْلَلَ يَتَفَعْلَلُ"),
        "اِفْعَنْلَل" => ("الافعنلال", "IIIq", "اِفْعَنْلَلَ يَفْعَنْلِلُ"),
        "اِفْعَلَلّ" => ("الافعلَّال", "IVq", "اِفْعَلَلَّ يَفْعَلِلُّ"),
        _ => return None,
    })
}

/// The six families of basic verbs: model verb and measure.
fn basic_family(vowels: &str) -> Option<(&'static str, &'static str)> {
    Some(match vowels {
        "a~u" => ("نَصَرَ يَنْصُرُ", "فَعَلَ يَفْعُلُ"),
        "a~i" => ("ضَرَبَ يَضْرِبُ", "فَعَلَ يَفْعِلُ"),
        "a~a" => ("فَتَحَ يَفْتَحُ", "فَعَلَ يَفْعَلُ"),
        "i~a" => ("سَمِعَ يَسْمَعُ", "فَعِلَ يَفْعَلُ"),
        "u~u" => ("كَرُمَ يَكْرُمُ", "فَعُلَ يَفْعُلُ"),
        "i~i" => ("حَسِبَ يَحْسِبُ", "فَعِلَ يَفْعِلُ"),
        _ => return None,
    })
}

fn is_weak(letter: &str) -> bool {
    matches!(letter, "و" | "ي")
}

fn weak_name(letter: &str) -> &'static str {
    if letter == "و" {
        "واوي"
    } else {
        "يائي"
    }
}

/// The kinds a root belongs to in the traditional division (الأقسام السبعة).
fn root_type(root: &str) -> Option<(String, String)> {
    let letters: Vec<&str> = root.split('-').collect();
    if letters.len() == 4 {
        return Some(if letters[0] == letters[2] && letters[1] == letters[3] {
            (
                "رباعي مضاعف".into(),
                "four letters, a pair said twice".into(),
            )
        } else {
            ("رباعي".into(), "four letters".into())
        });
    }
    let [first, middle, last] = letters[..] else {
        return None;
    };
    let mut terms: Vec<String> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let mut add = |term: String, note: String| {
        terms.push(term);
        notes.push(note);
    };
    let place = ["first", "middle", "last"];
    for (i, (letter, name)) in [first, middle, last]
        .iter()
        .zip(["الفاء", "العين", "اللام"])
        .enumerate()
    {
        if matches!(*letter, "أ" | "ء" | "ؤ" | "ئ" | "إ" | "آ") {
            add(
                format!("مهموز {name}"),
                format!("the {} letter is a hamza", place[i]),
            );
        }
    }
    if middle == last {
        add("مضاعف".into(), "the last two letters are the same".into());
    }
    match (is_weak(first), is_weak(middle), is_weak(last)) {
        (_, true, true) if middle != last => {
            add("لفيف مقرون".into(), "the last two letters are weak".into())
        }
        (true, false, true) => add(
            "لفيف مفروق".into(),
            "the first and last letters are weak".into(),
        ),
        (true, false, false) => add(
            format!("مثال {}", weak_name(first)),
            format!("the first letter is a weak {}", labels::isolate(first)),
        ),
        (_, true, false) => add(
            format!("أجوف {}", weak_name(middle)),
            format!("the middle letter is a weak {}", labels::isolate(middle)),
        ),
        (false, false, true) => add(
            format!("ناقص {}", weak_name(last)),
            format!("the last letter is a weak {}", labels::isolate(last)),
        ),
        _ => {}
    }
    if terms.is_empty() {
        return Some((
            "صحيح سالم".into(),
            "sound: no weak letter, hamza or doubling".into(),
        ));
    }
    Some((terms.join("، "), notes.join("; ")))
}

fn fact(label: &str, term: impl Into<String>, note: impl Into<String>) -> SarfFact {
    SarfFact {
        label: label.to_string(),
        term: term.into(),
        note: note.into(),
    }
}

struct Conjugator<'a> {
    tables: &'a ArabicTables,
    entry: &'a SarfEntry,
    /// Prefixes of the present, by the person they mark.
    present: HashMap<Vec<&'a str>, Vec<&'a ArabicAffixRow>>,
    /// The empty prefix, which the other tenses take.
    bare: Vec<&'a ArabicAffixRow>,
    suffixes: HashMap<Vec<&'a str>, Vec<&'a ArabicAffixRow>>,
}

fn by_tags<'a>(
    rows: impl Iterator<Item = &'a ArabicAffixRow>,
) -> HashMap<Vec<&'a str>, Vec<&'a ArabicAffixRow>> {
    let mut out: HashMap<_, Vec<_>> = HashMap::new();
    for row in rows {
        let key = tag_key(row.unimorph_tags.iter().map(String::as_str));
        out.entry(key).or_default().push(row);
    }
    out
}

fn tag_key<'a>(tags: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut key: Vec<&str> = tags.filter(|t| !t.is_empty()).collect();
    key.sort_unstable();
    key
}

impl<'a> Conjugator<'a> {
    fn new(tables: &'a ArabicTables, entry: &'a SarfEntry) -> Self {
        let prefixes = |empty: bool| {
            let tables = tables.prefixes.iter();
            tables
                .filter(move |(key, _)| key.is_empty() == empty)
                .flat_map(|(_, rows)| rows)
        };
        Self {
            tables,
            entry,
            // The first letter of أَخَذَ sits with the prefix in the pack: يَأْ + خُذ.
            present: by_tags(
                prefixes(false).filter(|r| r.morphemes.iter().skip(1).all(|m| m.gloss == "stem")),
            ),
            bare: prefixes(true)
                .filter(|r| r.unimorph_tags.is_empty() && r.morphemes.is_empty())
                .collect(),
            suffixes: by_tags(tables.suffixes.values().flatten()),
        }
    }

    /// The verb in one tense, voice and person; empty when the pack has none.
    fn form(&self, tense: &str, mood: &str, passive: bool, person: &[&str]) -> String {
        let person = || person.iter().copied();
        let prefixes = if tense == "PRS" {
            self.present.get(&tag_key(person().chain(["PRS"])))
        } else {
            Some(&self.bare)
        };
        let suffixes = self.suffixes.get(&tag_key(person().chain([tense, mood])));
        let (Some(prefixes), Some(suffixes)) = (prefixes, suffixes) else {
            return String::new();
        };
        let mut found: Vec<String> = Vec::new();
        for stem in &self.entry.stems {
            let has = |tag: &str| stem.tags.iter().any(|t| t == tag);
            if !has(tense) || has("PASS") != passive {
                continue;
            }
            for prefix in prefixes {
                if !self
                    .tables
                    .compat_ab
                    .is_compatible(prefix.cat_id, stem.cat_id)
                {
                    continue;
                }
                for suffix in suffixes {
                    if self
                        .tables
                        .compat_bc
                        .is_compatible(stem.cat_id, suffix.cat_id)
                        && self
                            .tables
                            .compat_ac
                            .is_compatible(prefix.cat_id, suffix.cat_id)
                    {
                        let stem = self.open_doubled(tense, passive, &stem.vocalized);
                        let word = format!("{}{stem}{}", prefix.vocalized, suffix.vocalized);
                        found.push(tidy(&word));
                    }
                }
            }
        }
        // Endings come out of a hash map. Shortest first keeps the ordinary form in front.
        found.sort_by_key(|f| (f.chars().count(), f.clone()));
        found.into_iter().next().unwrap_or_default()
    }

    /// مَسَّ on the family of سَمِعَ opens to مَسِسْتُ. The pack gives every doubled verb مَسَسْتُ.
    fn open_doubled(&self, tense: &str, passive: bool, stem: &str) -> String {
        let letters: Vec<char> = stem.chars().collect();
        match letters[..] {
            [first, '\u{064E}', middle, '\u{064E}', last]
                if tense == "PST"
                    && !passive
                    && middle == last
                    && self.entry.vowels.as_deref() == Some("i~a") =>
            {
                format!("{first}\u{064E}{middle}\u{0650}{last}")
            }
            _ => stem.to_string(),
        }
    }

    /// The command. For أَفْعَلَ it is made from the jussive, as grammars teach it (تُحْزِنْ, so
    /// أَحْزِنْ), because the pack's own stems give اِحْزِنْ, which is wrong.
    fn command(&self, person: &[&str]) -> String {
        if self.entry.pattern.as_deref() != Some("أَفْعَل") {
            return self.form("IMP", "IND", false, person);
        }
        let jussive = self.form("PRS", "JUSS", false, person);
        let Some(rest) = jussive.strip_prefix("تُ") else {
            return String::new();
        };
        let first_root_letter = self.entry.root.as_deref().and_then(|r| r.chars().next());
        if let Some(rest) = rest.strip_prefix("ؤْ") {
            format!("آ{rest}")
        } else if let (Some(rest), Some(letter @ ('و' | 'ي'))) =
            (rest.strip_prefix('و'), first_root_letter)
        {
            format!("أَ{letter}\u{0652}{}", rest.trim_start_matches('\u{0652}'))
        } else {
            format!("أَ{rest}")
        }
    }
}

/// Written as in a printed table: marks in Unicode order, none on a letter that only lengthens
/// the vowel before it (يُوقَى, not يُوْقَى).
fn tidy(word: &str) -> String {
    let letters: Vec<char> = word.nfc().collect();
    let mut out = String::with_capacity(word.len());
    for (i, ch) in letters.iter().enumerate() {
        let on_alif = i > 1 && matches!(letters[i - 1], 'ا' | 'ى');
        let lengthens = i > 1
            && matches!(
                (letters[i - 2], letters[i - 1]),
                ('\u{064F}', 'و') | ('\u{0650}', 'ي')
            );
        if !(lengthens && *ch == '\u{0652}'
            || on_alif && matches!(ch, '\u{064E}'..='\u{0650}' | '\u{0652}'))
        {
            out.push(*ch);
        }
    }
    out
}

/// `كَتَب-ُ` and `أَحَد_1` without the pack's own marks.
fn headword(entry: &str) -> &str {
    entry.split(['-', '_']).next().unwrap_or(entry)
}

/// What the reader's own word is: tense, mood, voice and person of a verb.
fn verb_form(tags: &[String]) -> Option<(String, String)> {
    let last = |options: &[&str]| {
        tags.iter()
            .rev()
            .find(|t| options.contains(&t.as_str()))
            .map_or("", String::as_str)
    };
    let command = tags.iter().any(|t| t == "IMP");
    // سَيَكْتُبُ is a present with a particle in front, so FUT counts as one.
    let tense = last(&["PST", "PRS", "FUT"]);
    let past = tense == "PST";
    let mut term = if command {
        "فعل أمر".to_string()
    } else if past {
        "فعل ماضٍ".to_string()
    } else if !tense.is_empty() {
        match last(&["IND", "SBJV", "JUSS"]) {
            "SBJV" => "فعل مضارع منصوب",
            "JUSS" => "فعل مضارع مجزوم",
            "IND" => "فعل مضارع مرفوع",
            _ => "فعل مضارع",
        }
        .to_string()
    } else {
        return None;
    };
    if !command {
        term += if tags.iter().any(|t| t == "PASS") {
            "، مبني للمجهول"
        } else {
            "، مبني للمعلوم"
        };
    }
    let (person, number, gender) = (
        last(&["1", "2", "3"]),
        last(&["SG", "DU", "PL"]),
        last(&["MASC", "FEM"]),
    );
    if let Some(found) = PERSONS.iter().find(|(p, ..)| {
        let has = |tag: &str| p.contains(&tag);
        has(person) && has(number) && (has(gender) || !(has("MASC") || has("FEM")))
    }) {
        term = format!("{term}، {}", found.3);
    }
    let words = labels::form_label(Language::Ar, PartOfSpeech::Verb, tags);
    Some((term, words.trim_start_matches("verb, ").to_string()))
}

fn verb(entry: &SarfEntry, tables: &ArabicTables, tags: &[String]) -> Sarf {
    let mut facts = Vec::new();
    if let Some((term, note)) = verb_form(tags) {
        facts.push(fact("This form", term, note));
    }
    let pattern = entry.pattern.as_deref().unwrap_or("");
    let basic = pattern == "فَعَل";
    let family = verb_family(pattern);
    let four = entry.root.as_deref().unwrap_or("").split('-').count() == 4;
    if basic || family.is_some() {
        let bare = basic || pattern == "فَعْلَل";
        let term = format!(
            "{} {}",
            if four { "رباعي" } else { "ثلاثي" },
            if bare { "مجرد" } else { "مزيد فيه" }
        );
        let count = if four { "four" } else { "three" };
        let added = if bare {
            "nothing added"
        } else {
            "with added letters"
        };
        facts.push(fact(
            "Build",
            term,
            format!("{count} root letters, {added}"),
        ));
    }
    if basic {
        let vowels = entry.vowels.as_deref().unwrap_or("");
        if let Some((model, measure)) = basic_family(vowels) {
            let (past, present) = vowels.split_once('~').unwrap_or(("", ""));
            let note = format!("Form I, middle vowel {past} in the past, {present} in the present");
            facts.push(fact("Verb family", format!("باب {model}"), note));
            facts.push(fact("Measure", measure, ""));
        }
    } else if let Some((name, number, measure)) = family {
        facts.push(fact(
            "Verb family",
            format!("باب {name}"),
            format!("Form {number}"),
        ));
        facts.push(fact("Measure", measure, ""));
    }
    if let Some((term, note)) = entry.root.as_deref().and_then(root_type) {
        facts.push(fact("Root type", term, note));
    }

    let conjugator = Conjugator::new(tables, entry);
    let mut forms = Vec::new();
    let mut add = |label: &str, term: &str, form: String| {
        if !form.is_empty() {
            forms.push(SarfForm {
                label: label.to_string(),
                term: term.to_string(),
                form,
            });
        }
    };
    add("Past", "الماضي", conjugator.form("PST", "", false, HE));
    add(
        "Present",
        "المضارع",
        conjugator.form("PRS", "IND", false, HE),
    );
    add("Verbal noun", "المصدر", entry.masdars.join("، "));
    add("Active participle", "اسم الفاعل", entry.active.join("، "));
    add(
        "Past passive",
        "الماضي المجهول",
        conjugator.form("PST", "", true, HE),
    );
    add(
        "Present passive",
        "المضارع المجهول",
        conjugator.form("PRS", "IND", true, HE),
    );
    add(
        "Passive participle",
        "اسم المفعول",
        entry.passive.join("، "),
    );
    add("Command", "الأمر", conjugator.command(YOU));
    let forbidden = conjugator.form("PRS", "JUSS", false, YOU);
    if !forbidden.is_empty() {
        add("Prohibition", "النهي", format!("لَا {forbidden}"));
    }
    let persons: Vec<SarfPerson> = PERSONS
        .iter()
        .map(|(tags, english, pronoun, term)| SarfPerson {
            person: english.to_string(),
            pronoun: pronoun.to_string(),
            term: term.to_string(),
            past: conjugator.form("PST", "", false, tags),
            present: conjugator.form("PRS", "IND", false, tags),
            command: if tags[0] == "2" {
                conjugator.command(tags)
            } else {
                String::new()
            },
        })
        .filter(|p| !(p.past.is_empty() && p.present.is_empty()))
        .collect();
    Sarf {
        facts,
        forms,
        persons,
    }
}

fn noun(entry: &SarfEntry, tags: &[String], pattern: Option<&str>) -> Sarf {
    let has = |tag: &str| tags.iter().any(|t| t == tag);
    let measure = |raw: &str| crate::analyzers::arabic::written_pattern(raw);
    let mut facts = Vec::new();
    for (kind, verb) in &entry.derived_from {
        let Some(verb) = verb else {
            facts.push(fact("Kind", "اسم تفضيل", "comparative or superlative"));
            continue;
        };
        let (term, english) = match kind.as_str() {
            "masdar" => ("مصدر", "verbal noun"),
            "active" => ("اسم فاعل", "active participle"),
            _ => ("اسم مفعول", "passive participle"),
        };
        let verb = labels::isolate(&crate::analyzers::arabic::written_verb(verb));
        facts.push(fact("Kind", term, format!("{english} of {verb}")));
    }
    let own = entry.pattern.as_deref().unwrap_or("");
    if own.ends_with("+ِيّ+َة") && entry.pos == PartOfSpeech::Noun {
        facts.push(fact("Kind", "مصدر صناعي", "abstract noun in -iyya"));
    } else if own.ends_with("+ِيّ") {
        facts.push(fact("Kind", "اسم منسوب", "“belonging to”, made with -ī"));
    }

    let broken: Vec<&SarfStem> = entry.stems.iter().filter(|s| s.broken_plural).collect();
    let of_this = broken
        .iter()
        .filter_map(|s| s.pattern.as_deref())
        .find(|p| !p.ends_with("-ات") && Some(measure(p).as_str()) == pattern);
    if has("DU") {
        facts.push(fact("Number", "مثنى", "dual"));
    } else if has("PL") {
        facts.push(match (of_this, has("FEM")) {
            (Some(_), _) => fact(
                "Number",
                "جمع تكسير",
                "broken plural: the word changes inside",
            ),
            (None, true) => fact("Number", "جمع مؤنث سالم", "sound feminine plural"),
            (None, false) => fact("Number", "جمع مذكر سالم", "sound masculine plural"),
        });
    }
    if let Some((term, note)) = entry.root.as_deref().and_then(root_type) {
        facts.push(fact("Root type", term, note));
    }

    let mut plurals: Vec<SarfForm> = Vec::new();
    for stem in broken {
        // `كَتَب` on `فَعَل-َة`: the pack keeps the plural's ending apart from its stem.
        let ending = stem.pattern.as_deref().and_then(|p| p.split_once('-'));
        let mut word = stem.vocalized.clone();
        if let Some((_, ending)) = ending {
            if ending.starts_with('ا') && !word.ends_with('\u{064E}') {
                word.push('\u{064E}');
            }
            word.push_str(ending);
        }
        let word = tidy(&word);
        let on = match stem.pattern.as_deref() {
            // رُمَاة is on فُعَلَة: its long vowel is the weak last letter of the root.
            Some("فُعال-َة") => "فُعَلَة".to_string(),
            other => other.map(measure).unwrap_or_default(),
        };
        let known = plurals.iter().any(|p| p.term == on);
        if !known {
            plurals.push(SarfForm {
                label: if ending.is_some_and(|(_, e)| e.ends_with("ات")) {
                    "Plural"
                } else {
                    "Broken plural"
                }
                .to_string(),
                term: on,
                form: word,
            });
        }
    }
    let mut forms = Vec::new();
    if !plurals.is_empty() {
        let singular = entry
            .stems
            .iter()
            .filter(|s| !s.broken_plural && !s.tags.iter().any(|t| t == "PL"))
            .find_map(|s| s.pattern.as_deref());
        forms.push(SarfForm {
            label: "Singular".to_string(),
            term: singular.map(measure).unwrap_or_default(),
            form: headword(&entry.lemma).to_string(),
        });
        forms.append(&mut plurals);
    }
    Sarf {
        facts,
        forms,
        persons: Vec::new(),
    }
}

/// CAMeL files آذَى and آوَى under فاعَلَ, whose verbal noun is مُفاعَلة; the recorded إِيذاء belongs
/// to أَفْعَلَ. The two look alike in the past, so a conjugation could be the wrong one.
fn sources_disagree(entry: &SarfEntry) -> bool {
    entry.pattern.as_deref() == Some("فاعَل") && entry.masdars.iter().any(|m| m.starts_with("إِي"))
}

/// Everything ṣarf says about `entry`, for a reading with these tags and this pattern.
pub fn describe(
    entry: &SarfEntry,
    tables: &ArabicTables,
    tags: &[String],
    pattern: Option<&str>,
) -> Option<Sarf> {
    let sarf = match entry.pos {
        PartOfSpeech::Verb if sources_disagree(entry) => {
            let mut sarf = verb(entry, tables, tags);
            sarf.facts
                .retain(|f| matches!(f.label.as_str(), "This form" | "Root type"));
            sarf.forms.clear();
            sarf.persons.clear();
            sarf
        }
        PartOfSpeech::Verb => verb(entry, tables, tags),
        PartOfSpeech::Noun | PartOfSpeech::Adj => noun(entry, tags, pattern),
        _ => return None,
    };
    (!sarf.facts.is_empty()).then_some(sarf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roots_fall_into_the_traditional_kinds() {
        for (root, term) in [
            ("ك-ت-ب", "صحيح سالم"),
            ("م-د-د", "مضاعف"),
            ("أ-خ-ذ", "مهموز الفاء"),
            ("س-أ-ل", "مهموز العين"),
            ("و-ع-د", "مثال واوي"),
            ("ق-و-ل", "أجوف واوي"),
            ("ب-ي-ع", "أجوف يائي"),
            ("ر-م-ي", "ناقص يائي"),
            ("و-ق-ي", "لفيف مفروق"),
            ("ط-و-ي", "لفيف مقرون"),
            ("ح-ي-ي", "مضاعف"),
            ("ج-ي-أ", "مهموز اللام، أجوف يائي"),
            ("ز-ل-ز-ل", "رباعي مضاعف"),
            ("ت-ر-ج-م", "رباعي"),
        ] {
            assert_eq!(root_type(root).expect(root).0, term, "{root}");
        }
        assert_eq!(root_type("ك-ت"), None);
    }

    #[test]
    fn a_word_is_named_by_its_own_tense_mood_and_person() {
        let term = |tags: &str| {
            let tags: Vec<String> = tags.split(' ').map(str::to_string).collect();
            verb_form(&tags).expect("verb").0
        };
        assert_eq!(
            term("V IND PST 3 MASC SG 1"),
            "فعل ماضٍ، مبني للمعلوم، متكلم وحده"
        );
        assert_eq!(
            term("V PRS PASS 3 MASC SG PL JUSS"),
            "فعل مضارع مجزوم، مبني للمجهول، جمع مذكر غائب"
        );
        assert_eq!(term("V IMP 2 MASC SG FEM"), "فعل أمر، مفرد مؤنث مخاطب");
    }
}
