//! Traditional Arabic morphology, through the call the apps make (`SPEC.md §4.2.1`).

use std::path::Path;

use morph_core::schema::{Language, Sarf};
use morph_core::Engine;

fn sarf(surface: &str) -> Sarf {
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let engine = Engine::open(&packs).expect("packs must be built");
    let answer = engine.analyze(surface, Some(Language::Ar), 1).unwrap();
    let parse = &answer.parses[0];
    let id = parse.origin.lemma_id.expect("a dictionary entry");
    engine
        .sarf(id, &parse.unimorph_tags, parse.pattern.as_deref())
        .unwrap()
        .expect("something to say")
}

fn fact<'a>(sarf: &'a Sarf, label: &str) -> &'a str {
    let found = sarf.facts.iter().find(|f| f.label == label);
    found.map_or("", |f| &f.term)
}

fn form<'a>(sarf: &'a Sarf, label: &str) -> &'a str {
    let found = sarf.forms.iter().find(|f| f.label == label);
    found.map_or("", |f| &f.form)
}

#[test]
fn a_sound_verb_has_its_family_and_forms() {
    let sarf = sarf("كَتَبَ");
    assert_eq!(fact(&sarf, "Verb family"), "باب نَصَرَ يَنْصُرُ");
    assert_eq!(form(&sarf, "Present"), "يَكْتُبُ");
    assert_eq!(form(&sarf, "Active participle"), "كَاتِب");
    assert_eq!(form(&sarf, "Passive participle"), "مَكْتُوب");
    assert_eq!(form(&sarf, "Command"), "اُكْتُبْ");
    assert_eq!(sarf.persons.len(), 14);
}

#[test]
fn weak_verbs_change_as_grammars_teach() {
    let said = sarf("قَالَ");
    assert_eq!(fact(&said, "Root type"), "أجوف واوي");
    assert_eq!(form(&said, "Prohibition"), "لَا تَقُلْ");
    assert_eq!(form(&sarf("وَقَى"), "Command"), "قِ");
    assert_eq!(form(&sarf("أَخَذَ"), "Present"), "يَأْخُذُ");
    // The command of أَفْعَلَ keeps its أَ.
    assert_eq!(form(&sarf("أَسْلَمَ"), "Command"), "أَسْلِمْ");
}

#[test]
fn nouns_name_their_kind_and_plural() {
    assert_eq!(fact(&sarf("مَكْتُوب"), "Kind"), "اسم مفعول");
    assert_eq!(form(&sarf("مدرسة"), "Broken plural"), "مَدَارِس");
}

#[test]
fn a_verb_the_sources_disagree_on_is_not_conjugated() {
    let harmed = sarf("آذَى");
    assert!(harmed.forms.is_empty() && harmed.persons.is_empty());
    assert!(fact(&harmed, "Verb family").is_empty());
}
