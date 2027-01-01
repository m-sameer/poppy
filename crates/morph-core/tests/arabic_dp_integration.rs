//! Integration tests for the generative-informed symbolic Arabic DP ambiguity framework
//! (`arXiv:2610.02529`, Damom & Shormani et al., Oct 2026) and Bayan TTS front-end.

use std::path::Path;

use morph_core::schema::{DpAmbiguityType, Language};
use morph_core::Engine;

fn open_test_engine() -> Engine {
    let packs_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    Engine::open(&packs_dir).expect("packs/ar.pack must be present")
}

#[test]
fn detects_construct_state_ambiguity_with_fsm_definiteness() {
    let engine = open_test_engine();

    // arXiv:2610.02529 Example (5): اعتمدت على [كتاب الطالب الكبير]
    let res = engine
        .analyze_sentence_with_vowels("اعتمدت على كتاب الطالب الكبير", Some(Language::Ar), 5)
        .expect("analyze sentence");
    let cs = res
        .ambiguity_candidates
        .iter()
        .find(|c| c.ambiguity_type == DpAmbiguityType::ConstructState)
        .expect("expected ConstructState ambiguity candidate for كتاب الطالب الكبير");
    assert_eq!(cs.head_n1_surface, "كتاب");
    assert_eq!(cs.complement_n2_surface, "الطالب");
    assert_eq!(cs.modifier_surface, "الكبير");
    assert_eq!(
        cs.arabert_prompt,
        "اعتمدت على كتاب الطالب الكبير [SEP] N1: كتاب [SEP] N2: الطالب"
    );

    // arXiv:2610.02529 Example (6): بيت أخي الكبير (FSM propagates [+DEF] from possessive -ي)
    let res_poss = engine
        .analyze_sentence_with_vowels("بيت أخي الكبير", Some(Language::Ar), 5)
        .expect("analyze poss construct");
    let cs_poss = res_poss
        .ambiguity_candidates
        .iter()
        .find(|c| c.ambiguity_type == DpAmbiguityType::ConstructState)
        .expect("expected ConstructState ambiguity candidate for بيت أخي الكبير");
    assert_eq!(cs_poss.head_n1_surface, "بيت");
    assert_eq!(cs_poss.complement_n2_surface, "أخي");
    assert_eq!(cs_poss.modifier_surface, "الكبير");
}

#[test]
fn detects_coordinated_dp_and_vp_np_attachment_ambiguities() {
    let engine = open_test_engine();

    // arXiv:2610.02529 Example (3c): الكتب والدفاتر الكبيرة (deflected FEM.SG agreement!)
    let coord = engine
        .analyze_sentence_with_vowels("الكتب والدفاتر الكبيرة", Some(Language::Ar), 5)
        .expect("analyze coord");
    let coord_cand = coord
        .ambiguity_candidates
        .iter()
        .find(|c| c.ambiguity_type == DpAmbiguityType::CoordinatedDp)
        .expect("expected CoordinatedDp candidate for الكتب والدفاتر الكبيرة");
    assert_eq!(coord_cand.head_n1_surface, "الكتب");
    assert_eq!(coord_cand.complement_n2_surface, "والدفاتر");
    assert_eq!(coord_cand.modifier_surface, "الكبيرة");

    // VP vs NP PP-attachment: شاهد الوزير الرجل بالمنظار
    let vp_np = engine
        .analyze_sentence_with_vowels("شاهد الوزير الرجل في الحديقة", Some(Language::Ar), 5)
        .expect("analyze vp_np");
    assert!(
        vp_np
            .ambiguity_candidates
            .iter()
            .any(|c| c.ambiguity_type == DpAmbiguityType::VpNpAttachment),
        "expected VpNpAttachment candidate, got {:?}",
        vp_np.ambiguity_candidates
    );
}
