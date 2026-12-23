package com.poppy.ui

import com.poppy.bridge.generated.Language

/**
 * Curated public-domain literary sentences covering all five Poppy languages.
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
    )
}
