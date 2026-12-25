//! Groups a linked sentence into clauses and named phrases, so the apps can draw who does
//! what without knowing any grammar (`SPEC.md §8.4`).

use crate::labels::arabic_term;
use crate::schema::{PartOfSpeech, Phrase, PhraseRole, TokenAnalysis};

/// How a word's link shapes the picture.
enum Shape {
    /// Starts a clause of its own; the text goes before the word it hangs from.
    Clause(&'static str),
    /// Belongs to the verb group of its head's clause: helper verbs, a verb after `لا`.
    Core,
    /// A named part of its clause.
    Part(PhraseRole, String),
    /// Sits inside its head's phrase, or is a circumstance when the head is the verb.
    Inside,
}

fn shape(relation: &str, pos: PartOfSpeech) -> Shape {
    use PhraseRole::{Detail, Object, Predicate, Recipient, Subject};
    let is_verb = pos == PartOfSpeech::Verb;
    if let Some(role) = relation.strip_prefix("irab:") {
        let part = |phrase| match arabic_term(role) {
            Some((english, arabic, _)) => {
                Shape::Part(phrase, format!("{english} (\u{2068}{arabic}\u{2069})"))
            }
            None => Shape::Inside,
        };
        return match role {
            "sub" => Shape::Clause("Completes"),
            "cond" => Shape::Clause("Condition after"),
            "rslt" => Shape::Clause("Result after"),
            "conj" if is_verb => Shape::Clause("Joined to"),
            "circ" if is_verb => Shape::Clause("State or manner with"),
            "neg" | "cert" | "pro" | "other" if is_verb => Shape::Core,
            "subj" | "pass" | "isubj" => part(Subject),
            "obj" => part(Object),
            "pred" | "ipred" => part(Predicate),
            "link" | "circ" | "cog" | "spec" | "prp" | "res" | "exp" | "emph" | "voc" => {
                part(Detail)
            }
            _ => Shape::Inside,
        };
    }
    let part = |phrase, label: &str| Shape::Part(phrase, label.to_string());
    match relation {
        "obl:arg" => return part(Recipient, "Indirect object"),
        "compound:prt" | "compound:lvc" => return Shape::Core,
        _ => {}
    }
    match relation.split(':').next().unwrap_or(relation) {
        "advcl" => Shape::Clause("Adds to"),
        "acl" => Shape::Clause("Describes"),
        "xcomp" | "ccomp" => Shape::Clause("Completes"),
        "parataxis" => Shape::Clause("Side remark to"),
        "conj" if is_verb => Shape::Clause("Joined to"),
        "aux" | "cop" => Shape::Core,
        "nsubj" | "csubj" => part(Subject, "Subject"),
        "obj" => part(Object, "Object"),
        "iobj" => part(Recipient, "Indirect object"),
        "mark" | "cc" => part(PhraseRole::Connector, "Connector"),
        "obl" | "advmod" | "discourse" | "vocative" => part(Detail, "Circumstance"),
        _ => Shape::Inside,
    }
}

/// Name of the word that carries its clause.
fn core_label(token: &TokenAnalysis, arabic: bool, has_predicate: bool) -> String {
    let pos = token
        .syntax
        .as_ref()
        .map_or(PartOfSpeech::Unknown, |s| s.pos);
    let (english, term) = match pos {
        PartOfSpeech::Verb | PartOfSpeech::Aux => ("Verb", "فعل"),
        PartOfSpeech::Part | PartOfSpeech::Adp | PartOfSpeech::Conj if arabic => {
            ("Particle", "حرف")
        }
        _ if arabic && has_predicate => ("Topic", "مبتدأ"),
        _ => return "Main word".to_string(),
    };
    if arabic {
        format!("{english} (\u{2068}{term}\u{2069})")
    } else {
        english.to_string()
    }
}

/// The phrases of one sentence, in reading order. `at` holds its positions in `tokens`; words
/// without a link are left out.
pub fn phrases(tokens: &[TokenAnalysis], at: &[usize]) -> Vec<Phrase> {
    let linked: Vec<_> = at
        .iter()
        .map_while(|i| tokens[*i].syntax.as_ref())
        .collect();
    let n = linked.len();
    let arabic = linked.iter().any(|s| s.relation.starts_with("irab:"));
    let head = |i: usize| linked[i].head as usize;
    let is_root = |i: usize| head(i) == i || head(i) >= n;
    let shapes: Vec<Shape> = linked.iter().map(|s| shape(&s.relation, s.pos)).collect();

    // A word is core when it carries a clause or helps the word that does.
    let mut core = vec![false; n];
    for (i, value) in core.iter_mut().enumerate() {
        let mut at = i;
        for _ in 0..n {
            match shapes[at] {
                _ if is_root(at) => *value = true,
                Shape::Clause(_) => *value = true,
                Shape::Core => {
                    at = head(at);
                    continue;
                }
                _ => {}
            }
            break;
        }
    }
    // The phrase a word is drawn in, named after the word at its top.
    let phrase_of = |mut i: usize| {
        for _ in 0..n {
            let named = matches!(shapes[i], Shape::Part(..)) && core[head(i)];
            let of_verb = core[head(i)] && linked[head(i)].pos == PartOfSpeech::Verb;
            if core[i] || named || of_verb {
                break;
            }
            i = head(i);
        }
        i
    };
    let clause_of = |mut i: usize| {
        for _ in 0..n {
            if is_root(i) || matches!(shapes[i], Shape::Clause(_)) {
                break;
            }
            i = head(i);
        }
        i
    };

    let may_be_verb = |i: usize| {
        let parses = &tokens[at[i]].parses;
        parses.iter().any(|p| p.pos == PartOfSpeech::Verb)
    };

    let mut out: Vec<Phrase> = Vec::new();
    let mut last_top = None;
    for i in 0..n {
        let top = phrase_of(i);
        if last_top == Some(top) {
            if let Some(phrase) = out.last_mut() {
                phrase.last_token = at[i] as u32;
            }
            continue;
        }
        last_top = Some(top);
        let clause = clause_of(top);
        let mut depth = 0;
        let mut outer = clause;
        while !is_root(outer) && depth < n {
            outer = clause_of(head(outer));
            depth += 1;
        }
        let caption = match shapes[clause] {
            Shape::Clause(text) if !is_root(clause) => {
                let token = &tokens[at[head(clause)]];
                let word = token
                    .vocalization
                    .as_ref()
                    .map_or(&token.surface, |v| &v.text);
                format!("{text} \u{2068}{word}\u{2069}")
            }
            _ => "Main clause".to_string(),
        };
        let (role, label) = match &shapes[top] {
            _ if core[top] => {
                let has_predicate =
                    (0..n).any(|k| head(k) == top && linked[k].relation == "irab:pred");
                // `aux`, `cop`, separated prefixes; and `lieben` in a relative clause, which
                // alone is first read as "dear".
                let is_verb = match shapes[top] {
                    Shape::Core => true,
                    Shape::Clause(_) => may_be_verb(top),
                    _ => false,
                };
                let label = if !arabic && is_verb {
                    "Verb".to_string()
                } else {
                    core_label(&tokens[at[top]], arabic, has_predicate)
                };
                let role = if has_predicate && !label.starts_with("Particle") {
                    PhraseRole::Subject
                } else {
                    PhraseRole::Predicate
                };
                (role, label)
            }
            Shape::Part(role, label) => (*role, label.clone()),
            _ => (PhraseRole::Detail, "Circumstance".to_string()),
        };
        out.push(Phrase {
            first_token: at[i] as u32,
            last_token: at[i] as u32,
            role,
            label,
            clause: at[clause] as u32,
            clause_label: caption,
            depth: depth as u32,
        });
    }
    out
}
