package com.poppy.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.poppy.bridge.generated.Language

/**
 * How to use Poppy. The examples are fixed pictures drawn with the reading view's
 * own components, so the guide always looks like the real thing.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun QuickGuideContent(modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    Column(modifier, verticalArrangement = Arrangement.spacedBy(32.dp)) {
        Topic("Look something up") {
            Step(1, "In any app, select a word or a sentence.")
            Step(2, "Tap Poppy in the menu that appears. If you don’t see it, tap ⋮.")
            Step(3, "Swipe the popup up to open the app, or down to close it.")
        }

        Topic("See how a sentence fits together") {
            Example {
                FlowRow {
                    SentenceWord("Der", Language.DE, 23f, selected = false, link = WordLink.DEPENDENT)
                    SentenceWord("Autor", Language.DE, 23f, selected = true, link = null)
                    SentenceWord("schreibt", Language.DE, 23f, selected = false, link = WordLink.HEAD)
                }
                Text("Subject of ${BiDiFormatting.isolate("schreibt")}", Modifier.padding(6.dp), color = colors.primary)
            }
            Meaning("Highlighted", "the word you are reading about. Tap another word to switch.")
            Meaning("Solid line", "the word it belongs to.")
            Meaning("Dotted line", "words that belong to it.")
            Text("The Sentence tab shows the whole sentence with curves for these links, and colours for the subject, verb and object. It works for German, English, Persian and the Quran. Some links are wrong, so check them. Those marked ? are the least certain.")
        }

        Topic("See how a word is built") {
            Example {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    PartCell(WordPart("Arbeit", "work", WordPart.Kind.CORE), Language.DE)
                    PartCell(WordPart("-s-", "Fugenlaut", WordPart.Kind.LINK), Language.DE)
                    PartCell(WordPart("vertrag", "contract", WordPart.Kind.CORE), Language.DE)
                }
            }
            Meaning("Red line", "carries the meaning.")
            Meaning("Blue line", "is attached to it, like “and” or “their” below.")
            Meaning("Grey line", "only joins two parts.")
            Example {
                InDirectionOf(Language.AR) {
                    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        PartCell(WordPart("و", "and", WordPart.Kind.AFFIX), Language.AR)
                        PartCell(WordPart("كتاب", "book", WordPart.Kind.CORE), Language.AR)
                        PartCell(WordPart("هم", "their", WordPart.Kind.AFFIX), Language.AR)
                    }
                }
                FlowRow(
                    Modifier.padding(top = 12.dp),
                    horizontalArrangement = Arrangement.spacedBy(24.dp),
                ) {
                    Labelled("Root", "ك-ت-ب", Language.AR)
                    Labelled("Pattern", "فِعَال", Language.AR)
                }
            }
            Text("Arabic words usually come from a root, here “writing”, set into a pattern of vowels. “Traditional grammar” names its form as Arabic grammars do and lists the forms made from the same verb. “Classical dictionaries” under a word shows what medieval scholars wrote about its root.")
        }

        Topic("If the meaning doesn’t fit") {
            Text(
                withScript(
                    "One spelling can be several words. ",
                    "كتب",
                    Language.AR,
                    " is “books” or “he wrote”. Look under “It could also be” and tap the one that fits.",
                ),
            )
        }

        Topic("Before you cite it") {
            Text("Tap “Source and codes” under a word. It says where the reading comes from:")
            Meaning("Listed", "a dictionary has this form.")
            Meaning("Built by rule", "Poppy formed it from a word in a dictionary.")
            Meaning("Guess", "check it elsewhere first.")
        }
    }
}

@Composable
private fun Topic(title: String, content: @Composable () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(
            title,
            style = MaterialTheme.typography.titleLarge,
            modifier = Modifier.semantics { heading() },
        )
        content()
    }
}

@Composable
private fun Step(number: Int, text: String) {
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(
            "$number",
            Modifier.widthIn(min = 16.dp),
            color = MaterialTheme.colorScheme.primary,
            fontWeight = FontWeight.Bold,
        )
        Text(text)
    }
}

@Composable
private fun Example(content: @Composable () -> Unit) {
    Box(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(MaterialTheme.colorScheme.surfaceVariant)
            .padding(14.dp),
    ) {
        Column { content() }
    }
}

/** What a sign stands for, on its own line so it can be found at a glance. */
@Composable
private fun Meaning(sign: String, meaning: String) {
    Column {
        Text(sign, fontWeight = FontWeight.SemiBold)
        Text(
            meaning.replaceFirstChar(Char::uppercase),
            fontSize = 16.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
