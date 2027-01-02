import Foundation
import PoppyBridge

/// What the reading view shows. Shared by macOS and iOS (`SPEC.md §8.3`);
/// mirrors Android's `ReadingState.kt`. Presentation only: every reading and
/// every link comes from morph-core.
public struct Reading: Equatable {
    public var response: AnalysisResponse
    public var selectedParseIndex: Int
    public var tokens: [TokenAnalysis]
    public var arcs: [DependencyArc]
    public var phrases: [Phrase]
    public var selectedTokenIndex: Int
    public var sentenceLanguage: Language?

    public init(
        response: AnalysisResponse,
        selectedParseIndex: Int = 0,
        tokens: [TokenAnalysis] = [],
        arcs: [DependencyArc] = [],
        phrases: [Phrase] = [],
        selectedTokenIndex: Int = 0,
        sentenceLanguage: Language? = nil
    ) {
        self.response = response
        self.selectedParseIndex = selectedParseIndex
        self.tokens = tokens
        self.arcs = arcs
        self.phrases = phrases
        self.selectedTokenIndex = selectedTokenIndex
        self.sentenceLanguage = sentenceLanguage
    }

    public var activeIndex: Int {
        min(max(0, selectedParseIndex), max(0, response.parses.count - 1))
    }

    public var active: CandidateParse? {
        response.parses.isEmpty ? nil : response.parses[activeIndex]
    }

    public var language: Language {
        sentenceLanguage ?? active?.language ?? response.languageCandidates.first?.language ?? .de
    }

    public func roleLine(_ arc: DependencyArc) -> String {
        guard !arc.isRoot, tokens.indices.contains(arc.headIndex) else {
            return "Main word of the sentence"
        }
        let head = BiDiFormatting.isolate(ReadingRules.written(tokens[arc.headIndex]))
        return "\(relationLabel(relation: arc.label)) \(head)"
    }

    /// The line under the sentence: what the current word does in it.
    public var currentRole: String {
        guard tokens.indices.contains(selectedTokenIndex),
              ReadingRules.hasUncertainVowels(tokens[selectedTokenIndex])
        else { return linkLine }
        return "\(linkLine)\n\(ReadingRules.uncertainVowels)"
    }

    /// How the word at `index` is linked to the current one.
    func link(of index: Int) -> WordLink? {
        guard index != selectedTokenIndex else { return nil }
        for arc in arcs where !arc.isRoot {
            if arc.dependentIndex == selectedTokenIndex, arc.headIndex == index { return .head }
            if arc.dependentIndex == index, arc.headIndex == selectedTokenIndex { return .dependent }
        }
        return nil
    }

    var linkLine: String {
        if arcs.isEmpty {
            if language == .ar { return ReadingRules.arabicLinksScope }
            let name = BiDiFormatting.languageDisplayName(language)
            return "Sentence links are not available for \(name) yet."
        }
        guard let arc = arcs.first(where: { $0.dependentIndex == selectedTokenIndex }) else {
            return "This word has no link."
        }
        return roleLine(arc)
    }
}

public enum ReadingTab: String, CaseIterable {
    case word = "Word"
    case sentence = "Sentence"
}

/// One line of the sentence outline. `arc` is nil when the word has no link.
public struct OutlineRow: Equatable {
    public let tokenIndex: Int
    public let depth: Int
    public let arc: DependencyArc?
}

/// Phrases of one clause that stand next to each other. A clause that another one
/// interrupts takes up two lines.
public struct ClauseLine: Equatable {
    public let caption: String
    public let depth: Int
    public var phrases: [Phrase]
}

/// A piece of the written word with its Leipzig/UD metadata and Bertin role.
public struct WordPart: Equatable {
    public enum Kind { case core, affix, link }

    public let text: String
    public let gloss: String
    public let kind: Kind
    public let role: MorphSegmentRole
    public let boundaryPrefix: String
    public let boundarySuffix: String
    public let leipzigGloss: String
    public let functionNote: String
    public let rootOverlay: String?
    public let patternOverlay: String?

    public init(
        text: String,
        gloss: String,
        kind: Kind,
        role: MorphSegmentRole = .stem,
        boundaryPrefix: String = "",
        boundarySuffix: String = "",
        leipzigGloss: String = "",
        functionNote: String = "",
        rootOverlay: String? = nil,
        patternOverlay: String? = nil
    ) {
        self.text = text
        self.gloss = gloss
        self.kind = kind
        self.role = role
        self.boundaryPrefix = boundaryPrefix
        self.boundarySuffix = boundarySuffix
        self.leipzigGloss = leipzigGloss
        self.functionNote = functionNote
        self.rootOverlay = rootOverlay
        self.patternOverlay = patternOverlay
    }
}

/// Another reading of the same word; `detail` says how it differs.
public struct OtherReading: Equatable {
    public let index: Int
    public let parse: CandidateParse
    public let detail: String
}

public enum ReadingRules {
    /// The Arabic parser learned from the Quran and leaves other texts alone (`SPEC.md §10`).
    static let arabicLinksScope = "Sentence links for Arabic cover only the Quran so far."

    /// True of links under the engine's limit, in both languages it was measured on
    /// (`SPEC.md §10.6`).
    static let uncertainLink = "In testing, more than half of the links marked like this were wrong."

    /// How many links are marked with `?`, or nothing when none is.
    static func doubtfulLinks(_ reading: Reading) -> String {
        let links = reading.arcs.filter { !$0.isRoot }
        let doubtful = links.filter { reading.tokens[$0.dependentIndex].syntax?.uncertain == true }.count
        return doubtful == 0 ? "" : " Uncertain links, marked with ?: \(doubtful) of \(links.count)."
    }

    /// The sentence as lines of phrases, in reading order (`SPEC.md §8.4`).
    public static func clauseLines(_ phrases: [Phrase]) -> [ClauseLine] {
        var lines: [ClauseLine] = []
        var seen = Set<UInt32>()
        for (index, phrase) in phrases.enumerated() {
            if index > 0, phrases[index - 1].clause == phrase.clause {
                lines[lines.count - 1].phrases.append(phrase)
                continue
            }
            let isNew = seen.insert(phrase.clause).inserted
            lines.append(ClauseLine(
                caption: isNew ? phrase.clauseLabel : "\(phrase.clauseLabel), continued",
                depth: Int(phrase.depth),
                phrases: [phrase]
            ))
        }
        return lines
    }

    /// Orders a sentence as an indented outline: each word sits under the word
    /// it belongs to (`SPEC.md §8.4`). Words without a usable link stay at the
    /// margin.
    public static func outline(tokenCount: Int, arcs: [DependencyArc]) -> [OutlineRow] {
        let byWord = Dictionary(arcs.map { ($0.dependentIndex, $0) }, uniquingKeysWith: { first, _ in first })
        let children = Dictionary(grouping: arcs.filter { !$0.isRoot }, by: \.headIndex)
        var rows: [OutlineRow] = []
        var seen = Set<Int>()

        func visit(_ index: Int, _ depth: Int) {
            guard seen.insert(index).inserted else { return }
            rows.append(OutlineRow(tokenIndex: index, depth: depth, arc: byWord[index]))
            for child in (children[index] ?? []).map(\.dependentIndex).sorted() {
                visit(child, depth + 1)
            }
        }
        for index in 0..<tokenCount where byWord[index]?.isRoot ?? true { visit(index, 0) }
        // A loop of links has no top word; list what is left at the margin.
        for index in 0..<tokenCount { visit(index, 0) }
        return rows
    }

    /// The written pieces of a word. An Arabic root and pattern share the same
    /// letters, so together they form one piece showing those letters with a
    /// non-concatenative root + pattern overlay slot.
    public static func parts(of parse: CandidateParse, written: String) -> [WordPart] {
        MorphemeChipLayout.buildSlots(from: parse.morphemes).map { slot in
            switch slot {
            case .stackedRootPattern(let root, let pattern):
                return WordPart(
                    text: BiDiFormatting.isolate(letters(of: root, in: written) ?? root.surface),
                    gloss: root.gloss,
                    kind: .core,
                    role: .root,
                    leipzigGloss: leipzigCompact(root.gloss, fallback: "ROOT"),
                    functionNote: "Non-concatenative Semitic root and vocalic template: the consonants carry core lexical meaning while the pattern encodes voice, derivation, and form.",
                    rootOverlay: root.surface,
                    patternOverlay: pattern.surface
                )
            case .single(let morpheme):
                let kind: WordPart.Kind
                let role: MorphSegmentRole
                var bPrefix = ""
                var bSuffix = ""
                let note: String
                switch morpheme.morphemeType {
                case .root:
                    kind = .core; role = .root
                    note = "Consonantal root carrying the core lexical meaning."
                case .pattern:
                    kind = .core; role = .derivational
                    note = "Morphological template/pattern shaping the word’s grammatical form."
                case .stem:
                    kind = .core; role = .stem
                    note = "Core lexical stem of the word."
                case .proclitic:
                    kind = .affix; role = .clitic; bSuffix = "="
                    note = "Proclitic (=): attached to the start of the word (e.g. definite article, preposition, or conjunction)."
                case .enclitic:
                    kind = .affix; role = .clitic; bPrefix = "="
                    note = "Enclitic (=): attached to the end of the word (e.g. possessive or object pronoun)."
                case .prefix:
                    kind = .affix; role = .derivational; bSuffix = "-"
                    note = "Prefix (-): modifies tense, person, negation, or derivation before the stem."
                case .suffix:
                    kind = .affix; role = .inflectional; bPrefix = "-"
                    note = "Inflectional suffix (-): marks grammatical case, number, gender, or person."
                case .linkingElement, .zeroMorpheme:
                    kind = .link; role = .link; bPrefix = "-"; bSuffix = "-"
                    note = "Linking element (Fugenlaut / connector) joining compound stems."
                }
                return WordPart(
                    text: MorphemeChipLayout.formattedSurface(for: morpheme),
                    gloss: morpheme.gloss,
                    kind: kind,
                    role: role,
                    boundaryPrefix: bPrefix,
                    boundarySuffix: bSuffix,
                    leipzigGloss: leipzigCompact(morpheme.gloss, fallback: role.rawValue),
                    functionNote: note,
                    rootOverlay: (role == .root || role == .stem) ? parse.root : nil,
                    patternOverlay: (role == .root || role == .stem) ? parse.pattern : nil
                )
            }
        }
    }

    private static func leipzigCompact(_ gloss: String, fallback: String) -> String {
        let trimmed = gloss.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return fallback }
        // Leipzig glossing uses `.` for fused multi-feature glosses.
        let tokens = trimmed.split(whereSeparator: { $0 == " " || $0 == "," || $0 == ";" })
        if tokens.count <= 3 {
            return tokens.joined(separator: ".")
        }
        return tokens.prefix(3).joined(separator: ".")
    }

    private static func letters(of morpheme: Morpheme, in written: String) -> String? {
        guard let span = morpheme.span else { return nil }
        let start = Int(span.utf16Start), end = Int(span.utf16End)
        let text = written as NSString
        guard start < end, end <= text.length else { return nil }
        return text.substring(with: NSRange(location: start, length: end - start))
    }

    /// The word as shown in its sentence: Arabic carries the vowels the engine chose there
    /// (`SPEC.md §4.5`).
    public static func written(_ token: TokenAnalysis) -> String {
        // POPPY_IOS: the iOS package also builds for macOS, to run its tests, and has no font choice.
        #if os(macOS) && !POPPY_IOS
            if BiDiFormatting.arabicFontChoice == .tashkeelKitab {
                return token.surface
            }
        #endif
        return token.vocalization?.text ?? token.surface
    }

    public static let uncertainVowels = "Vowels uncertain"
    /// Shown under a vowelled sentence.
    public static let vowelCaution =
        "Vowels and case endings are chosen automatically and can be wrong, more often in modern texts. "
            + "Grey words are the doubtful ones."

    public static func hasUncertainVowels(_ token: TokenAnalysis) -> Bool {
        token.vocalization?.uncertain ?? false
    }

    /// The large word at the top. Arabic shows the word as read, with vowels;
    /// other languages show the dictionary form.
    public static func headword(_ parse: CandidateParse) -> String {
        parse.vocalized ?? parse.lemma
    }

    /// Dictionary form, when `headword` shows something else.
    public static func dictionaryForm(_ parse: CandidateParse) -> String? {
        parse.language == .ar && parse.lemma != headword(parse) ? parse.lemma : nil
    }

    public static func form(_ parse: CandidateParse) -> String {
        formLabel(language: parse.language, pos: parse.pos, tags: parse.unimorphTags)
    }

    /// The readings listed under the shown one. Readings that would look the
    /// same as one already on screen are left out; same-looking words are told
    /// apart by their form.
    public static func others(in parses: [CandidateParse], shown: Int) -> [OtherReading] {
        guard parses.indices.contains(shown) else { return [] }
        func word(_ parse: CandidateParse) -> [String] {
            [headword(parse), parse.gloss, wordClass(pos: parse.pos)]
        }
        var seen: Set<[String]> = [word(parses[shown]) + [form(parses[shown])]]
        let rest = parses.enumerated().filter { index, parse in
            index != shown && seen.insert(word(parse) + [form(parse)]).inserted
        }
        let words = rest.map { word($0.element) } + [word(parses[shown])]
        return rest.map { index, parse in
            let unique = words.filter { $0 == word(parse) }.count == 1
            return OtherReading(
                index: index,
                parse: parse,
                detail: unique ? wordClass(pos: parse.pos) : form(parse)
            )
        }
    }

    /// Plain-language support label plus source datasets (`SPEC.md §3.3`).
    public static func evidenceLine(_ parse: CandidateParse) -> String {
        let label: String
        switch parse.evidence {
        case .attested: label = "Listed in the source"
        case .derived: label = "Built by rule from a listed word"
        case .conjectured: label = "Guess from the word’s parts"
        }
        return ([label] + parse.sources).joined(separator: " · ")
    }
}
