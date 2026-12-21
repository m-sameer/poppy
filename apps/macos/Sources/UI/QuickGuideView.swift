import PoppyBridge
import SwiftUI

/// Beginner-friendly guide explaining how to use Poppy and read morphological breakdowns
/// without needing prior linguistics training.
public struct QuickGuideView: View {
    public let hotkeyDisplay: String

    public init(hotkeyDisplay: String = "⌘⇧D") {
        self.hotkeyDisplay = hotkeyDisplay
    }

    public var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                VStack(alignment: .leading, spacing: 4) {
                    Text("Welcome to Poppy")
                        .font(.title2.bold())
                    Text("A quick, jargon-free guide to reading offline word breakdowns.")
                        .font(.callout)
                        .foregroundColor(.secondary)
                }

                GroupBox("1. How to Use Poppy") {
                    VStack(alignment: .leading, spacing: 8) {
                        stepRow("1", "Highlight any word in Safari, Preview, Notes, or any other app.")
                        stepRow("2", "Press \(hotkeyDisplay) to open Poppy's floating breakdown.")
                        stepRow("3", "Click the pin icon to keep the popup open, or press Esc to dismiss it.")
                        stepRow("4", "With the popup focused, use ← / → to cycle ranked parses, or ⌘1–⌘9 to jump straight to one.")
                    }
                    .padding(6)
                }

                GroupBox("2. Reading the Color-Coded Word Pieces") {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("Long words are built like LEGO bricks. Poppy splits a word into its meaningful pieces (morphemes) and color-codes what each piece does:")
                            .font(.callout)
                            .foregroundColor(.secondary)
                            .fixedSize(horizontal: false, vertical: true)

                        legendRow(
                            sample: "un- / و",
                            tint: Color.blue,
                            title: "Prefix / Attached Starter",
                            detail: "Added to the front of a word to shift meaning or join clauses (e.g., un- \"not\", Arabic \(BiDiFormatting.isolate("و")) \"and\")."
                        )
                        legendRow(
                            sample: "Arbeit",
                            tint: Color.primary,
                            title: "Stem (Core Word)",
                            detail: "The main dictionary piece carrying the core meaning (e.g., \(BiDiFormatting.isolate("Arbeit")) \"work\", \(BiDiFormatting.isolate("کتاب")) \"book\")."
                        )
                        legendRow(
                            sample: "-s-",
                            tint: Color.gray,
                            title: "Linking Glue",
                            detail: "A small connector letter joining compound words (like German \(BiDiFormatting.isolate("-s-")) in Arbeitsvertrag)."
                        )
                        legendRow(
                            sample: "√ ك-ت-ب",
                            tint: Color.orange,
                            title: "Root (Semitic: Arabic & Hebrew)",
                            detail: "A 3-letter core idea woven through Arabic and Hebrew words (e.g., \(BiDiFormatting.isolate("ك-ت-ب")) / \(BiDiFormatting.isolate("כ-ת-ב")) relates to writing)."
                        )
                        legendRow(
                            sample: "فِعَال",
                            tint: Color.purple,
                            title: "Pattern / Template (Semitic)",
                            detail: "The vowel mold or binyan combined with a Root to form a specific word—shown stacked right below the Root."
                        )
                        legendRow(
                            sample: "-ly / -ler / ها",
                            tint: Color.teal,
                            title: "Suffix / Ending",
                            detail: "Added to the end for plural, tense, case, postpositions, or classifiers: e.g., -ly, Turkic agglutination (Turkish/Azerbaijani \(BiDiFormatting.isolate("-ler")), \(BiDiFormatting.isolate("-imiz"))), Indic case endings and classifiers (Hindi \(BiDiFormatting.isolate("-ों")), Bengali \(BiDiFormatting.isolate("-গুলো")), Punjabi \(BiDiFormatting.isolate("-ਾਂ"))), Persian \(BiDiFormatting.isolate("ها")), and Arabic \(BiDiFormatting.isolate("هم"))."
                        )
                    }
                    .padding(6)
                }

                GroupBox("3. Plain-English Glossary") {
                    VStack(alignment: .leading, spacing: 10) {
                        glossaryRow(
                            term: "Base Word (Lemma)",
                            detail: "The dictionary form you would look up—e.g., \"went\" maps to \"go\", and German \"aufgemacht\" maps to \"aufmachen\"."
                        )
                        Divider()
                        glossaryRow(
                            term: "Ranked Parses (#1, #2, …)",
                            detail: "Some words have more than one valid reading—especially unvocalized Arabic like \(BiDiFormatting.isolate("كتب")) (\"books\" or \"he wrote\"). Click #1, #2, etc. to compare them."
                        )
                        Divider()
                        glossaryRow(
                            term: "Grammar Tags (UniMorph)",
                            detail: "Short labels summarizing grammar: N (Noun), V (Verb), SG/PL (Singular/Plural), PST/PRS (Past/Present). You can hide these in Settings for a simpler view."
                        )
                        Divider()
                        glossaryRow(
                            term: "Reading Direction",
                            detail: "German, English, Turkish, Azerbaijani, Hindi, and Bengali flow left-to-right; Arabic, Persian, Urdu, Hebrew, and Sindhi flow right-to-left. Punjabi switches automatically: Gurmukhi flows left-to-right and Shahmukhi flows right-to-left."
                        )
                    }
                    .padding(6)
                }
            }
            .padding(18)
        }
        .frame(width: 480, height: 540)
    }

    @ViewBuilder
    private func stepRow(_ number: String, _ text: String) -> some View {
        HStack(alignment: .top, spacing: 8) {
            Text(number)
                .font(.system(size: 11, weight: .bold, design: .rounded))
                .foregroundColor(.accentColor)
                .frame(width: 20, height: 20)
                .background(Circle().fill(Color.accentColor.opacity(0.15)))
            Text(text)
                .font(.callout)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    @ViewBuilder
    private func legendRow(sample: String, tint: Color, title: String, detail: String) -> some View {
        HStack(alignment: .top, spacing: 10) {
            Text(BiDiFormatting.isolate(sample))
                .font(.system(size: 12, weight: .semibold))
                .foregroundColor(tint == .primary ? .primary : tint)
                .padding(.horizontal, 8)
                .padding(.vertical, 4)
                .background(
                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .fill(tint.opacity(0.14))
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .stroke(tint.opacity(0.45), lineWidth: 1)
                )
                .frame(width: 78)

            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(.subheadline.weight(.semibold))
                Text(detail)
                    .font(.caption)
                    .foregroundColor(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    @ViewBuilder
    private func glossaryRow(term: String, detail: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(term)
                .font(.subheadline.weight(.semibold))
            Text(detail)
                .font(.caption)
                .foregroundColor(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}
