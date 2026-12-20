package com.poppy.ui

import com.poppy.bridge.generated.Language

/**
 * Curated public-domain literary sentences covering all 12 Poppy languages.
 * Each sentence runs live through `MorphEngine.analyzeSentence(...)`.
 */
data class LiteraryDemo(
    val language: Language,
    val code: String,
    val author: String,
    val text: String,
)

object LiteraryDemos {
    val all: List<LiteraryDemo> = listOf(
        LiteraryDemo(Language.DE, "DE", "Goethe, Faust", "Die Zeit ist kurz, die Kunst ist lang."),
        LiteraryDemo(Language.EN, "EN", "Shakespeare, Hamlet", "To be, or not to be, that is the question."),
        LiteraryDemo(Language.AR, "AR", "Al-Mutanabbi", "الخيل والليل والبيداء تعرفني والسيف والرمح والقرطاس والقلم"),
        LiteraryDemo(Language.FA, "FA", "Ferdowsi, Shahnameh", "توانا بود هر که دانا بود"),
        LiteraryDemo(Language.UR, "UR", "Mirza Ghalib", "ہزاروں خواہشیں ایسی کہ ہر خواہش پہ دم نکلے"),
        LiteraryDemo(Language.HE, "HE", "Ecclesiastes 3:1", "לכל זמן ועת לכל חפץ תחת השמים"),
        LiteraryDemo(Language.HI, "HI", "Kabir", "पोथी पढ़ि पढ़ि जग मुआ, पंडित भया न कोय।"),
        LiteraryDemo(Language.BN, "BN", "Rabindranath Tagore", "চিত্ত যেথা ভয়শূন্য, উচ্চ যেথা শির।"),
        LiteraryDemo(Language.PA, "PA", "Bulleh Shah", "ਬੁੱਲ੍ਹਿਆ ਕੀ ਜਾਣਾ ਮੈਂ ਕੌਣ।"),
        LiteraryDemo(Language.SD, "SD", "Shah Abdul Latif", "سِنڌِي اَباڻِي ٻولِي آهي."),
        LiteraryDemo(Language.TR, "TR", "Yunus Emre", "İlim ilim bilmektir, ilim kendin bilmektir."),
        LiteraryDemo(Language.AZ, "AZ", "Fuzuli", "Eşq bir dərddir ki dərmanı yenə ol dərddir."),
    )
}
