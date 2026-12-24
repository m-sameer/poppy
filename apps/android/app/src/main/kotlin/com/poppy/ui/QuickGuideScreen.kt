package com.poppy.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

/** How to use Poppy and how to read what it shows. */
@Composable
fun QuickGuideContent(modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    Column(modifier, verticalArrangement = Arrangement.spacedBy(28.dp)) {
        Topic("Look something up") {
            Text("Select a word or a sentence in any app and tap Poppy. You may need to tap ⋮ first.")
            Text("Swipe the popup up to continue in the app. Swipe it down to close it.")
            Text("Select a whole sentence to see how its words belong together.")
        }
        Topic("Read the sentence") {
            Text("Tap a word to read about it. The line under the sentence says what the word does.")
            Mark(colors.primary, "A solid line marks the word it belongs to. Dotted lines mark the words that belong to it.")
            Text("The Sentence tab puts every word under the one it belongs to. These links are automatic and can be wrong. For now they exist for German only.")
        }
        Topic("Read the parts of a word") {
            Mark(colors.tertiary, "The part that carries the meaning.")
            Mark(colors.primary, "Something added before or after it, such as “un-”, “the” or “his”.")
            Mark(colors.outline, "A sound that only joins two parts, such as the s in ${BiDiFormatting.isolate("Arbeitsvertrag")}.")
            Text("Most Arabic words are built from a root and a pattern. The root ${BiDiFormatting.isolate("ك‑ت‑ب")} is about writing. With the pattern ${BiDiFormatting.isolate("فِعَال")} it gives ${BiDiFormatting.isolate("كِتَاب")}, “book”.")
        }
        Topic("How sure is it?") {
            Text("Open Source under any word. “Listed” means a dictionary has it. “Built by rule” means Poppy formed it from a listed word. “Guess” means check it before you rely on it.")
            Text("One spelling can be several words. Poppy shows the likeliest first and the rest under “It could also be”.")
        }
    }
}

@Composable
private fun Topic(title: String, content: @Composable () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(
            title,
            style = MaterialTheme.typography.titleLarge,
            modifier = Modifier.semantics { heading() },
        )
        content()
    }
}

@Composable
private fun Mark(color: Color, text: String) {
    Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        Box(
            Modifier
                .padding(top = 11.dp)
                .width(32.dp)
                .height(3.dp)
                .background(color),
        )
        Text(text)
    }
}
