# Floating popup on Android Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the bottom-sheet popup behind Android's "Poppy" text-selection action with a floating popup: no scrim, three sizes (pill, card, tall), docked at the top or bottom edge, grown and shrunk by dragging, never turning into the app.

**Architecture:** The size and dock rules are pure Kotlin (`com.poppy.popup`), tested on the JVM. A `FloatingPopup` composable draws those rules inside today's full-screen transparent `ProcessTextActivity` window and takes its content as slots, so it is tested on the device with fake content. `ProcessTextActivity` wires it to `ReadingSession`, `PoppyPreferences` and the Open in Poppy hand-over.

**Tech Stack:** Kotlin 2.0.21, Jetpack Compose (BOM 2024.10.01, material3 1.3.1; gestures with `draggable` and `Animatable`, not `BottomSheetScaffold`), JUnit 4, `androidx.compose.ui:ui-test-junit4` (new, instrumented only).

**Spec:** `docs/superpowers/specs/2027-01-02-android-floating-popup-design.md`

## Global Constraints

- `PROCESS_TEXT` stays zero-permission: no new `<uses-permission>` in `AndroidManifest.xml`.
- No scrim and no full-screen colour behind the popup; `Theme.Poppy.Translucent` unchanged.
- Margins 12 dp left and right; 8 dp from `WindowInsets.safeDrawing` at the docked edge.
- Pill 60 dp tall, fully round, max width screen − 24 dp. Card: its content, at most 45 % of the screen height. Tall: screen − insets − 96 dp.
- Corners 22 dp; shadow `MaterialTheme` level-3 tonal elevation (6 dp).
- Handle on the edge away from the dock; 48 dp touch target.
- First use: bottom dock, card size. After that, the last dock and size from `PoppyPreferences`.
- Selecting another word (`ReadingSession.selectToken`) keeps size and dock.
- The app opens only from Open in Poppy (tall size). App fades in over 150 ms; no fade when `Settings.Global.ANIMATOR_DURATION_SCALE` is 0.
- With `ANIMATOR_DURATION_SCALE` 0, size changes snap instead of animating.
- Every headword, meaning and word part in the pill and card: `BiDiFormatting.isolate(...)` and the pack language's direction (`AGENTS.md §6.2`).
- Commits follow Conventional Commits; no AI attribution lines (maintainer's standing rule).

**Call made while planning (confirm with the maintainer):** the spec's "dragging the handle past the middle moves it to the other edge" collides with "dragging away from the dock grows it" (a tall popup's handle is already past the middle). This plan moves the popup with **long-press the handle, then drag**; released past the middle it docks at the other edge, keeping its size. TalkBack gets "Move to top" / "Move to bottom".

## Review Focus

1. **Popup opens while the lookup is still loading, or it failed.** The pill must show the selected text with "Looking it up…", or the error title — never an empty pill. Test in Task 3.
2. **Rotation or dark-mode switch while the popup is open.** Size and dock survive activity recreation. Test in Task 5.
3. **A very long meaning or a long Arabic phrase in the pill.** One line, ellipsis, pill stays 60 dp and within screen − 24 dp. Test in Task 5.
4. **Landscape or split-screen, where 45 % of the screen or the tall height is smaller than the pill.** Heights stay ordered pill ≤ card ≤ tall and never negative. Test in Task 1.
5. **A stored dock or size value the app does not know** (downgrade, corrupted prefs). Falls back to bottom/card, no crash. Test in Task 2.

---

## File Structure

| File                                                                                  | Responsibility                                                                                                                                   |
| ------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| Create `apps/android/app/src/main/kotlin/com/poppy/popup/PopupLayout.kt`              | `PopupDock`, `PopupSize`, `PopupLayout`, `PopupHeights`, `popupHeights`, `settle`, `dockAfterMove`, `grown`, `shrunk` — pure, no Android imports |
| Create `apps/android/app/src/test/kotlin/com/poppy/popup/PopupLayoutTest.kt`          | JVM tests for the above                                                                                                                          |
| Modify `apps/android/app/src/main/kotlin/com/poppy/settings/PoppyPreferences.kt`      | `loadPopupLayout()`, `savePopupLayout()`, encode/decode helpers                                                                                  |
| Modify `apps/android/app/src/test/kotlin/com/poppy/PoppySettingsTest.kt`              | Tests for the helpers                                                                                                                            |
| Modify `apps/android/app/src/main/kotlin/com/poppy/ui/ReadingState.kt`                | `PillLine`, `pillLine(state)`                                                                                                                    |
| Modify `apps/android/app/src/test/kotlin/com/poppy/ui/ReadingStateTest.kt`            | Tests for `pillLine`                                                                                                                             |
| Modify `apps/android/app/src/main/kotlin/com/poppy/ui/ReadingView.kt`                 | Extract `WordOverview`; add `PopupCard`                                                                                                          |
| Modify `apps/android/app/src/main/kotlin/com/poppy/ui/PoppyShell.kt`                  | `inPopup` parameter: no handle row, no navigation bar                                                                                            |
| Create `apps/android/app/src/main/kotlin/com/poppy/popup/FloatingPopup.kt`            | The floating panel: placement, gestures, animation, accessibility                                                                                |
| Create `apps/android/app/src/main/kotlin/com/poppy/popup/PillContent.kt`              | The pill's one-line row                                                                                                                          |
| Create `apps/android/app/src/androidTest/kotlin/com/poppy/popup/FloatingPopupTest.kt` | Instrumented Compose tests                                                                                                                       |
| Modify `apps/android/app/build.gradle.kts`                                            | `testInstrumentationRunner`, ui-test deps                                                                                                        |
| Modify `apps/android/app/src/main/kotlin/com/poppy/ProcessTextActivity.kt`            | Replace `PopupSheet` with `FloatingPopup`; hand-over with fade                                                                                   |
| Create `apps/android/app/src/main/res/anim/poppy_fade_in.xml`                         | 150 ms alpha 0 → 1                                                                                                                               |
| Modify `SPEC.md` §8.2                                                                 | The floating popup, the Android 15+ touch finding, the opt-in overlay as future work                                                             |

---

### Task 1: Size and dock rules

**Files:**

- Create: `apps/android/app/src/main/kotlin/com/poppy/popup/PopupLayout.kt`
- Test: `apps/android/app/src/test/kotlin/com/poppy/popup/PopupLayoutTest.kt`

**Interfaces:**

- Produces:
  - `enum class PopupDock { TOP, BOTTOM }` with `val other: PopupDock`
  - `enum class PopupSize { PILL, CARD, TALL }`
  - `data class PopupLayout(val dock: PopupDock = PopupDock.BOTTOM, val size: PopupSize = PopupSize.CARD)`
  - `fun PopupLayout.grown(): PopupLayout` (TALL stays TALL)
  - `fun PopupLayout.shrunk(): PopupLayout?` (null = close, from PILL)
  - `data class PopupHeights(val pill: Float, val card: Float, val tall: Float)` with `operator fun get(size: PopupSize): Float`
  - `fun popupHeights(screen: Float, insetTop: Float, insetBottom: Float, pill: Float, tallGap: Float, cardContent: Float, cardShare: Float = 0.45f): PopupHeights` — all px
  - `fun settle(heights: PopupHeights, from: PopupSize, draggedHeight: Float, velocityAway: Float, flingThreshold: Float): PopupSize?` — null = close
  - `fun dockAfterMove(dock: PopupDock, centreY: Float, screen: Float): PopupDock`
  - `fun closesSideways(dragX: Float, velocityX: Float, pillWidth: Float, flingThreshold: Float): Boolean`

- [ ] **Step 1: Write the failing tests** in `PopupLayoutTest`:

```kotlin
private val h = PopupHeights(pill = 60f, card = 300f, tall = 900f)

@Test fun growsOneSizeAndStopsAtTall() {
    assertEquals(PopupSize.CARD, PopupLayout(size = PopupSize.PILL).grown().size)
    assertEquals(PopupSize.TALL, PopupLayout(size = PopupSize.TALL).grown().size)
}
@Test fun shrinkingPastThePillCloses() {
    assertEquals(PopupSize.PILL, PopupLayout(size = PopupSize.CARD).shrunk()?.size)
    assertNull(PopupLayout(size = PopupSize.PILL).shrunk())
}
@Test fun growingKeepsTheDock() =
    assertEquals(PopupDock.TOP, PopupLayout(PopupDock.TOP, PopupSize.PILL).grown().dock)
@Test fun defaultIsBottomCard() = assertEquals(PopupLayout(PopupDock.BOTTOM, PopupSize.CARD), PopupLayout())
@Test fun slowReleaseSettlesAtNearestSize() {
    assertEquals(PopupSize.CARD, settle(h, PopupSize.PILL, 250f, 0f, 125f))
    assertEquals(PopupSize.TALL, settle(h, PopupSize.CARD, 700f, 0f, 125f))
    assertEquals(PopupSize.PILL, settle(h, PopupSize.CARD, 100f, 0f, 125f))
}
@Test fun flingMovesExactlyOneSize() {
    assertEquals(PopupSize.CARD, settle(h, PopupSize.PILL, 70f, 2000f, 125f))   // not TALL
    assertEquals(PopupSize.CARD, settle(h, PopupSize.TALL, 880f, -2000f, 125f))
    assertEquals(PopupSize.PILL, settle(h, PopupSize.CARD, 280f, -2000f, 125f))
}
@Test fun dragBelowHalfThePillCloses() {
    assertNull(settle(h, PopupSize.PILL, 29f, 0f, 125f))
    assertNull(settle(h, PopupSize.PILL, 55f, -2000f, 125f))
    assertEquals(PopupSize.PILL, settle(h, PopupSize.PILL, 31f, 0f, 125f))
}
@Test fun moveSwitchesEdgeOnlyPastTheMiddle() {
    assertEquals(PopupDock.TOP, dockAfterMove(PopupDock.BOTTOM, 499f, 1000f))
    assertEquals(PopupDock.BOTTOM, dockAfterMove(PopupDock.BOTTOM, 501f, 1000f))
    assertEquals(PopupDock.BOTTOM, dockAfterMove(PopupDock.TOP, 501f, 1000f))
}
@Test fun cardIsItsContentCappedAt45PercentOfTheScreen() {
    assertEquals(200f, popupHeights(2000f, 100f, 50f, 60f, 96f, cardContent = 200f).card)
    assertEquals(900f, popupHeights(2000f, 100f, 50f, 60f, 96f, cardContent = 1500f).card)
    assertEquals(2000f - 150f - 96f, popupHeights(2000f, 100f, 50f, 60f, 96f, 200f).tall)
}
@Test fun heightsStayOrderedOnShortScreens() {          // Review Focus 4
    val s = popupHeights(screen = 120f, insetTop = 40f, insetBottom = 40f, pill = 60f, tallGap = 96f, cardContent = 500f)
    assertTrue(s.pill <= s.card && s.card <= s.tall && s.pill > 0f)
}
@Test fun sidewaysSwipeClosesEitherWay() {
    assertTrue(closesSideways(-130f, 0f, 300f, 125f))
    assertTrue(closesSideways(130f, 0f, 300f, 125f))
    assertTrue(closesSideways(20f, 2000f, 300f, 125f))
    assertFalse(closesSideways(60f, 0f, 300f, 125f))
}
```

- [ ] **Step 2: Run to see them fail**

Run: `cd apps/android && ./gradlew testDebugUnitTest --tests 'com.poppy.popup.PopupLayoutTest'`
Expected: FAIL, unresolved `PopupLayout`.

- [ ] **Step 3: Implement `PopupLayout.kt`**

Rules the tests pin and the signatures leave open:

- `settle`: if `draggedHeight < heights.pill / 2` → null. Else if `velocityAway > flingThreshold` → one size larger than `from`; if `< -flingThreshold` → one size smaller than `from`, or null from PILL. Otherwise the size whose height is nearest `draggedHeight`.
- `popupHeights`: `tall = max(screen − insetTop − insetBottom − tallGap, pill)`; `card = cardContent.coerceIn(pill, min(screen * cardShare, tall).coerceAtLeast(pill))`.
- `dockAfterMove`: TOP if `centreY < screen / 2`, else BOTTOM (the current dock does not matter once moved).
- `closesSideways`: `|dragX| > 0.4 · pillWidth` or `|velocityX| > flingThreshold`.

- [ ] **Step 4: Run to see them pass** (same command). Expected: PASS, 10 tests.

- [ ] **Step 5: Commit**

```bash
git add apps/android/app/src/main/kotlin/com/poppy/popup/PopupLayout.kt apps/android/app/src/test/kotlin/com/poppy/popup/PopupLayoutTest.kt
git commit -m "feat(android): size and dock rules for the floating popup"
```

---

### Task 2: Remember the last dock and size

**Files:**

- Modify: `apps/android/app/src/main/kotlin/com/poppy/settings/PoppyPreferences.kt`
- Test: `apps/android/app/src/test/kotlin/com/poppy/PoppySettingsTest.kt`

**Interfaces:**

- Consumes: `PopupLayout`, `PopupDock`, `PopupSize` (Task 1)
- Produces:
  - `fun PoppyPreferences.loadPopupLayout(): PopupLayout`
  - `fun PoppyPreferences.savePopupLayout(layout: PopupLayout)`
  - companion `internal fun encodePopupLayout(layout: PopupLayout): Pair<String, String>` and `internal fun decodePopupLayout(dock: String?, size: String?): PopupLayout`
  - keys `popup_dock`, `popup_size`; values `"top"|"bottom"`, `"pill"|"card"|"tall"`

Kept out of `PoppySettings` on purpose: it is popup state, written on every close, and the Settings screen does not show it.

- [ ] **Step 1: Write the failing tests**

```kotlin
@Test fun popupLayoutRoundTrips() {
    for (dock in PopupDock.entries) for (size in PopupSize.entries) {
        val (d, s) = PoppyPreferences.encodePopupLayout(PopupLayout(dock, size))
        assertEquals(PopupLayout(dock, size), PoppyPreferences.decodePopupLayout(d, s))
    }
}
@Test fun unknownPopupValuesFallBackToBottomCard() {    // Review Focus 5
    assertEquals(PopupLayout(), PoppyPreferences.decodePopupLayout(null, null))
    assertEquals(PopupLayout(PopupDock.TOP, PopupSize.CARD), PoppyPreferences.decodePopupLayout("top", "huge"))
    assertEquals(PopupLayout(PopupDock.BOTTOM, PopupSize.TALL), PoppyPreferences.decodePopupLayout("side", "tall"))
}
```

- [ ] **Step 2: Run to see them fail**

Run: `cd apps/android && ./gradlew testDebugUnitTest --tests 'com.poppy.PoppySettingsTest'`
Expected: FAIL, unresolved `encodePopupLayout`.

- [ ] **Step 3: Implement** the four functions; `save` uses `prefs.edit()...apply()` like `save(settings)`.

- [ ] **Step 4: Run to see them pass** (same command). Expected: PASS.

- [ ] **Step 5: Commit** — `feat(android): remember the popup's dock and size`

---

### Task 3: The pill's line

**Files:**

- Modify: `apps/android/app/src/main/kotlin/com/poppy/ui/ReadingState.kt`
- Test: `apps/android/app/src/test/kotlin/com/poppy/ui/ReadingStateTest.kt`

**Interfaces:**

- Produces: `data class PillLine(val headword: String, val meaning: String, val language: Language?)` and `fun pillLine(state: ReadingState): PillLine?`
  - `headword` and `meaning` are already FSI…PDI wrapped; `language` null when unknown.

- [ ] **Step 1: Write the failing tests** (build `Loaded` the way the existing tests in `ReadingStateTest` build their fixtures):

```kotlin
@Test fun pillShowsHeadwordAndMeaningOfTheSelectedParse() {
    val line = pillLine(loadedWith(vocalized = "كِتَابٌ", lemma = "كتاب", gloss = "book", language = Language.AR))!!
    assertEquals(BiDiFormatting.isolate("كِتَابٌ"), line.headword)
    assertEquals(BiDiFormatting.isolate("book"), line.meaning)
    assertEquals(Language.AR, line.language)
}
@Test fun pillFollowsTheSelectedToken() { /* selectToken(1) on a two-token fixture → headword of token 1 */ }
@Test fun pillWhileLoadingShowsTheSelection() {          // Review Focus 1
    assertEquals(PillLine(BiDiFormatting.isolate("كتاب"), "Looking it up…", null), pillLine(ReadingState.Loading("كتاب")))
}
@Test fun pillOnErrorShowsTheErrorTitle() {
    assertEquals(PillLine("No pack", "", null), pillLine(ReadingState.Error("No pack", "detail")))
}
@Test fun pillWithNoEntryShowsTheSurface() { /* Loaded with no parses → headword = isolate(querySurface), meaning = "No entry" */ }
@Test fun pillIsNullWhenEmpty() = assertNull(pillLine(ReadingState.Empty))
```

- [ ] **Step 2: Run to see them fail**

Run: `cd apps/android && ./gradlew testDebugUnitTest --tests 'com.poppy.ui.ReadingStateTest'`
Expected: FAIL, unresolved `pillLine`.

- [ ] **Step 3: Implement `pillLine`** using the existing `headword(parse)`; the active parse is `parses.getOrNull(selectedParseIndex) ?: parses.firstOrNull()`, as in `ReadingView.Loaded`.

- [ ] **Step 4: Run to see them pass.** Expected: PASS.

- [ ] **Step 5: Commit** — `feat(android): one-line summary of a lookup for the pill`

---

### Task 4: Card content and a popup mode for the shell

**Files:**

- Modify: `apps/android/app/src/main/kotlin/com/poppy/ui/ReadingView.kt`
- Modify: `apps/android/app/src/main/kotlin/com/poppy/ui/PoppyShell.kt`

**Interfaces:**

- Produces:
  - `@Composable fun PopupCard(session: ReadingSession, showCodes: Boolean, modifier: Modifier = Modifier)` — the `SentencePanel` when the selection has more than one token, then `WordOverview`; Loading/Error/no-entry states as `ReadingView` draws them.
  - `@Composable internal fun WordOverview(session, state, parse, showCodes)` — extracted from `WordTab`: the Tier 1 column (headword, transliteration, meaning, form, badges, lemma line) and the word-parts chips. `WordTab` calls it, so the app is unchanged.
  - `PoppyShell(..., inPopup: Boolean = false)` — when true, no `ReadingTop` and no `NavigationBar`; everything else as today.

This task is a refactor plus two entry points; no new behaviour in the app.

- [ ] **Step 1: Extract `WordOverview`** from `WordTab` and call it there.
- [ ] **Step 2: Add `PopupCard`** and the `inPopup` parameter.
- [ ] **Step 3: Verify the app is unchanged**

Run: `cd apps/android && ./gradlew testDebugUnitTest assembleDebug`
Expected: BUILD SUCCESSFUL, all existing tests pass. Then install and open the app's Read page on the Pixel with the كتاب demo: the Word tab looks as before.

- [ ] **Step 4: Commit** — `refactor(android): share the word overview with the popup card`

---

### Task 5: The floating popup

**Files:**

- Create: `apps/android/app/src/main/kotlin/com/poppy/popup/FloatingPopup.kt`
- Create: `apps/android/app/src/main/kotlin/com/poppy/popup/PillContent.kt`
- Create: `apps/android/app/src/androidTest/kotlin/com/poppy/popup/FloatingPopupTest.kt`
- Modify: `apps/android/app/build.gradle.kts`

**Interfaces:**

- Consumes: Task 1 (all), `PillLine` (Task 3)
- Produces:

```kotlin
@Composable
fun FloatingPopup(
    layout: PopupLayout,
    onLayoutChange: (PopupLayout) -> Unit,
    onClose: () -> Unit,
    pill: @Composable () -> Unit,
    card: @Composable () -> Unit,
    tall: @Composable () -> Unit,
    modifier: Modifier = Modifier,
)

@Composable
fun PillContent(line: PillLine?, onGrow: () -> Unit)
```

Test tags: `"popup"` (the panel), `"popup-handle"`, `"popup-outside"`.

Behaviour (from spec §5, plus the long-press move):

- Full-size `Box` tagged `popup-outside`; a tap on it calls `onClose`. The panel consumes its own pointer events.
- The panel is aligned to `layout.dock`, padded by `WindowInsets.safeDrawing` + 8 dp at that edge and 12 dp left/right. Heights from `popupHeights` with pill 60 dp and tallGap 96 dp; card content height measured with `SubcomposeLayout` or `onSizeChanged` of the card slot.
- Height is an `Animatable<Float>`. A vertical `draggable` on the handle and empty area changes it (away from the dock is +). On release: `settle(...)` with fling threshold 125 dp/s; null → `onClose`, else animate to that height and `onLayoutChange(layout.copy(size = it))`. Snap rather than animate when `ANIMATOR_DURATION_SCALE` is 0 (read once via `Settings.Global.getFloat`).
- While the size is TALL, a `NestedScrollConnection` on the tall slot sends leftover scroll (content at its end toward the handle) to the height drag, and `onPreFling` leftover to `settle`.
- Long-press then drag on the handle translates the whole panel; on release `dockAfterMove(centreY, screenHeight)`, then `onLayoutChange(layout.copy(dock = …))`.
- Pill: horizontal `draggable`; release with `closesSideways(...)` true → `onClose`.
- Handle: 48 dp tall, on the edge away from the dock, 36×4 dp bar. Semantics: `customActions` "Show more" (grown), "Show less" (shrunk, or close), "Close", "Move to top"/"Move to bottom"; `stateDescription` and `liveRegion = Polite` with "Pill", "Card", "Tall".
- Shape: `RoundedCornerShape(22.dp)` for card and tall, `CircleShape` for the pill; `Surface(tonalElevation = 6.dp, shadowElevation = 6.dp)`.
- Slots are keyed on `layout.size` only, never on what the content shows, so new content keeps the size.
- `PillContent`: one `Row`, `maxLines = 1`, `TextOverflow.Ellipsis` on the meaning, headword in the pack direction via `InDirectionOf`, a chevron `IconButton` (content description "Show more") calling `onGrow`; width wraps its text, max screen − 24 dp.

- [ ] **Step 1: Add the instrumented-test setup** to `app/build.gradle.kts`: `defaultConfig { testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner" }`, `androidTestImplementation(composeBom)`, `androidTestImplementation("androidx.compose.ui:ui-test-junit4")`, `androidTestImplementation("androidx.test:runner:1.6.2")`, `debugImplementation("androidx.compose.ui:ui-test-manifest")`.

- [ ] **Step 2: Write the failing tests** in `FloatingPopupTest` (`createComposeRule()`, a test host holding `var layout by mutableStateOf(PopupLayout())`, slots as `Text` with tags):

```kotlin
@Test fun newContentKeepsTheSize() {
    // host with layout = CARD and a card slot showing `word` state
    word = "second"
    rule.onNodeWithTag("popup").assertHeightIsEqualTo(heightBefore)
    assertEquals(PopupSize.CARD, layout.size)
}
@Test fun tapOutsideCloses() { rule.onNodeWithTag("popup-outside").performTouchInput { click(topCentre) }; assertTrue(closed) }
@Test fun showMoreGrowsOneSize() {
    rule.onNodeWithTag("popup-handle").performSemanticsAction(SemanticsActions.CustomActions) // "Show more"
    assertEquals(PopupSize.TALL, layout.size)
}
@Test fun showLessOnThePillCloses() { /* layout = PILL, "Show less" → closed */ }
@Test fun swipeDownOnBottomDockShrinks() { /* CARD, performTouchInput { swipeDown() } on handle → PILL */ }
@Test fun swipeUpOnTopDockShrinks() { /* TOP/CARD, swipeUp → PILL */ }
@Test fun handleIsAwayFromTheDock() { /* BOTTOM: handle top == popup top; TOP: handle bottom == popup bottom */ }
@Test fun sizeAndDockSurviveRecreation() {              // Review Focus 2
    val restore = StateRestorationTester(rule)
    // host keeps layout in rememberSaveable; set TOP/TALL; restore.emulateSavedInstanceStateRestore()
    assertEquals(PopupLayout(PopupDock.TOP, PopupSize.TALL), layout)
}
@Test fun longPillTextStaysOneLine() {                  // Review Focus 3
    // PillContent(PillLine(isolate("كتاب"), isolate("a ".repeat(200)), Language.AR)) in a PILL popup
    rule.onNodeWithTag("popup").assertHeightIsEqualTo(60.dp)
    rule.onNodeWithTag("popup").assertWidthIsAtMost(screenWidth - 24.dp)
}
```

Custom actions are invoked by label: `node.config[SemanticsActions.CustomActions].first { it.label == "Show more" }.action()` inside `rule.runOnIdle`.

- [ ] **Step 3: Run to see them fail** (Pixel connected, unlocked)

Run: `cd apps/android && ./gradlew connectedDebugAndroidTest --tests 'com.poppy.popup.FloatingPopupTest'`
Expected: FAIL, unresolved `FloatingPopup`.

- [ ] **Step 4: Implement `FloatingPopup` and `PillContent`.**

- [ ] **Step 5: Run to see them pass** (same command). Expected: 9 tests PASS.

- [ ] **Step 6: Commit** — `feat(android): floating popup with pill, card and tall sizes`

---

### Task 6: Wire the popup into the text-selection action

**Files:**

- Modify: `apps/android/app/src/main/kotlin/com/poppy/ProcessTextActivity.kt`
- Create: `apps/android/app/src/main/res/anim/poppy_fade_in.xml`

**Interfaces:**

- Consumes: `FloatingPopup`, `PillContent` (Task 5); `pillLine` (Task 3); `PopupCard`, `PoppyShell(inPopup = true)` (Task 4); `loadPopupLayout`/`savePopupLayout` (Task 2)

- [ ] **Step 1: Replace `PopupSheet`** and its helpers (`SheetCorner`, `POPUP_SHARE`, `SCRIM_ALPHA`, `isMoving`, `offsetOr`) with a `FloatingPopup` whose layout is `rememberSaveable` (a `Saver` over the two enum names), starting from `app.preferences.loadPopupLayout()`. `onLayoutChange` updates it and calls `savePopupLayout`. Slots: `PillContent(pillLine(session.state), onGrow = …)`, `PopupCard(session, showCodes)`, and for tall a `Column` of `PoppyShell(session, showCodes, openness = { 0f }, onPage = {}, inPopup = true)` with weight 1 and an "Open in Poppy" `Button` calling `openApp`. `BackHandler` calls close. Close animates the panel out (skipped with Reduce Motion), then `finish()`.
- [ ] **Step 2: Hand-over with a fade.** `openApp` drops `FLAG_ACTIVITY_NO_ANIMATION` (it would cancel the fade) and passes `ActivityOptions.makeCustomAnimation(this, R.anim.poppy_fade_in, 0)`, or `(0, 0)` with Reduce Motion. `poppy_fade_in.xml`: `<alpha android:fromAlpha="0" android:toAlpha="1" android:duration="150"/>`. The `handedOver` guard and finishing in `onStop` stay, so a double tap starts one `MainActivity`. Update the class KDoc.
- [ ] **Step 3: Build and run the unit tests**

Run: `cd apps/android && ./gradlew testDebugUnitTest assembleDebug`
Expected: BUILD SUCCESSFUL.

- [ ] **Step 4: Smoke test on the Pixel** (`./gradlew installDebug`; Chrome on ar.wikipedia كتاب; select a word → Poppy). Each must hold:
  1. First open: card at the bottom, page undimmed.
  2. Drag the handle up → tall; down → card → pill; down again → closes.
  3. Tall: Open in Poppy → the app fades in; Back from the app → Chrome.
  4. Select a sentence; tap another word in the popup's sentence → same size, new word.
  5. Long-press the handle, drag to the top half → docks at the top; close and reopen → top, same size.
  6. Pill: swipe sideways → closes. Tap outside → closes. Back → closes.
  7. TalkBack on: the handle offers Show more, Show less, Close, Move to top; size changes are spoken.
  8. Developer options → animator scale off: sizes snap, no fade.
  9. Rotate while tall → still tall, same edge.
- [ ] **Step 5: Commit** — `feat(android): open the floating popup from the text-selection menu`

---

### Task 7: Spec, full checks, pull request

**Files:**

- Modify: `SPEC.md` §8.2

- [ ] **Step 1: Rewrite §8.2** "Popup and app are one surface": the floating popup (sizes, docks, gestures, hand-over only through Open in Poppy with a 150 ms fade, the long-press move), the Android 15+ finding that no activity window passes touches to the app beneath (spec §3 table, one line each), and the opt-in "Keep the page usable" overlay (`SYSTEM_ALERT_WINDOW`) as future work needing its own design. Rationale line pointing to the design doc.
- [ ] **Step 2: Run every required check** (`AGENTS.md §5`) and keep the output for the PR:

```bash
pre-commit run --all-files
./scripts/build-android.sh
cd apps/android && ./gradlew testDebugUnitTest connectedDebugAndroidTest
```

Expected: all pass.

- [ ] **Step 3: Commit** — `docs(spec): the floating popup on Android`
- [ ] **Step 4: Rebase on fresh main, push, open the PR** (git-sync): body with a before/after table, the smoke-test list from Task 6 as evidence, `Door: two-way`, `Blast radius: users`. Wait for `gh pr checks --watch` to go green before reporting.
