import PoppyBridge
import SwiftUI

/// How to use Poppy. The examples are fixed pictures drawn with the reading
/// view's own components, so the guide always looks like the real thing. Same
/// text as Android's `QuickGuideScreen.kt`; `steps` differ per platform.
public struct ReadingGuide: View {
    private let steps: [String]
    private let otherReadings: String

    public init(steps: [String], otherReadings: String = "Tap the one that fits.") {
        self.steps = steps
        self.otherReadings = otherReadings
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 30) {
            topic("Look something up") {
                ForEach(Array(steps.enumerated()), id: \.offset) { index, step in
                    HStack(alignment: .firstTextBaseline, spacing: 12) {
                        Text("\(index + 1)").readingFont(16, .bold).foregroundColor(ReadingColor.link)
                        Text(step)
                    }
                }
            }
            topic("See how a sentence fits together") {
                example {
                    HStack(spacing: 0) {
                        SentenceWord(text: "Der", language: .de, size: 23, link: .dependent)
                        SentenceWord(text: "Autor", language: .de, size: 23, selected: true)
                        SentenceWord(text: "schreibt", language: .de, size: 23, link: .head)
                    }
                    Text("Subject of \(BiDiFormatting.isolate("schreibt"))")
                        .foregroundColor(ReadingColor.link)
                        .padding(6)
                }
                meaning("Highlighted", "The word you are reading about. Choose another word to switch.")
                meaning("Solid line", "The word it belongs to.")
                meaning("Dotted line", "Words that belong to it.")
                Text("The Sentence tab shows the whole sentence with curves for these links, and colours for the subject, verb and object. It works for German, English, Persian and the Quran. Some links are wrong, so check them. Those marked ? are the least certain.")
            }
            topic("See how a word is built") {
                example {
                    HStack(alignment: .top, spacing: 6) {
                        PartCell(part: WordPart(text: "Arbeit", gloss: "work", kind: .core), language: .de)
                        PartCell(part: WordPart(text: "-s-", gloss: "Fugenlaut", kind: .link), language: .de)
                        PartCell(part: WordPart(text: "vertrag", gloss: "contract", kind: .core), language: .de)
                    }
                }
                meaning("Red line", "Carries the meaning.")
                meaning("Blue line", "Is attached to it, like “and” or “their” below.")
                meaning("Grey line", "Only joins two parts.")
                example {
                    HStack(alignment: .top, spacing: 6) {
                        PartCell(part: WordPart(text: "و", gloss: "and", kind: .affix), language: .ar)
                        PartCell(part: WordPart(text: "كتاب", gloss: "book", kind: .core), language: .ar)
                        PartCell(part: WordPart(text: "هم", gloss: "their", kind: .affix), language: .ar)
                        Spacer(minLength: 0)
                    }
                    .environment(\.layoutDirection, .rightToLeft)
                    HStack(spacing: 24) {
                        LabelledForm(label: "Root", value: "ك-ت-ب", language: .ar)
                        LabelledForm(label: "Pattern", value: "فِعَال", language: .ar)
                    }
                    .padding(.top, 10)
                }
                Text("Arabic words usually come from a root, here “writing”, set into a pattern of vowels. “Traditional grammar” names its form as Arabic grammars do and lists the forms made from the same verb. “Classical dictionaries” under a word shows what medieval scholars wrote about its root.")
            }
            topic("If the meaning doesn’t fit") {
                Text("One spelling can be several words. ") + .script("كتب", .ar)
                    + Text(" is “books” or “he wrote”. Look under “It could also be”. \(otherReadings)")
            }
            topic("Before you cite it") {
                Text("Open “Source and codes” under a word. It says where the reading comes from:")
                meaning("Listed", "A dictionary has this form.")
                meaning("Built by rule", "Poppy formed it from a word in a dictionary.")
                meaning("Guess", "Check it elsewhere first.")
            }
        }
        .readingFont()
        .foregroundColor(ReadingColor.text)
        .fixedSize(horizontal: false, vertical: true)
        .padding(ReadingLayout.margin)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func topic<Content: View>(_ title: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(title).readingFont(22).accessibilityAddTraits(.isHeader)
            content()
        }
    }

    private func example<Content: View>(@ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 0) { content() }
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(ReadingColor.panel, in: RoundedRectangle(cornerRadius: 12))
    }

    /// What a sign stands for, on its own line so it can be found at a glance.
    private func meaning(_ sign: String, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(sign).readingFont(16, .semibold)
            Text(text).foregroundColor(ReadingColor.quiet)
        }
    }
}
