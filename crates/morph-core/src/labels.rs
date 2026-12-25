//! Plain-English wording for grammar codes, shared by every app (`SPEC.md §8.3`).
//!
//! Presentation only: nothing here changes a reading, and the codes stay available.

use crate::schema::{Language, PartOfSpeech};

/// Keeps right-to-left text from reordering the English around it.
pub(crate) fn isolate(text: &str) -> String {
    format!("\u{2068}{text}\u{2069}")
}

/// `NOUN` -> `noun`.
pub fn word_class(pos: PartOfSpeech) -> &'static str {
    match pos {
        PartOfSpeech::Noun => "noun",
        PartOfSpeech::Verb => "verb",
        PartOfSpeech::Adj => "adjective",
        PartOfSpeech::Adv => "adverb",
        PartOfSpeech::Pron => "pronoun",
        PartOfSpeech::Adp => "preposition",
        PartOfSpeech::Conj => "conjunction",
        PartOfSpeech::Part => "particle",
        PartOfSpeech::Det => "article or determiner",
        PartOfSpeech::Num => "number",
        PartOfSpeech::Propn => "name",
        PartOfSpeech::Intj => "interjection",
        PartOfSpeech::Aux => "helper verb",
        PartOfSpeech::Unknown => "word",
    }
}

/// One line for a reading: `noun, feminine plural, definite, with “his”`.
///
/// When tags disagree the last one counts, because affix tags follow stem tags.
/// Nominative, accusative and Arabic case are left out: the written form rarely shows them.
pub fn form_label(language: Language, pos: PartOfSpeech, tags: &[String]) -> String {
    let has = |tag: &str| tags.iter().any(|t| t == tag);
    let last = |options: &[&str]| {
        tags.iter()
            .rev()
            .find(|t| options.contains(&t.as_str()))
            .map(String::as_str)
    };
    let number = last(&["SG", "PL", "DU"]);
    let person = last(&["1", "2", "3"]);
    let gender = tags.iter().rev().find_map(|t| gender_words(t));

    let mut parts = vec![word_class(pos).to_string()];
    if has("V.PTCP") {
        let past = has("PST") || has("PFV");
        parts.push(
            if past {
                "past participle"
            } else {
                "participle"
            }
            .into(),
        );
    } else if has("V.MSDR") {
        parts.push("verbal noun".into());
    } else if has("NFIN") {
        parts.push("basic form".into());
    } else if has("IMP") {
        parts.push("command".into());
    } else {
        let tense = last(&["PST", "PRS", "FUT", "PRF"]).map(|t| match t {
            "PST" => "past",
            "PRS" => "present",
            "FUT" => "future",
            _ => "perfect",
        });
        parts.extend(tense.map(str::to_string));
    }
    for (tag, word) in [
        ("SBJV", "subjunctive"),
        ("JUSS", "jussive"),
        ("PASS", "passive"),
        ("NEG", "negative"),
        ("CMPR", "comparative"),
        ("SPRL", "superlative"),
    ] {
        if has(tag) {
            parts.push(word.into());
        }
    }

    if let (PartOfSpeech::Verb | PartOfSpeech::Aux, Some(person)) = (pos, person) {
        parts.push(subject(person, number, gender.as_deref()));
    } else {
        let words: Vec<&str> = [
            gender.as_deref(),
            number.map(|n| match n {
                "SG" => "singular",
                "PL" => "plural",
                _ => "dual",
            }),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !words.is_empty() {
            parts.push(words.join(" "));
        }
    }

    let case = match (language, last(&["GEN", "DAT", "OBL", "VOC"])) {
        (Language::Ar, _) | (_, None) => None,
        (_, Some("GEN")) => Some("genitive"),
        (_, Some("DAT")) => Some("dative"),
        (_, Some("OBL")) => Some("oblique"),
        _ => Some("vocative"),
    };
    parts.extend(case.map(str::to_string));
    if has("DEF") {
        parts.push("definite".into());
    }
    if has("EZ") {
        parts.push("linked to the next word".into());
    }
    for tag in tags {
        if let Some(word) = tag.strip_prefix("PSS").and_then(possessive) {
            parts.push(format!("with “{word}”"));
        } else if let Some(word) = tag.strip_prefix("ACC").and_then(object) {
            parts.push(format!("with “{word}”"));
        }
    }
    parts.join(", ")
}

fn gender_words(tag: &str) -> Option<String> {
    let words: Option<Vec<&str>> = tag
        .split('+')
        .map(|g| match g {
            "MASC" => Some("masculine"),
            "FEM" => Some("feminine"),
            "NEUT" => Some("neuter"),
            _ => None,
        })
        .collect();
    words.map(|w| w.join(" or "))
}

fn subject(person: &str, number: Option<&str>, gender: Option<&str>) -> String {
    let word = match (person, number, gender) {
        ("1", Some("PL" | "DU"), _) => "we",
        ("1", ..) => "I",
        ("2", Some("PL"), _) => "you (plural)",
        ("2", Some("DU"), _) => "you two",
        ("2", _, Some("masculine")) => "you (masculine)",
        ("2", _, Some("feminine")) => "you (feminine)",
        ("2", ..) => "you",
        (_, Some("PL"), _) => "they",
        (_, Some("DU"), _) => "the two of them",
        (_, _, Some("masculine")) => "he",
        (_, _, Some("feminine")) => "she",
        _ => "he/she/it",
    };
    word.to_string()
}

fn possessive(code: &str) -> Option<&'static str> {
    Some(match code.get(..2)? {
        "1S" => "my",
        "1P" => "our",
        "2S" | "2M" | "2F" | "2P" | "2D" => "your",
        "3M" if code == "3MS" => "his",
        "3F" if code == "3FS" => "her",
        "3S" => "his/her",
        "3M" | "3F" | "3P" | "3D" => "their",
        _ => return None,
    })
}

fn object(code: &str) -> Option<&'static str> {
    Some(match code.get(..2)? {
        "1S" => "me",
        "1P" => "us",
        "2S" | "2M" | "2F" | "2P" | "2D" => "you",
        "3M" if code == "3MS" => "him/it",
        "3F" if code == "3FS" => "her/it",
        "3S" => "him/her",
        "3M" | "3F" | "3P" | "3D" => "them",
        _ => return None,
    })
}

/// Wording for the gloss under one part of a word: `nsuff_fem_sg` -> `feminine ending`.
/// Glosses that are already words are returned without their bracketed codes.
pub fn part_label(gloss: &str) -> String {
    let gloss = gloss.trim();
    if gloss.is_empty() {
        return String::new();
    }
    if let Some(code) = gloss.strip_prefix("poss_pron_") {
        if let Some(word) = possessive(&code.to_uppercase()) {
            return word.to_string();
        }
    }
    if let Some(code) = gloss.strip_prefix("nsuff_") {
        let gender = if code.starts_with("fem") {
            "feminine"
        } else {
            "masculine"
        };
        let number = match code.split('_').nth(1) {
            Some("pl") => "plural",
            Some("du") => "dual",
            _ => "ending",
        };
        return format!("{gender} {number}");
    }
    if gloss.starts_with("case_") {
        return "case ending".to_string();
    }
    match gloss {
        "DEF (al- assimilated)" => return "the".to_string(),
        "Fugenlaut" => return "linking sound".to_string(),
        "[part.]" => return "particle".to_string(),
        "of (ezafe)" | "EZ" => return "of".to_string(),
        "NMLZ" => return "makes a noun".to_string(),
        "ADJ" => return "makes an adjective".to_string(),
        "ADV" => return "makes an adverb".to_string(),
        "PST.PTCP" => return "past participle".to_string(),
        "1SG" => return "I".to_string(),
        "2SG" => return "you".to_string(),
        "3SG" => return "he/she/it".to_string(),
        "1PL" => return "we".to_string(),
        "2PL" => return "you (plural)".to_string(),
        "3PL" => return "they".to_string(),
        _ => {}
    }
    let codes: Option<Vec<&str>> = gloss.split('.').map(code_word).collect();
    if let Some(words) = codes {
        return words.join(" ");
    }
    // `he [masc.sg.]`, `them#[du]`, `my (PSS1S)` -> the word before the code.
    let word = gloss.split(['[', '#']).next().unwrap_or(gloss).trim();
    let word = match word.rsplit_once(" (") {
        Some((head, code))
            if code
                .trim_end_matches(')')
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) =>
        {
            head
        }
        _ => word,
    };
    // Long glosses arrive cut off; drop a bracket that never closes.
    let word = match word.rfind('(') {
        Some(at) if at > 0 && !word[at..].contains(')') => word[..at].trim_end(),
        _ => word,
    };
    if !word.is_empty() {
        return word.to_string();
    }
    let number = if gloss.contains("pl") {
        "plural"
    } else if gloss.contains("du") {
        "dual"
    } else {
        "singular"
    };
    number.to_string()
}

fn code_word(code: &str) -> Option<&'static str> {
    Some(match code {
        "SG" => "singular",
        "PL" => "plural",
        "MASC" => "masculine",
        "FEM" => "feminine",
        "NEUT" => "neuter",
        "NOM" => "nominative",
        "ACC" => "accusative",
        "DAT" => "dative",
        "GEN" => "genitive",
        "OBL" => "oblique",
        "VOC" => "vocative",
        "PST" => "past",
        "PRS" => "present",
        "FUT" => "future",
        "IPFV" => "ongoing",
        "PFV" => "completed",
        "PTCP" => "participle",
        "NFIN" => "basic form",
        "IMP" => "command",
        "SBJV" => "subjunctive",
        "NEG" => "not",
        "CMPR" => "more",
        "SPRL" => "most",
        _ => return None,
    })
}

/// Words that go before the head of a dependency link: `nsubj` -> `Subject of`.
/// The root has no head, so callers never ask for it.
pub fn relation_label(relation: &str) -> String {
    if let Some(role) = relation.strip_prefix("irab:") {
        return arabic_role_label(role);
    }
    let full = match relation {
        "nsubj:outer" => "Topic of",
        "det:poss" | "nmod:poss" => "Says whose:",
        "obl:tmod" => "Time of",
        "obl:agent" => "Doer of",
        "obl:arg" => "Completes",
        "compound:prt" => "Verb part of",
        "compound:lvc" => "Forms a verb with",
        "case:acc" => "Marks the object:",
        _ => "",
    };
    if !full.is_empty() {
        return full.to_string();
    }
    match relation.split(':').next().unwrap_or(relation) {
        "nsubj" | "csubj" => "Subject of",
        "obj" => "Object of",
        "iobj" => "Receiver of",
        "obl" => "Adds detail to",
        "nmod" => "Belongs with",
        "amod" => "Describes",
        "advmod" => "Modifies",
        "det" => "Article or determiner of",
        "nummod" => "Counts",
        "case" => "Preposition of",
        "mark" => "Introduces",
        "cc" => "Connects",
        "conj" => "Joined to",
        "aux" => "Helper verb of",
        "cop" => "Linking verb of",
        "acl" => "Clause describing",
        "advcl" => "Clause adding to",
        "ccomp" | "xcomp" => "Completes",
        "appos" => "Another name for",
        "compound" | "flat" | "fixed" | "goeswith" => "Forms one unit with",
        "expl" => "Placeholder for",
        "parataxis" => "Side remark to",
        "vocative" => "Addressed in",
        "discourse" => "Interjected in",
        "dislocated" => "Topic of",
        "list" => "Listed with",
        "reparandum" => "Corrected by",
        _ => return format!("Linked ({relation}) to"),
    }
    .to_string()
}

/// What a word is to its head, in a word or two, for lists of what belongs to a word.
pub fn short_relation_label(relation: &str) -> String {
    if let Some(role) = relation.strip_prefix("irab:") {
        return arabic_term(role).map_or("linked".to_string(), |(english, arabic, _)| {
            format!("{} (\u{2068}{arabic}\u{2069})", english.to_lowercase())
        });
    }
    match relation {
        "det:poss" | "nmod:poss" => return "whose".to_string(),
        "obl:arg" => return "indirect object".to_string(),
        "compound:prt" | "compound:lvc" => return "verb part".to_string(),
        "case:acc" => return "object marker".to_string(),
        _ => {}
    }
    match relation.split(':').next().unwrap_or(relation) {
        "root" => "main word",
        "nsubj" | "csubj" => "subject",
        "obj" => "object",
        "iobj" => "indirect object",
        "obl" => "circumstance",
        "nmod" => "attribute",
        "amod" => "describes it",
        "advmod" => "modifies it",
        "det" => "determiner",
        "nummod" => "number",
        "case" => "preposition",
        "mark" | "cc" => "connector",
        "conj" => "joined to it",
        "aux" => "helper verb",
        "cop" => "linking verb",
        "acl" => "clause describing it",
        "advcl" => "background clause",
        "ccomp" | "xcomp" => "completing clause",
        "appos" => "another name",
        "flat" => "part of the name",
        "compound" | "fixed" | "goeswith" => "forms a unit with it",
        "parataxis" => "side remark",
        _ => "linked",
    }
    .to_string()
}

/// Technical label, the parser's own score, and what the parser learned from.
pub fn link_source(relation: &str, confidence: f32, parser: &str) -> String {
    let scheme = match relation.strip_prefix("irab:") {
        Some(role) => format!("Traditional Arabic grammar: {role}"),
        None => format!("Universal Dependencies: {relation}"),
    };
    format!(
        "{scheme}. Parser score {:.0}%. {parser}",
        confidence * 100.0
    )
    .trim_end()
    .to_string()
}

/// The traditional Arabic role with its own name, which readers know from grammar books:
/// `subj` -> `Subject (فاعل) of`. Codes come from `data_pipeline/syntax/quranic.py`.
fn arabic_role_label(role: &str) -> String {
    let Some((english, arabic, link)) = arabic_term(role) else {
        return "Linked to".to_string();
    };
    // Isolated, so the Arabic term never reorders the English around it.
    format!("{english} (\u{2068}{arabic}\u{2069}) {link}")
        .trim_end()
        .to_string()
}

/// English name, traditional name, and the word that links them to the head.
pub(crate) fn arabic_term(role: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match role {
        "subj" => ("Subject", "فاعل", "of"),
        "pass" => ("Passive subject", "نائب فاعل", "of"),
        "obj" => ("Object", "مفعول به", "of"),
        "pred" => ("Predicate", "خبر", "of"),
        "isubj" => ("Subject", "اسم", "after"),
        "ipred" => ("Predicate", "خبر", "after"),
        "poss" => ("Says whose or which", "مضاف إليه", "after"),
        "adj" => ("Describes", "صفة", ""),
        "conj" => ("Joined", "معطوف", "to"),
        "app" => ("Another name", "بدل", "for"),
        "circ" => ("State or manner", "حال", "with"),
        "cog" => ("Strengthens the verb", "مفعول مطلق", ""),
        "spec" => ("Specifies", "تمييز", ""),
        "prp" => ("Purpose", "مفعول لأجله", "of"),
        "gen" => ("Follows the preposition", "مجرور", "in"),
        "link" => ("Attached", "متعلق", "to"),
        "sub" => ("Clause completing", "صلة", ""),
        "neg" => ("Negated", "نفي", "by"),
        "cond" => ("Condition", "شرط", "after"),
        "rslt" => ("Result of the condition", "جواب الشرط", "with"),
        "cert" => ("Made certain", "تحقيق", "by"),
        "pro" => ("Forbidden", "نهي", "by"),
        "res" => ("Restriction", "حصر", "of"),
        "exp" => ("Exception", "مستثنى", "with"),
        "emph" => ("Emphasizes", "توكيد", ""),
        "voc" => ("Addressed", "منادى", "with"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(language: Language, pos: PartOfSpeech, tags: &str) -> String {
        let tags: Vec<String> = tags.split(' ').map(str::to_string).collect();
        form_label(language, pos, &tags)
    }

    #[test]
    fn forms_read_as_words() {
        use {Language::*, PartOfSpeech::*};
        assert_eq!(
            form(Ar, Noun, "N INDF DEF NOM FEM PL"),
            "noun, feminine plural, definite"
        );
        assert_eq!(
            form(Ar, Noun, "N INDF GEN PSS3MS SG MASC"),
            "noun, masculine singular, with “his”"
        );
        assert_eq!(
            form(De, Noun, "N GEN NEUT SG"),
            "noun, neuter singular, genitive"
        );
        assert_eq!(form(De, Verb, "V V.PTCP PST"), "verb, past participle");
        assert_eq!(form(De, Verb, "V IND PRS 3 SG"), "verb, present, he/she/it");
        assert_eq!(
            form(De, Adj, "ADJ MASC+NEUT DAT SG"),
            "adjective, masculine or neuter singular, dative"
        );
    }

    #[test]
    fn affix_tags_win_over_stem_defaults() {
        use {Language::Ar, PartOfSpeech::Verb};
        assert_eq!(
            form(Ar, Verb, "V 3 MASC SG FUT 1 PL IND ACC3FS"),
            "verb, future, we, with “her/it”"
        );
        assert_eq!(form(Ar, Verb, "V IND PST 3 MASC SG FEM"), "verb, past, she");
    }

    #[test]
    fn part_glosses_lose_their_codes() {
        for (gloss, label) in [
            ("", ""),
            ("nsuff_fem_sg", "feminine ending"),
            ("nsuff_masc_pl_nom", "masculine plural"),
            ("poss_pron_3mp", "their"),
            ("he [masc.sg.]", "he"),
            ("them#[masc.pl]", "them"),
            ("[masc.pl.]", "plural"),
            ("my (PSS1S)", "my"),
            ("IPFV.MASC.SG", "ongoing masculine singular"),
            ("DEF (al- assimilated)", "the"),
            ("shaft (pole)", "shaft (pole)"),
            ("language (body of words", "language"),
        ] {
            assert_eq!(part_label(gloss), label, "{gloss}");
        }
    }

    #[test]
    fn unknown_relations_keep_their_code() {
        assert_eq!(relation_label("nsubj:pass"), "Subject of");
        assert_eq!(relation_label("det"), "Article or determiner of");
        assert_eq!(relation_label("orphan"), "Linked (orphan) to");
        assert_eq!(relation_label("irab:other"), "Linked to");
    }

    #[test]
    fn arabic_roles_carry_their_traditional_name() {
        assert_eq!(
            relation_label("irab:subj"),
            "Subject (\u{2068}فاعل\u{2069}) of"
        );
        assert_eq!(
            relation_label("irab:adj"),
            "Describes (\u{2068}صفة\u{2069})"
        );
    }
}
