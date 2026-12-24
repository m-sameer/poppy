import SwiftUI

/// How to use Poppy and how to read what it shows. `lookUp` holds the steps
/// that differ between the Mac and the phone.
public struct ReadingGuide: View {
    private let lookUp: [String]

    public init(lookUp: [String]) {
        self.lookUp = lookUp
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 26) {
            topic("Look something up") {
                ForEach(lookUp, id: \.self) { Text($0) }
                Text("Select a whole sentence to see how its words belong together.")
            }
            topic("Read the sentence") {
                Text("Choose a word to read about it. The line under the sentence says what the word does.")
                mark(ReadingColor.link, "A solid line marks the word it belongs to. Dotted lines mark the words that belong to it.")
                Text("The Sentence tab puts every word under the one it belongs to. These links are automatic and can be wrong. For now they exist for German only.")
            }
            topic("Read the parts of a word") {
                mark(ReadingColor.current, "The part that carries the meaning.")
                mark(ReadingColor.link, "Something added before or after it, such as “un-”, “the” or “his”.")
                mark(ReadingColor.outline, "A sound that only joins two parts, such as the s in \(BiDiFormatting.isolate("Arbeitsvertrag")).")
                Text("Most Arabic words are built from a root and a pattern. The root \(BiDiFormatting.isolate("ك‑ت‑ب")) is about writing. With the pattern \(BiDiFormatting.isolate("فِعَال")) it gives \(BiDiFormatting.isolate("كِتَاب")), “book”.")
            }
            topic("How sure is it?") {
                Text("Open Source under any word. “Listed” means a dictionary has it. “Built by rule” means Poppy formed it from a listed word. “Guess” means check it before you rely on it.")
                Text("One spelling can be several words. Poppy shows the likeliest first and the rest under “It could also be”.")
            }
        }
        .readingFont()
        .foregroundColor(ReadingColor.text)
        .fixedSize(horizontal: false, vertical: true)
        .padding(ReadingLayout.margin)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func topic<Content: View>(_ title: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(title).readingFont(22).accessibilityAddTraits(.isHeader)
            content()
        }
    }

    private func mark(_ color: Color, _ text: String) -> some View {
        HStack(alignment: .top, spacing: 14) {
            Rectangle().fill(color).frame(width: 32, height: 3).padding(.top, 9)
            Text(text)
        }
    }
}
