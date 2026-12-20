import PoppyBridge

/// Curated public-domain literary sentences covering all 12 Poppy languages.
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
        LiteraryDemo(language: .he, code: "HE", author: "Ecclesiastes 3:1", text: "לכל זמן ועת לכל חפץ תחת השמים"),
        LiteraryDemo(language: .hi, code: "HI", author: "Kabir", text: "पोथी पढ़ि पढ़ि जग मुआ, पंडित भया न कोय।"),
        LiteraryDemo(language: .bn, code: "BN", author: "Rabindranath Tagore", text: "চিত্ত যেথা ভয়শূন্য, উচ্চ যেথা শির।"),
        LiteraryDemo(language: .pa, code: "PA", author: "Bulleh Shah", text: "ਬੁੱਲ੍ਹਿਆ ਕੀ ਜਾਣਾ ਮੈਂ ਕੌਣ।"),
        LiteraryDemo(language: .sd, code: "SD", author: "Shah Abdul Latif", text: "سِنڌِي اَباڻِي ٻولِي آهي."),
        LiteraryDemo(language: .tr, code: "TR", author: "Yunus Emre", text: "İlim ilim bilmektir, ilim kendin bilmektir."),
        LiteraryDemo(language: .az, code: "AZ", author: "Fuzuli", text: "Eşq bir dərddir ki dərmanı yenə ol dərddir."),
    ]
}
