import Foundation
@preconcurrency import PoppyBridge

/// Result of running the unified Arabic neuro-symbolic pipeline:
/// **Symboliser (morph-core φ-features & DP candidates)**
///   + **CAMeLBERT-Mix Biaffine Tree (`arc_logits` / `rel_logits`)**
///   + **AraBERTv02 DP Disambiguator (`arXiv:2610.02529`)**
///   + **Chu–Liu/Edmonds Maximum Spanning Tree (MST)**
///   + **Tree-Guided Morphological Parse & Case Reconciliation**.
public struct ArabicPipelineOutput: Sendable {
    public let tokens: [TokenAnalysis]
    public let arcs: [DependencyArc]
    public let dpResolutions: [ArabertDpResolution]
    public let usedCamelBert: Bool
    public let dpAppliedCount: Int
    public let reconciledParseCount: Int
    public let usedBayanCatt: Bool
    public let usedNeuralIrab: Bool

    public var statusBadge: String {
        var parts: [String] = []
        if usedCamelBert { parts.append("CAMeLBERT-Mix MST") }
        if let first = dpResolutions.first {
            parts.append(first.modelBacked ? "AraBERTv02 DP" : "Symbolic DP")
        }
        if usedBayanCatt || usedNeuralIrab {
            parts.append(usedBayanCatt ? "CATT + Iʿrāb vocalizer" : "Iʿrāb vocalizer")
        } else if reconciledParseCount > 0 {
            parts.append("Readings reconciled")
        }
        return parts.isEmpty ? "Baseline syntax" : parts.joined(separator: " + ")
    }
}

public final class ArabicNeuroSymbolicPipeline: Sendable {
    public static let shared = ArabicNeuroSymbolicPipeline()
    private init() {}

    /// Runs the full integrated Arabic pipeline over a `morph-core` sentence analysis.
    /// When `overrideResolutions` is provided (user tapped High/Low on a DP card), those
    /// resolutions are hard-clamped into the MST logit matrix.
    public func run(
        sentenceText: String,
        tokens: [TokenAnalysis],
        sentences: [SentenceSplit],
        baseArcs: [DependencyArc],
        ambiguityCandidates: [DpAmbiguityCandidate],
        overrideResolutions: [ArabertDpResolution]? = nil,
        modelsRoot: URL
    ) -> ArabicPipelineOutput {
        guard !tokens.isEmpty else {
            return ArabicPipelineOutput(
                tokens: tokens, arcs: baseArcs, dpResolutions: [],
                usedCamelBert: false, dpAppliedCount: 0, reconciledParseCount: 0,
                usedBayanCatt: false, usedNeuralIrab: false
            )
        }

        let cbModel = modelsRoot.appendingPathComponent("camelbert-syntax/camelbert_syntax_int8.onnx")
        let cbVocab = modelsRoot.appendingPathComponent("camelbert-syntax/vocab.txt")
        let cbLabels = modelsRoot.appendingPathComponent("camelbert-syntax/labels.json")
        let dpModel = modelsRoot.appendingPathComponent("arabert-dp/arabert_dp_int8.onnx")
        let dpVocab = modelsRoot.appendingPathComponent("arabert-dp/arabert_vocab.txt")

        // Stage 1: Resolve DP ambiguities via AraBERTv02 (or keep interactive override)
        let dpResolutions: [ArabertDpResolution] = overrideResolutions ?? (
            ambiguityCandidates.isEmpty ? [] : ArabertDpService.shared.resolve(
                sentence: sentenceText,
                candidates: ambiguityCandidates,
                modelPath: dpModel,
                vocabPath: dpVocab
            )
        )
        let isHardOverride = overrideResolutions != nil

        // Build per-token symbolic profiles from morph-core's CAMeL parses
        let profiles = tokens.map(SymbolicProfile.init)

        var updatedTokens = tokens
        var usedCamelBert = false
        var dpAppliedCount = 0
        var neuralIrabByToken: [Int: (mark: String, conf: Float)] = [:]

        // Stage 2 & 3: Per-sentence CAMeLBERT-Mix Biaffine + Symbolic φ-potentials + DP logit fusion + MST
        for sent in sentences {
            let sStart = Int(sent.span.utf16Start)
            let sEnd = Int(sent.span.utf16End)
            let idxs = updatedTokens.indices.filter { i in
                let t = Int(updatedTokens[i].span.utf16Start)
                return t >= sStart && t < sEnd
            }
            guard idxs.count >= 2 else { continue }

            guard let raw = CamelBertSyntaxService.shared.scoreSentence(
                tokens: updatedTokens,
                sentenceTokenIndices: idxs,
                modelPath: cbModel,
                vocabPath: cbVocab,
                labelsPath: cbLabels
            ) else { continue }

            usedCamelBert = true
            let w = raw.width
            var fused = raw.arcLogits

            // Mask self-loops & ROOT-as-dependent
            for i in 0..<w {
                fused[i * w + i] = -1e9
                fused[0 * w + i] = -1e9
            }

            // (a) Inject Symbolic φ-feature & Government potentials from morph-core Symboliser
            for depLocal in 1..<w {
                let depGlobal = raw.mappedTokenIndices[depLocal - 1]
                let depProf = profiles[depGlobal]

                // Preposition → immediately following noun (`irab:gen`)
                if depLocal >= 2 {
                    let prevGlobal = raw.mappedTokenIndices[depLocal - 2]
                    let prevProf = profiles[prevGlobal]
                    if prevProf.isPrep && depProf.canBeNoun {
                        fused[depLocal * w + (depLocal - 1)] += 1.2
                    }
                    // Construct state adjacency (`N1` indefinite bare noun followed by `N2` definite noun)
                    if prevProf.canBeNoun && !prevProf.isDefinite && depProf.canBeNoun && depProf.isDefinite {
                        fused[depLocal * w + (depLocal - 1)] += 0.65
                    }
                }

                // Adjective φ-agreement (gender + number + definiteness) with preceding noun heads
                if depProf.isLikelyAdj {
                    var anyCompatible = false
                    for headLocal in 1..<depLocal {
                        let headGlobal = raw.mappedTokenIndices[headLocal - 1]
                        let headProf = profiles[headGlobal]
                        if headProf.canBeNoun && headProf.phiAgrees(with: depProf) {
                            anyCompatible = true
                            break
                        }
                    }
                    if anyCompatible {
                        for headLocal in 1..<depLocal {
                            let headGlobal = raw.mappedTokenIndices[headLocal - 1]
                            let headProf = profiles[headGlobal]
                            if headProf.canBeNoun {
                                if headProf.phiAgrees(with: depProf) {
                                    fused[depLocal * w + headLocal] += 0.55
                                } else {
                                    fused[depLocal * w + headLocal] -= 1.35
                                }
                            }
                        }
                    }
                }
            }

            // (b) Fuse AraBERTv02 DP Disambiguator log-odds directly into the logit matrix
            let globalToLocal = Dictionary(uniqueKeysWithValues: raw.mappedTokenIndices.enumerated().map { ($1, $0 + 1) })
            for res in dpResolutions {
                let c = res.candidate
                guard let depL = globalToLocal[Int(c.modifierTokenIndex)],
                      let n1L = globalToLocal[Int(c.headN1Index)],
                      let n2L = globalToLocal[Int(c.complementN2Index)]
                else { continue }

                if isHardOverride {
                    let win = res.prefersN1 ? n1L : n2L
                    let lose = res.prefersN1 ? n2L : n1L
                    fused[depL * w + win] += 25.0
                    fused[depL * w + lose] -= 25.0
                } else {
                    let alpha: Float = res.modelBacked ? 2.5 : 0.8
                    let p1 = max(min(res.probN1, 0.995), 0.005)
                    let p2 = max(min(res.probN2, 0.995), 0.005)
                    fused[depL * w + n1L] += alpha * log(p1)
                    fused[depL * w + n2L] += alpha * log(p2)
                }
                dpAppliedCount += 1
            }

            // (c) Decode globally optimal acyclic tree via Chu–Liu/Edmonds MST
            let mstHeads = decodeChuLiuEdmonds(scores: fused, n: w)

            // (d) Write decoded MST heads + constrained relations into TokenSyntax
            for k in 0..<raw.mappedTokenIndices.count {
                let ti = raw.mappedTokenIndices[k]
                let depL = k + 1
                let headL = mstHeads[depL]
                let localHead = (headL == 0) ? k : (headL - 1)

                // Softmax confidence over fused row
                let rowBase = depL * w
                var maxVal = -Float.infinity
                for h in 0..<w where h != depL {
                    maxVal = max(maxVal, fused[rowBase + h])
                }
                var sumExp: Float = 0
                for h in 0..<w where h != depL {
                    sumExp += exp(fused[rowBase + h] - maxVal)
                }
                let conf = exp(fused[rowBase + headL] - maxVal) / max(sumExp, 1e-9)

                let relBase = (depL * w + headL) * raw.numLabels
                var bestRel = 0
                var bestRelVal = -Float.infinity
                for r in 0..<raw.numLabels where relBase + r < raw.relLogits.count {
                    let v = raw.relLogits[relBase + r]
                    if v > bestRelVal {
                        bestRelVal = v
                        bestRel = r
                    }
                }
                let relName = (headL == 0)
                    ? "root"
                    : (bestRel < raw.labels.count ? raw.labels[bestRel] : "irab:other")
                let existing = updatedTokens[ti].syntax
                let pos = existing?.pos ?? updatedTokens[ti].parses.first?.pos ?? .noun
                let posScore = existing?.posScore ?? 1.0
                let shortLabel = relName.hasPrefix("irab:") ? String(relName.dropFirst(5)) : relName
                let sourceStr = dpAppliedCount > 0
                    ? "CAMeLBERT-Mix MST + AraBERTv02 DP (\(Int((conf * 100).rounded()))%)"
                    : "CAMeLBERT-Mix MST (\(Int((conf * 100).rounded()))%)"

                updatedTokens[ti].syntax = TokenSyntax(
                    head: UInt32(localHead),
                    relation: relName,
                    pos: pos,
                    posScore: posScore,
                    confidence: conf,
                    uncertain: conf < 0.7,
                    shortLabel: shortLabel,
                    source: sourceStr
                )

                // Extract optional multi-task word-final iʿrāb prediction (3rd ONNX output)
                if let irabLogits = raw.irabLogits, raw.numIrabClasses >= 14 {
                    let iBase = depL * raw.numIrabClasses
                    if iBase + 14 <= irabLogits.count {
                        var bestC = 0
                        var bestV = -Float.infinity
                        for c in 0..<14 {
                            let v = irabLogits[iBase + c]
                            if v > bestV { bestV = v; bestC = c }
                        }
                        var sExp: Float = 0
                        for c in 0..<14 { sExp += exp(irabLogits[iBase + c] - bestV) }
                        let iConf = 1.0 / max(sExp, 1e-9)
                        neuralIrabByToken[ti] = (Self.irabClasses[bestC], iConf)
                    }
                }
            }
        }

        var finalArcs = usedCamelBert
            ? DependencyArcs.build(tokens: updatedTokens, sentences: sentences)
            : baseArcs

        // Fallback when CAMeLBERT-Mix ONNX isn't installed yet: still apply DP resolutions onto baseline tree.
        if !usedCamelBert && !dpResolutions.isEmpty {
            let (t2, a2, count) = ArabertDpService.applyToSyntax(
                tokens: updatedTokens,
                sentences: sentences,
                arcs: finalArcs,
                resolutions: dpResolutions
            )
            updatedTokens = t2
            finalArcs = a2
            dpAppliedCount = count
        }

        // Stage 4 & 5: Neuro-Symbolic Vocalization & Parse Reconciliation
        // Combines: (1) Bayan CATT-EO fast diacritization (if installed),
        // (2) Multi-task CAMeLBERT-Mix word-final iʿrāb head (if present),
        // (3) Tree-guided iʿrāb + Symboliser tanwīn legality + CAMeL morph-lattice snapping.
        let cattSentence = BayanTtsService.shared.diacritizeFast(text: sentenceText, modelsRoot: modelsRoot)
        let cattAligned = cattSentence.map { Self.alignDiacritizedWords(cattText: $0, tokens: updatedTokens) } ?? [:]
        let reconciledCount = reconcileVocalizationAndParses(
            tokens: &updatedTokens,
            arcs: finalArcs,
            profiles: profiles,
            cattWords: cattAligned,
            neuralIrab: neuralIrabByToken
        )

        return ArabicPipelineOutput(
            tokens: updatedTokens,
            arcs: finalArcs,
            dpResolutions: dpResolutions,
            usedCamelBert: usedCamelBert,
            dpAppliedCount: dpAppliedCount,
            reconciledParseCount: reconciledCount,
            usedBayanCatt: !cattAligned.isEmpty,
            usedNeuralIrab: !neuralIrabByToken.isEmpty
        )
    }

    /// Formats a concise syntactic hint for a selected token to enrich E5-Small / SLM / BYOK prompts.
    public static func syntacticContextHint(
        tokenIndex: Int,
        tokens: [TokenAnalysis],
        arcs: [DependencyArc]
    ) -> String? {
        guard tokens.indices.contains(tokenIndex),
              let arc = arcs.first(where: { $0.dependentIndex == tokenIndex })
        else { return nil }
        let syn = tokens[tokenIndex].syntax
        let role = syn?.shortLabel.isEmpty == false ? syn!.shortLabel : arc.label
        if arc.isRoot {
            return "Syntactic role: clause root (\(role))"
        }
        guard tokens.indices.contains(arc.headIndex) else { return nil }
        let headSurface = tokens[arc.headIndex].surface
        return "Syntactic role: \(role) (\(arc.label)) attached to head '\(headSurface)'"
    }

    // MARK: - Stage 4 & 5: Neuro-Symbolic Vocalization & Parse Reconciliation

    /// Exact 14 word-final iʿrāb classes matching `train_camelbert_syntax.py`.
    public static let irabClasses: [String] = [
        "",              // 0: none
        "\u{064E}",      // 1: fatha
        "\u{064F}",      // 2: damma
        "\u{0650}",      // 3: kasra
        "\u{0652}",      // 4: sukun
        "\u{064B}",      // 5: fathatan
        "\u{064C}",      // 6: dammatan
        "\u{064D}",      // 7: kasratan
        "\u{0651}\u{064E}", // 8: shadda + fatha
        "\u{0651}\u{064F}", // 9: shadda + damma
        "\u{0651}\u{0650}", // 10: shadda + kasra
        "\u{0651}\u{064B}", // 11: shadda + fathatan
        "\u{0651}\u{064C}", // 12: shadda + dammatan
        "\u{0651}\u{064D}", // 13: shadda + kasratan
    ]

    private func reconcileVocalizationAndParses(
        tokens: inout [TokenAnalysis],
        arcs: [DependencyArc],
        profiles: [SymbolicProfile],
        cattWords: [Int: String],
        neuralIrab: [Int: (mark: String, conf: Float)]
    ) -> Int {
        let arcByDep = Dictionary(uniqueKeysWithValues: arcs.map { ($0.dependentIndex, $0) })
        // Heads of `irab:poss` are construct-state nouns (muḍāf) which NEVER take tanwīn.
        let mudafHeads = Set(arcs.filter { $0.label == "irab:poss" }.map(\.headIndex))

        func expectedCase(for idx: Int, depth: Int = 0) -> String? {
            guard depth < 4, let arc = arcByDep[idx] else { return nil }
            switch arc.label {
            case "irab:subj", "irab:pass", "irab:pred", "irab:ipred":
                return "NOM"
            case "irab:obj", "irab:circ", "irab:cog", "irab:spec", "irab:isubj":
                return "ACC"
            case "irab:poss", "irab:gen":
                return "GEN"
            case "irab:adj", "irab:conj", "irab:app":
                return arc.isRoot ? nil : expectedCase(for: arc.headIndex, depth: depth + 1)
            default:
                return nil
            }
        }

        var changed = 0
        for idx in tokens.indices {
            // Respect explicit user-typed diacritics (e.g. vowelled Quranic verses).
            let userAlreadyVowelled = Self.countArabicMarks(tokens[idx].surface) >= 2
            let arc = arcByDep[idx]
            let wantCase = expectedCase(for: idx)
            let wantPos: PartOfSpeech? = switch arc?.label {
            case "irab:adj": .adj
            case "irab:prp": .adp
            case "irab:subj", "irab:pass", "irab:obj", "irab:poss", "irab:gen": .noun
            default: nil
            }

            let prof = idx < profiles.count ? profiles[idx] : SymbolicProfile(tokens[idx])
            let isMudaf = mudafHeads.contains(idx)
            let isNominal = prof.canBeNoun || prof.isLikelyAdj
            let forbidTanwin = !isNominal || prof.isDefinite || isMudaf || prof.hasPronominalSuffix
            let cattWord = cattWords[idx]
            let nIrab = neuralIrab[idx]

            // Step A: Re-rank CAMeL morphological parses using tree case/POS + CATT-EO internal vowels + neural iʿrāb + tanwīn legality
            if tokens[idx].parses.count > 1 {
                let originalTop = tokens[idx].parses[0].lemma + "|" + (tokens[idx].parses[0].vocalized ?? "")
                let reranked = tokens[idx].parses.enumerated().sorted { a, b in
                    let sa = scoreParse(
                        a.element, wantCase: wantCase, wantPos: wantPos,
                        cattWord: cattWord, neuralIrab: nIrab, forbidTanwin: forbidTanwin
                    ) + a.element.score
                    let sb = scoreParse(
                        b.element, wantCase: wantCase, wantPos: wantPos,
                        cattWord: cattWord, neuralIrab: nIrab, forbidTanwin: forbidTanwin
                    ) + b.element.score
                    if abs(sa - sb) > 1e-5 { return sa > sb }
                    return a.offset < b.offset
                }.map(\.element)

                let newTop = reranked[0].lemma + "|" + (reranked[0].vocalized ?? "")
                if newTop != originalTop {
                    tokens[idx].parses = reranked
                    changed += 1
                }
            }

            // Step B: Reconcile token.vocalization (skip if user already typed full diacritics or non-Arabic)
            guard !userAlreadyVowelled, Self.containsArabicLetter(tokens[idx].surface) else { continue }

            let topParseVoc = tokens[idx].parses.first?.vocalized
            let baseVoc: String
            var conf: Float = tokens[idx].vocalization?.confidence ?? 0.65

            if let cw = cattWord {
                // Snap to CAMeL lattice candidate when its base letters match and internal vowels agree strongly
                if let pv = topParseVoc,
                   Self.stripArabicMarks(pv) == Self.stripArabicMarks(cw),
                   Self.internalVowelAgreement(pv, cw) >= 0.72
                {
                    baseVoc = pv
                    conf = max(conf, 0.90)
                } else {
                    baseVoc = cw
                    conf = max(conf, 0.84)
                }
            } else if let pv = topParseVoc,
                      Self.stripArabicMarks(pv) == Self.stripArabicMarks(tokens[idx].surface)
            {
                baseVoc = pv
                conf = max(conf, 0.78)
            } else if let existing = tokens[idx].vocalization?.text, !existing.isEmpty {
                baseVoc = existing
            } else {
                continue
            }

            var finalVoc = baseVoc
            // Enforce tree-guided iʿrāb case & tanwīn legality on inflectable nouns/adjectives
            if let wc = wantCase, isNominal, Self.isInflectableEnding(finalVoc) {
                let targetMark = Self.caseMark(for: wc, allowTanwin: !forbidTanwin, word: finalVoc)
                if !targetMark.isEmpty {
                    finalVoc = Self.setFinalDiacritic(finalVoc, mark: targetMark)
                    conf = max(conf, 0.88)
                }
            } else if let ni = nIrab, ni.conf >= 0.68, !ni.mark.isEmpty {
                let isTanwinMark = ni.mark.contains("\u{064B}") || ni.mark.contains("\u{064C}") || ni.mark.contains("\u{064D}")
                if !(forbidTanwin && isTanwinMark) {
                    finalVoc = Self.setFinalDiacritic(finalVoc, mark: ni.mark)
                    conf = max(conf, min(0.92, ni.conf))
                }
            } else if forbidTanwin, Self.hasFinalTanwin(finalVoc) {
                finalVoc = Self.stripTanwinToShortVowel(finalVoc)
            }

            if finalVoc != tokens[idx].vocalization?.text {
                tokens[idx].vocalization = Vocalization(
                    text: finalVoc,
                    confidence: conf,
                    uncertain: conf < 0.72
                )
                changed += 1
            }
        }
        return changed
    }

    private func scoreParse(
        _ parse: CandidateParse,
        wantCase: String?,
        wantPos: PartOfSpeech?,
        cattWord: String?,
        neuralIrab: (mark: String, conf: Float)?,
        forbidTanwin: Bool
    ) -> Float {
        var b: Float = 0
        if let wc = wantCase, parse.unimorphTags.contains(wc) { b += 0.35 }
        if let wp = wantPos, parse.pos == wp { b += 0.20 }
        if let pv = parse.vocalized, !pv.isEmpty {
            if let cw = cattWord {
                b += 0.55 * Self.internalVowelAgreement(pv, cw)
            }
            if let ni = neuralIrab, ni.conf >= 0.55, !ni.mark.isEmpty {
                if Self.finalDiacritic(pv) == ni.mark { b += 0.30 * ni.conf }
            }
            if forbidTanwin && Self.hasFinalTanwin(pv) { b -= 0.60 }
        }
        return b
    }

    // MARK: - Arabic Diacritic & Alignment Helpers (Shared with Semantic Homograph Feedback)

    /// Reconciles German (`de`) morphological parses against the sentence's Universal Dependencies
    /// syntax tree (`de.pack/syntax.bin`) so ambiguous forms (e.g. `der` NOM.MASC vs DAT/GEN.FEM,
    /// `die` NOM vs ACC, `den` ACC.MASC vs DAT.PL, `sein` VERB vs DET) are ranked by clause role.
    public static func reconcileGermanParsesWithTree(
        tokens: [TokenAnalysis],
        arcs: [DependencyArc]
    ) -> [TokenAnalysis] {
        guard !tokens.isEmpty, !arcs.isEmpty else { return tokens }
        let arcByDep = Dictionary(uniqueKeysWithValues: arcs.map { ($0.dependentIndex, $0) })

        func expectedCase(for idx: Int, depth: Int = 0) -> String? {
            guard depth < 3, let arc = arcByDep[idx] else { return nil }
            switch arc.label {
            case "nsubj", "nsubj:pass", "csubj":
                return "NOM"
            case "obj":
                return "ACC"
            case "iobj":
                return "DAT"
            case "det", "amod", "appos", "conj":
                return arc.isRoot ? nil : expectedCase(for: arc.headIndex, depth: depth + 1)
            default:
                return nil
            }
        }

        var updated = tokens
        for idx in updated.indices {
            guard updated[idx].parses.count > 1, let arc = arcByDep[idx] else { continue }
            let wantCase = expectedCase(for: idx)
            let wantPos: PartOfSpeech? = switch arc.label {
            case "det": .det
            case "amod": .adj
            case "case": .adp
            case "aux", "cop": .aux
            case "advmod": .adv
            case "cc", "mark": .conj
            case "nsubj", "nsubj:pass", "obj", "iobj": .noun
            default: nil
            }
            guard wantCase != nil || wantPos != nil else { continue }

            updated[idx].parses = updated[idx].parses.enumerated().sorted { a, b in
                var sa = a.element.score
                var sb = b.element.score
                if let wc = wantCase {
                    if a.element.unimorphTags.contains(wc) { sa += 0.35 }
                    if b.element.unimorphTags.contains(wc) { sb += 0.35 }
                }
                if let wp = wantPos {
                    if a.element.pos == wp { sa += 0.25 }
                    if b.element.pos == wp { sb += 0.25 }
                }
                if abs(sa - sb) > 1e-5 { return sa > sb }
                return a.offset < b.offset
            }.map(\.element)
        }
        return updated
    }

    /// Promotes a semantically recommended reading (from E5-Small / Local SLM / BYOK) onto a token.
    /// Works across all languages (Arabic diacritic-normalized + final iʿrāb preservation, and
    /// case-insensitive Latin/German lemma/form matching).
    public static func applyRecommendedReading(
        reading: String,
        to token: TokenAnalysis
    ) -> (updatedToken: TokenAnalysis, matchedParseIndex: Int?) {
        let trimmed = reading.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return (token, nil) }

        if !containsArabicLetter(token.surface) {
            let needle = trimmed.lowercased()
            var bestIdx: Int? = nil
            var bestScore = 0
            for (i, p) in token.parses.enumerated() {
                let s: Int
                if p.lemma.lowercased() == needle { s = 100 }
                else if let pv = p.vocalized?.lowercased(), pv == needle { s = 95 }
                else if needle.contains(p.lemma.lowercased()) || p.lemma.lowercased().contains(needle) { s = 60 }
                else { s = 0 }
                if s > bestScore {
                    bestScore = s
                    bestIdx = i
                }
            }
            return (token, bestScore >= 60 ? bestIdx : nil)
        }

        let strippedRec = stripArabicMarks(trimmed)
        guard !strippedRec.isEmpty else { return (token, nil) }

        var copy = token
        var bestIdx: Int? = nil
        var bestScore = -1
        for (i, p) in copy.parses.enumerated() {
            var s = 0
            if let pv = p.vocalized, pv == reading { s = 100 }
            else if p.lemma == reading { s = 90 }
            else if let pv = p.vocalized, stripArabicMarks(pv) == strippedRec { s = 60 }
            else if stripArabicMarks(p.lemma) == strippedRec { s = 50 }
            if s > bestScore {
                bestScore = s
                bestIdx = i
            }
        }

        let matchedVoc: String? = if let bi = bestIdx, bestScore >= 50 {
            copy.parses[bi].vocalized ?? (countArabicMarks(reading) > 0 ? reading : nil)
        } else if countArabicMarks(reading) > 0 && stripArabicMarks(reading) == stripArabicMarks(copy.surface) {
            reading
        } else {
            nil
        }

        if let mv = matchedVoc, stripArabicMarks(mv) == stripArabicMarks(copy.surface) {
            // Preserve the existing syntactic final iʿrāb ending if the token already had one.
            var finalVoc = mv
            if let existing = copy.vocalization?.text, !existing.isEmpty {
                let existingEnd = finalDiacritic(existing)
                if !existingEnd.isEmpty && finalDiacritic(mv).isEmpty {
                    finalVoc = setFinalDiacritic(mv, mark: existingEnd)
                }
            }
            copy.vocalization = Vocalization(text: finalVoc, confidence: 0.94, uncertain: false)
        }
        return (copy, bestScore >= 50 ? bestIdx : nil)
    }

    static func alignDiacritizedWords(cattText: String, tokens: [TokenAnalysis]) -> [Int: String] {
        let cattWords = cattText.split(whereSeparator: { $0.isWhitespace }).map(String.init)
        guard !cattWords.isEmpty else { return [:] }
        var aligned: [Int: String] = [:]
        var cursor = 0
        for (idx, tok) in tokens.enumerated() {
            let target = stripArabicMarks(tok.surface)
            guard !target.isEmpty else { continue }
            let searchEnd = min(cattWords.count, cursor + 4)
            for j in cursor..<searchEnd {
                let cand = cattWords[j].trimmingCharacters(in: CharacterSet.punctuationCharacters)
                if stripArabicMarks(cand) == target {
                    aligned[idx] = cand
                    cursor = j + 1
                    break
                }
            }
        }
        return aligned
    }

    static func isArabicMark(_ scalar: UnicodeScalar) -> Bool {
        let v = scalar.value
        return (v >= 0x0610 && v <= 0x061A) || (v >= 0x064B && v <= 0x065F) || v == 0x0670 || v == 0x0640
    }

    static func containsArabicLetter(_ s: String) -> Bool {
        s.unicodeScalars.contains { $0.value >= 0x0621 && $0.value <= 0x064A }
    }

    static func countArabicMarks(_ s: String) -> Int {
        s.unicodeScalars.filter {
            let v = $0.value
            return (v >= 0x064B && v <= 0x0652) || v == 0x0670
        }.count
    }

    static func stripArabicMarks(_ s: String) -> String {
        var out = String.UnicodeScalarView()
        for sc in s.unicodeScalars {
            if isArabicMark(sc) { continue }
            if sc.value == 0x0671 { out.append(UnicodeScalar(0x0627)!) } // ٱ -> ا
            else if sc.value >= 0x0621 && sc.value <= 0x064A { out.append(sc) }
        }
        return String(out)
    }

    /// Splits a vocalized Arabic word into `(baseLetter, attachedMarks)` pairs.
    private static func splitLetters(_ word: String) -> [(UnicodeScalar, String)] {
        var result: [(UnicodeScalar, String)] = []
        for sc in word.unicodeScalars {
            if sc.value == 0x0640 { continue }
            if isArabicMark(sc) {
                if !result.isEmpty {
                    result[result.count - 1].1.unicodeScalars.append(sc)
                }
            } else {
                result.append((sc, ""))
            }
        }
        return result
    }

    /// Compares internal (non-final) diacritics between two vocalizations of the same word.
    static func internalVowelAgreement(_ a: String, _ b: String) -> Float {
        let la = splitLetters(a)
        let lb = splitLetters(b)
        guard la.count == lb.count, la.count >= 2 else { return 0 }
        var total = 0
        var matched = 0
        for i in 0..<(la.count - 1) {
            if la[i].0 != lb[i].0 { return 0 }
            let ma = la[i].1.filter { $0 != "\u{0652}" } // ignore optional sukun
            let mb = lb[i].1.filter { $0 != "\u{0652}" }
            if ma.isEmpty && mb.isEmpty { continue }
            total += 1
            if ma == mb { matched += 1 }
        }
        return total == 0 ? 1.0 : Float(matched) / Float(total)
    }

    static func finalDiacritic(_ word: String) -> String {
        guard let last = splitLetters(word).last else { return "" }
        let marks = last.1
        let hasShadda = marks.contains("\u{0651}")
        let vowel = marks.last(where: { "\u{064B}\u{064C}\u{064D}\u{064E}\u{064F}\u{0650}\u{0652}".contains($0) })
        let vStr = vowel.map(String.init) ?? ""
        return (hasShadda && !vStr.isEmpty && vStr != "\u{0652}") ? ("\u{0651}" + vStr) : vStr
    }

    static func hasFinalTanwin(_ word: String) -> Bool {
        let f = finalDiacritic(word)
        return f.contains("\u{064B}") || f.contains("\u{064C}") || f.contains("\u{064D}")
    }

    static func isInflectableEnding(_ word: String) -> Bool {
        guard let last = splitLetters(word).last else { return false }
        let ch = last.0.value
        // Bare alif, alif maqsura, ya, waw are typically invariant/long-vowel endings
        return ch != 0x0627 && ch != 0x0649 && ch != 0x064A && ch != 0x0648
    }

    static func caseMark(for caseTag: String, allowTanwin: Bool, word: String) -> String {
        switch caseTag {
        case "NOM": return allowTanwin ? "\u{064C}" : "\u{064F}"
        case "GEN": return allowTanwin ? "\u{064D}" : "\u{0650}"
        case "ACC":
            if allowTanwin {
                // Only use fathatan directly on tāʾ marbūṭa or hamza (other nouns require orthographical alif).
                let last = splitLetters(word).last?.0.value
                return (last == 0x0629 || last == 0x0621) ? "\u{064B}" : "\u{064E}"
            }
            return "\u{064E}"
        default: return ""
        }
    }

    static func setFinalDiacritic(_ word: String, mark: String) -> String {
        var letters = splitLetters(word)
        guard !letters.isEmpty else { return word }
        let lastIdx = letters.count - 1
        let hadShadda = letters[lastIdx].1.contains("\u{0651}")
        let newHasShadda = mark.contains("\u{0651}")
        letters[lastIdx].1 = (hadShadda && !newHasShadda) ? ("\u{0651}" + mark) : mark
        var out = ""
        for (sc, m) in letters {
            out.unicodeScalars.append(sc)
            out.append(m)
        }
        return out
    }

    static func stripTanwinToShortVowel(_ word: String) -> String {
        let f = finalDiacritic(word)
        if f.contains("\u{064B}") { return setFinalDiacritic(word, mark: "\u{064E}") }
        if f.contains("\u{064C}") { return setFinalDiacritic(word, mark: "\u{064F}") }
        if f.contains("\u{064D}") { return setFinalDiacritic(word, mark: "\u{0650}") }
        return word
    }

    // MARK: - Chu–Liu / Edmonds Maximum Spanning Tree (Root = 0)

    /// Exact Chu–Liu/Edmonds MST over an `n x n` score matrix (`scores[dep * n + head]`, root = 0).
    /// Returns `heads` of length `n` where `heads[0] = 0` and `heads[1..<n]` is guaranteed acyclic.
    public func decodeChuLiuEdmonds(scores: [Float], n: Int) -> [Int] {
        guard n > 1 else { return [0] }
        var bestHead = Array(repeating: 0, count: n)
        for dep in 1..<n {
            var bh = 0
            var bv = -Float.infinity
            for h in 0..<n where h != dep {
                let v = scores[dep * n + h]
                if v > bv {
                    bv = v
                    bh = h
                }
            }
            bestHead[dep] = bh
        }

        // Detect first cycle among 1..<n
        var state = Array(repeating: 0, count: n) // 0=unvisited, 1=visiting, 2=done
        var cycle: [Int] = []
        for start in 1..<n where state[start] == 0 {
            var path: [Int] = []
            var cur = start
            while cur != 0 && state[cur] == 0 {
                state[cur] = 1
                path.append(cur)
                cur = bestHead[cur]
            }
            if cur != 0 && state[cur] == 1, let pos = path.firstIndex(of: cur) {
                cycle = Array(path[pos...])
                break
            }
            for node in path { state[node] = 2 }
        }
        if cycle.isEmpty {
            return bestHead
        }

        // Contract cycle into a supernode and recurse
        let inCycle = Set(cycle)
        var comp = Array(repeating: 0, count: n)
        let cycleId = 1
        var nextId = 2
        for node in 1..<n {
            if inCycle.contains(node) {
                comp[node] = cycleId
            } else {
                comp[node] = nextId
                nextId += 1
            }
        }
        let m = nextId
        var contracted = Array(repeating: -Float(1e9), count: m * m)
        var bestInOrigin = Array(repeating: (-1, -1), count: m) // (dep_orig, head_orig) entering cycleId from hComp
        var bestOutOrigin = Array(repeating: -1, count: m) // head_orig in cycleId for dep outside cycle

        let cycleWeight: Float = cycle.reduce(0) { $0 + scores[$1 * n + bestHead[$1]] }

        for u in 1..<n {
            for h in 0..<n where h != u {
                let cu = comp[u]
                let ch = comp[h]
                if cu == ch { continue }
                let w: Float
                if cu == cycleId {
                    // Edge entering cycle: gain = score(u, h) - score(u, bestHead[u]) + cycleWeight
                    w = scores[u * n + h] - scores[u * n + bestHead[u]] + cycleWeight
                    if w > contracted[cu * m + ch] {
                        contracted[cu * m + ch] = w
                        bestInOrigin[ch] = (u, h)
                    }
                } else if ch == cycleId {
                    w = scores[u * n + h]
                    if w > contracted[cu * m + ch] {
                        contracted[cu * m + ch] = w
                        bestOutOrigin[cu] = h
                    }
                } else {
                    w = scores[u * n + h]
                    if w > contracted[cu * m + ch] {
                        contracted[cu * m + ch] = w
                    }
                }
            }
        }

        let contractedHeads = decodeChuLiuEdmonds(scores: contracted, n: m)
        var result = bestHead
        // Expand contracted edges back to original indices
        let origOfComp = Dictionary(uniqueKeysWithValues: (1..<n).filter { !inCycle.contains($0) }.map { (comp[$0], $0) })
        for cNode in 1..<m {
            let cHead = contractedHeads[cNode]
            if cNode == cycleId {
                let (depOrig, headOrig) = bestInOrigin[cHead]
                if depOrig > 0 && headOrig >= 0 {
                    result[depOrig] = headOrig
                }
            } else if let depOrig = origOfComp[cNode] {
                if cHead == 0 {
                    result[depOrig] = 0
                } else if cHead == cycleId {
                    let hOrig = bestOutOrigin[cNode]
                    result[depOrig] = hOrig >= 0 ? hOrig : cycle[0]
                } else if let hOrig = origOfComp[cHead] {
                    result[depOrig] = hOrig
                }
            }
        }
        return result
    }
}

/// Lightweight symbolic φ-feature profile extracted from `morph-core`'s CAMeL parses.
private struct SymbolicProfile {
    let canBeNoun: Bool
    let isLikelyAdj: Bool
    let isPrep: Bool
    let isDefinite: Bool
    let hasPronominalSuffix: Bool
    let hasMasc: Bool
    let hasFem: Bool
    let hasSg: Bool
    let hasDu: Bool
    let hasPl: Bool

    init(_ token: TokenAnalysis) {
        let top = token.parses.prefix(3)
        self.canBeNoun = top.contains { $0.pos == .noun || $0.pos == .propn }
        self.isLikelyAdj = token.parses.first?.pos == .adj || (top.contains { $0.pos == .adj } && !top.contains { $0.pos == .verb })
        self.isPrep = token.parses.first?.pos == .adp
        self.isDefinite = token.parses.first?.morphemes.contains(where: {
            $0.morphemeType == .proclitic && ($0.surface == "ال" || $0.gloss.contains("DEF"))
        }) ?? false
        let tags = Set(top.flatMap(\.unimorphTags))
        self.hasPronominalSuffix = tags.contains { $0.hasPrefix("PSS") }
            || (token.parses.first?.morphemes.contains(where: {
                $0.morphemeType == .enclitic || ($0.morphemeType == .suffix && $0.gloss.contains("POSS"))
            }) ?? false)
        self.hasMasc = tags.contains("MASC")
        self.hasFem = tags.contains("FEM")
        self.hasSg = tags.contains("SG")
        self.hasDu = tags.contains("DU")
        self.hasPl = tags.contains("PL")
    }

    func phiAgrees(with adj: SymbolicProfile) -> Bool {
        // MSA deflected agreement: plural non-human head agrees with FEM.SG adjective
        if hasPl && adj.hasFem && adj.hasSg { return true }
        let genderOk = (!hasMasc && !hasFem) || (!adj.hasMasc && !adj.hasFem)
            || (hasMasc && adj.hasMasc) || (hasFem && adj.hasFem)
        let numOk = (!hasSg && !hasDu && !hasPl) || (!adj.hasSg && !adj.hasDu && !adj.hasPl)
            || (hasSg && adj.hasSg) || (hasDu && adj.hasDu) || (hasPl && adj.hasPl)
        return genderOk && numOk
    }
}
