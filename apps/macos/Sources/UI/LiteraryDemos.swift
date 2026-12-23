import PoppyBridge

/// Curated public-domain literary sentences covering all five Poppy languages.
public struct LiteraryDemo: Identifiable {
    public let id: String
    public let language: Language
    public let code: String
    public let author: String
    public let text: String

    public init(language: Language, code: String, author: String, text: String) {
        self.id = code
        self.language = language
        self.code = code
        self.author = author
        self.text = text
    }
}

public enum LiteraryDemos {
    public static let all: [LiteraryDemo] = [
        LiteraryDemo(language: .de, code: "DE", author: "Goethe, Faust", text: "Die Zeit ist kurz, die Kunst ist lang."),
        LiteraryDemo(language: .en, code: "EN", author: "Shakespeare, Hamlet", text: "To be, or not to be, that is the question."),
        LiteraryDemo(language: .ar, code: "AR", author: "Al-Mutanabbi", text: "الخيل والليل والبيداء تعرفني والسيف والرمح والقرطاس والقلم"),
        LiteraryDemo(language: .fa, code: "FA", author: "Ferdowsi, Shahnameh", text: "توانا بود هر که دانا بود"),
        LiteraryDemo(language: .ur, code: "UR", author: "Mirza Ghalib", text: "ہزاروں خواہشیں ایسی کہ ہر خواہش پہ دم نکلے"),
    ]
}
