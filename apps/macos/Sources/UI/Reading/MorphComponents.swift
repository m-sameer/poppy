import PoppyBridge
import SwiftUI

// MARK: - Bertin Visual Encoding & Leipzig Metadata

/// Distinct morphosyntactic segment role mapped to exactly one visual channel
/// (subtle surface tint + micro-label; never color alone, per WCAG 1.4.1 & Bertin).
public enum MorphSegmentRole: String, Equatable, Sendable {
    case root = "ROOT"
    case stem = "STEM"
    case derivational = "DERIV"
    case inflectional = "INFL"
    case clitic = "CLITIC"
    case link = "LINK"

    public var plainName: String {
        switch self {
        case .root: return "Root + Pattern"
        case .stem: return "Stem"
        case .derivational: return "Derivational"
        case .inflectional: return "Inflectional"
        case .clitic: return "Clitic"
        case .link: return "Linking"
        }
    }

    public var surfaceTint: Color {
        switch self {
        case .root: return Color.accentColor.opacity(0.11)
        case .stem: return Color.primary.opacity(0.06)
        case .derivational: return Color.purple.opacity(0.10)
        case .inflectional: return Color.blue.opacity(0.09)
        case .clitic: return Color.orange.opacity(0.11)
        case .link: return Color.secondary.opacity(0.08)
        }
    }

    public var isRootSalient: Bool {
        self == .root || self == .stem
    }
}

// MARK: - Atomic Primitives (Tier 1 & Tier 2)

/// Compact Leipzig or plain-language gloss aligned directly beneath its target morpheme
/// (Mayer's Spatial Contiguity Principle).
public struct GlossTag: View {
    public let text: String
    public let highlighted: Bool
    public let compact: Bool

    public init(_ text: String, highlighted: Bool = false, compact: Bool = false) {
        self.text = text
        self.highlighted = highlighted
        self.compact = compact
    }

    public var body: some View {
        Text(text)
            .font(compact ? .system(size: 11, weight: highlighted ? .bold : .medium, design: .monospaced)
                          : .system(size: 12, weight: highlighted ? .semibold : .regular))
            .foregroundColor(highlighted ? ReadingColor.link : ReadingColor.quiet)
            .lineLimit(2)
            .multilineTextAlignment(.center)
    }
}

/// Structured morphosyntactic feature badge bound to `UPOS`, `FEATS`, or `DEPREL`.
public struct FeatureChip: View {
    public let category: String
    public let value: String
    public let highlighted: Bool

    public init(category: String, value: String, highlighted: Bool = false) {
        self.category = category
        self.value = value
        self.highlighted = highlighted
    }

    public var body: some View {
        HStack(spacing: 4) {
            Text(category)
                .font(.system(size: 10, weight: .semibold, design: .monospaced))
                .foregroundColor(ReadingColor.quiet)
            Text(value)
                .font(.system(size: 12, weight: .medium))
                .foregroundColor(ReadingColor.text)
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 4)
        .background(highlighted ? ReadingColor.link.opacity(0.14) : Color.primary.opacity(0.05))
        .overlay(
            RoundedRectangle(cornerRadius: 6)
                .stroke(highlighted ? ReadingColor.link : ReadingColor.rule, lineWidth: highlighted ? 1.5 : 1)
        )
        .cornerRadius(6)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(category): \(value)")
    }
}

/// Compact badge surfacing ambiguity (alternative readings or uncertain vowels/links)
/// without adding cognitive clutter to Tier 1.
public struct AmbiguityBadge: View {
    public let label: String
    public let isWarning: Bool
    public let action: (() -> Void)?

    public init(_ label: String, isWarning: Bool = false, action: (() -> Void)? = nil) {
        self.label = label
        self.isWarning = isWarning
        self.action = action
    }

    public var body: some View {
        Group {
            if let action {
                Button(action: action) { chip }
                    .buttonStyle(.plain)
            } else {
                chip
            }
        }
    }

    @Environment(\.colorScheme) private var colorScheme

    private var chip: some View {
        let warnInk = colorScheme == .dark
            ? Color(red: 0.99, green: 0.73, blue: 0.45) // #FDBA74 (>= 4.5:1 on dark)
            : Color(red: 0.60, green: 0.30, blue: 0.0)  // #994C00 (>= 4.5:1 on light)
        let warnTint = Color.orange.opacity(colorScheme == .dark ? 0.20 : 0.14)
        return HStack(spacing: 4) {
            Text(isWarning ? "!" : "±")
                .font(.system(size: 11, weight: .bold, design: .monospaced))
            Text(label)
                .font(.system(size: 12, weight: .medium))
        }
        .foregroundColor(isWarning ? warnInk : ReadingColor.link)
        .padding(.horizontal, 8)
        .padding(.vertical, 3)
        .background(isWarning ? warnTint : ReadingColor.link.opacity(0.10))
        .overlay(
            RoundedRectangle(cornerRadius: 6)
                .stroke(isWarning ? warnInk.opacity(0.55) : ReadingColor.link.opacity(0.45), lineWidth: 1)
        )
        .cornerRadius(6)
    }
}

/// Atomic interactive morpheme segment with:
/// - Bertin visual encoding (tint + micro-label for morpheme type, border style for clitic/affix/core, bold for root)
/// - Leipzig boundary markers (`=` clitic, `-` affix)
/// - Non-concatenative Semitic root + pattern overlay slot
/// - Spatial Contiguity (`GlossTag` directly under the segment)
/// - WCAG 2.2 focus ring (≥3:1) when selected in Tier 2.
public struct MorphemeSegment: View {
    public let part: WordPart
    public let language: Language
    public let selected: Bool
    public let useLeipzig: Bool
    public let onTap: () -> Void
    @State private var isHovered = false

    public init(
        part: WordPart,
        language: Language,
        selected: Bool,
        useLeipzig: Bool,
        onTap: @escaping () -> Void
    ) {
        self.part = part
        self.language = language
        self.selected = selected
        self.useLeipzig = useLeipzig
        self.onTap = onTap
    }

    public var body: some View {
        let glossText = useLeipzig && !part.leipzigGloss.isEmpty ? part.leipzigGloss : part.gloss
        let displaySurface = part.boundaryPrefix + part.text + part.boundarySuffix

        Button(action: onTap) {
            VStack(spacing: 3) {
                // Micro-label guarantees never relying on color alone (WCAG 1.4.1)
                Text(useLeipzig ? part.role.rawValue : part.role.plainName)
                    .font(.system(size: 9, weight: .semibold, design: .monospaced))
                    .foregroundColor(selected ? ReadingColor.link : ReadingColor.quiet)
                    .textCase(.uppercase)

                // Morpheme surface (bold weight = root salience per Bertin)
                ScriptText(displaySurface, language, 21, weight: part.role.isRootSalient ? .bold : .medium)

                // Non-concatenative Semitic root + pattern overlay slot
                if let root = part.rootOverlay {
                    HStack(spacing: 4) {
                        ScriptText(root, language, 12, weight: .semibold)
                        if let pat = part.patternOverlay, !pat.isEmpty {
                            Text("·").foregroundColor(ReadingColor.quiet)
                            ScriptText(pat, language, 12)
                        }
                    }
                    .padding(.horizontal, 5)
                    .padding(.vertical, 1)
                    .background(Color.primary.opacity(0.05))
                    .cornerRadius(4)
                }

                // Spatially contiguous gloss directly aligned under the segment
                if !glossText.isEmpty {
                    GlossTag(glossText, highlighted: selected, compact: useLeipzig)
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 7)
            .background(
                selected
                    ? ReadingColor.link.opacity(0.15)
                    : (isHovered ? ReadingColor.link.opacity(0.08) : part.role.surfaceTint)
            )
            .overlay(borderOverlay)
            .cornerRadius(8)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering in isHovered = hovering }
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(part.role.plainName) \(part.text), \(glossText)")
        .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
    }

    @ViewBuilder
    private var borderOverlay: some View {
        let strokeColor = selected ? ReadingColor.link : ReadingColor.rule
        let width: CGFloat = selected ? 2.0 : 1.0
        switch part.role {
        case .clitic:
            RoundedRectangle(cornerRadius: 8)
                .stroke(strokeColor, style: StrokeStyle(lineWidth: width, dash: [4, 2]))
        case .link:
            RoundedRectangle(cornerRadius: 8)
                .stroke(strokeColor, style: StrokeStyle(lineWidth: width, dash: [2, 2]))
        default:
            RoundedRectangle(cornerRadius: 8)
                .stroke(strokeColor, lineWidth: width)
        }
    }
}

// MARK: - Molecular / Organism Components

/// Tier 1 + Tier 2 `SegmentedWordBar`:
/// Displays morpheme segments in reading order with Leipzig/Plain toggle (Nielsen Heuristic #6)
/// and opens an inline Tier 2 Inspector Card when any morpheme is tapped.
public struct SegmentedWordBar: View {
    public let parse: CandidateParse
    public let parts: [WordPart]
    public let syntacticRoleLine: String?
    public let syntacticDeprel: String?
    @Binding public var useLeipzig: Bool
    @State private var selectedIndex: Int? = nil
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    public init(
        parse: CandidateParse,
        parts: [WordPart],
        syntacticRoleLine: String? = nil,
        syntacticDeprel: String? = nil,
        useLeipzig: Binding<Bool>
    ) {
        self.parse = parse
        self.parts = parts
        self.syntacticRoleLine = syntacticRoleLine
        self.syntacticDeprel = syntacticDeprel
        _useLeipzig = useLeipzig
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .center, spacing: 8) {
                Text("How it is built")
                    .readingFont(16, .semibold)
                    .accessibilityAddTraits(.isHeader)
                Spacer(minLength: 0)
                // Recognition over recall: Plain language by default, explicit Leipzig/UD toggle
                Button {
                    useLeipzig.toggle()
                } label: {
                    Text(useLeipzig ? "Leipzig / UD" : "Plain labels")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundColor(ReadingColor.link)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(ReadingColor.link.opacity(0.10))
                        .cornerRadius(6)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Toggle grammatical label style")
                .accessibilityValue(useLeipzig ? "Compact Leipzig and Universal Dependencies abbreviations" : "Plain learner-friendly labels")
            }

            if !parts.isEmpty {
                FlowLayout(spacing: 8, isRightToLeft: BiDiFormatting.isRTL(parse.language)) {
                    ForEach(Array(parts.enumerated()), id: \.offset) { idx, part in
                        MorphemeSegment(
                            part: part,
                            language: parse.language,
                            selected: selectedIndex == idx,
                            useLeipzig: useLeipzig
                        ) {
                            let toggle = { selectedIndex = (selectedIndex == idx) ? nil : idx }
                            if reduceMotion { toggle() } else { withAnimation(.easeInOut(duration: 0.16), toggle) }
                        }
                    }
                }
                .environment(\.layoutDirection, .leftToRight)
            }

            // Tier 2: Inline Morpheme Inspector (bidirectional highlight + function note + feature chips)
            if let idx = selectedIndex, parts.indices.contains(idx) {
                let part = parts[idx]
                VStack(alignment: .leading, spacing: 8) {
                    HStack(spacing: 8) {
                        ScriptText(part.boundaryPrefix + part.text + part.boundarySuffix, parse.language, 18, weight: .bold)
                        Text("→").foregroundColor(ReadingColor.quiet)
                        Text(useLeipzig && !part.leipzigGloss.isEmpty ? part.leipzigGloss : part.gloss)
                            .font(.system(size: 14, weight: .semibold))
                            .foregroundColor(ReadingColor.link)
                        Spacer(minLength: 0)
                        Button { selectedIndex = nil } label: {
                            Image(systemName: "xmark.circle.fill")
                                .foregroundColor(ReadingColor.quiet)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Close morpheme inspector")
                    }

                    if !part.functionNote.isEmpty {
                        Text(part.functionNote)
                            .font(.system(size: 13))
                            .foregroundColor(ReadingColor.text)
                            .fixedSize(horizontal: false, vertical: true)
                    }

                    FlowLayout(spacing: 6) {
                        FeatureChip(category: "ROLE", value: useLeipzig ? part.role.rawValue : part.role.plainName, highlighted: true)
                        FeatureChip(category: "UPOS", value: useLeipzig ? String(describing: parse.pos).uppercased() : ReadingRules.form(parse))
                        if let dep = syntacticDeprel, !dep.isEmpty {
                            FeatureChip(category: "DEPREL", value: dep, highlighted: true)
                        }
                        if useLeipzig && !parse.unimorphTags.isEmpty {
                            FeatureChip(category: "FEATS", value: parse.unimorphTags.joined(separator: "."))
                        }
                    }
                    .environment(\.layoutDirection, .leftToRight)

                    if let roleLine = syntacticRoleLine, !roleLine.isEmpty {
                        Text(roleLine)
                            .font(.system(size: 12))
                            .foregroundColor(ReadingColor.link)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .padding(10)
                .background(ReadingColor.link.opacity(0.06))
                .overlay(
                    RoundedRectangle(cornerRadius: 8)
                        .stroke(ReadingColor.link.opacity(0.45), lineWidth: 1.5)
                )
                .cornerRadius(8)
                .textSelection(.enabled)
            } else if parts.count > 1 {
                Text("Tap any segment to inspect its grammatical role and features.")
                    .font(.system(size: 12))
                    .foregroundColor(ReadingColor.quiet)
            }
        }
        .onChange(of: parse.lemma) { _ in selectedIndex = nil }
    }
}

/// Tier 3 `MorphInspectorDrawer`:
/// Collapsible disclosure panel for full inflection paradigms (`Sarf`), etymology,
/// literary examples, classical dictionaries, alternative parses, and source/codes.
public struct MorphInspectorDrawer<Content: View>: View {
    public let title: String
    public let summary: String?
    @Binding public var isExpanded: Bool
    public let content: Content
    @State private var isHovered = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    public init(
        title: String,
        summary: String? = nil,
        isExpanded: Binding<Bool>,
        @ViewBuilder content: () -> Content
    ) {
        self.title = title
        self.summary = summary
        _isExpanded = isExpanded
        self.content = content()
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Button {
                if reduceMotion {
                    isExpanded.toggle()
                } else {
                    withAnimation(.easeInOut(duration: 0.18)) { isExpanded.toggle() }
                }
            } label: {
                HStack(spacing: 8) {
                    Image(systemName: isExpanded ? "chevron.down" : "chevron.right")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundColor(ReadingColor.link)
                    Text(title)
                        .readingFont(16, .semibold)
                        .foregroundColor(ReadingColor.text)
                    if let summary, !summary.isEmpty, !isExpanded {
                        Text("· \(summary)")
                            .font(.system(size: 13))
                            .foregroundColor(ReadingColor.quiet)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 0)
                }
                .frame(minHeight: ReadingLayout.target)
                .padding(.horizontal, 10)
                .background(isHovered ? ReadingColor.link.opacity(0.07) : Color.primary.opacity(0.04))
                .overlay(
                    RoundedRectangle(cornerRadius: 8)
                        .stroke(isHovered ? ReadingColor.link.opacity(0.45) : ReadingColor.rule, lineWidth: 1)
                )
                .cornerRadius(8)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .onHover { hovering in isHovered = hovering }
            .accessibilityValue(isExpanded ? "Expanded" : "Collapsed")

            if isExpanded {
                VStack(alignment: .leading, spacing: 18) {
                    content
                }
                .padding(.top, 4)
            }
        }
    }
}
