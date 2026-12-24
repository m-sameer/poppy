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
    public var selectedTokenIndex: Int
    public var sentenceLanguage: Language?

    public init(
        response: AnalysisResponse,
        selectedParseIndex: Int = 0,
        tokens: [TokenAnalysis] = [],
        arcs: [DependencyArc] = [],
        selectedTokenIndex: Int = 0,
        sentenceLanguage: Language? = nil
    ) {
        self.response = response
        self.selectedParseIndex = selectedParseIndex
        self.tokens = tokens
        self.arcs = arcs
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
        sentenceLanguage ?? active?.language ?? response.languageCandidates.first?.language ?? .en
    }

    public func roleLine(_ arc: DependencyArc) -> String {
        guard !arc.isRoot, tokens.indices.contains(arc.headIndex) else {
            return "Main word of the sentence"
        }
        let head = BiDiFormatting.isolate(tokens[arc.headIndex].surface)
        return "\(relationLabel(relation: arc.label)) \(head)"
    }

    /// The line under the sentence: what the current word does in it.
    public var currentRole: String {
        if arcs.isEmpty {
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

/// A piece of the written word with its meaning.
public struct WordPart: Equatable {
    public enum Kind { case core, affix, link }

    public let text: String
    public let gloss: String
    public let kind: Kind
}

/// Another reading of the same word; `detail` says how it differs.
public struct OtherReading: Equatable {
    public let index: Int
    public let parse: CandidateParse
    public let detail: String
}

public enum ReadingRules {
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
    /// letters, so together they form one piece showing those letters.
    public static func parts(of parse: CandidateParse, written: String) -> [WordPart] {
        MorphemeChipLayout.buildSlots(from: parse.morphemes).map { slot in
            switch slot {
            case .stackedRootPattern(let root, _):
                return WordPart(
                    text: BiDiFormatting.isolate(letters(of: root, in: written) ?? root.surface),
                    gloss: root.gloss,
                    kind: .core
                )
            case .single(let morpheme):
                let kind: WordPart.Kind
                switch morpheme.morphemeType {
                case .stem, .root, .pattern: kind = .core
                case .linkingElement, .zeroMorpheme: kind = .link
                case .proclitic, .prefix, .suffix, .enclitic: kind = .affix
                }
                return WordPart(
                    text: MorphemeChipLayout.formattedSurface(for: morpheme),
                    gloss: morpheme.gloss,
                    kind: kind
                )
            }
        }
    }

    private static func letters(of morpheme: Morpheme, in written: String) -> String? {
        guard let span = morpheme.span else { return nil }
        let start = Int(span.utf16Start), end = Int(span.utf16End)
        let text = written as NSString
        guard start < end, end <= text.length else { return nil }
        return text.substring(with: NSRange(location: start, length: end - start))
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
