# Floating popup on Android

Date: 2027-01-02
Status: Draft, for the maintainer's approval
Mockups and prototype: the "Poppy Android floating popup" canvas (claude.ai artifact
`3nZEYiyDQJnRiaYrjpXrHz`, board "A + B + C").
Replaces: the bottom-sheet popup of `SPEC.md §8.2`.

## 1. Intent

Today "Poppy" in Android's text-selection menu opens a sheet fixed to the bottom edge that
stops at 60 % of the screen over a 40 % black scrim. Swiped to the top it turns into the app
(`ProcessTextActivity.kt`).

The maintainer wants the popup to **float over the page** rather than be a sheet: the
reader's page stays in sight, undimmed, and the popup is a small thing that grows only as
far as the reader asks. Growing it never turns it into the app.

## 2. Goals, non-goals, anti-goals

Goals

- The popup floats: a gap on every side, rounded corners, a shadow, **no scrim**.
- Three sizes: **pill** (word and meaning on one line), **card** (the Word content's top:
  headword, meaning, form, word parts), **tall** (the whole reading view, scrolling).
- It docks at the **top** or the **bottom** edge. Pulling away from that edge grows it one
  size; pulling toward the edge shrinks it one size; pulling past the pill closes it.
- Growing stops at tall. The app opens only from an **Open in Poppy** button.
- Choosing another word **updates the popup in place and keeps its size**.

Non-goals

- The Android themes (Shamela, Material You, Slate, Midnight, high contrast). They are a
  separate design and PR, after this one.
- macOS and iOS popups. Unchanged.
- Placing the popup next to the selected word: `PROCESS_TEXT` carries the text but not
  where it is on screen.

Anti-goals (a failure even if it works)

- A popup that asks for a permission. The `PROCESS_TEXT` entry point stays zero-permission
  (`SPEC.md §8.2`, `AGENTS.md`).
- A popup that covers the page with a scrim or a full-screen colour.
- A flicker or a jump when the popup changes size or hands over to the app.

## 3. Constraints found on a Pixel 9a (Android 17), 2027-01-02

A throwaway spike app tried a popup-sized activity window with `FLAG_NOT_TOUCH_MODAL`:

| Tried                                                                                    | Result                                                                                                      |
| ---------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| Popup-sized window over Chrome, same task                                                | Touches outside it are swallowed: `InputDispatcher: Not sending touch gesture to … ActivityRecordInputSink` |
| Popup in its own task through a hand-off activity (`singleInstance`, own `taskAffinity`) | Own task, still swallowed                                                                                   |
| `targetSdk = 34`                                                                         | Still swallowed                                                                                             |
| `am compat disable ENABLE_TOUCH_OPAQUE_ACTIVITIES`                                       | "Cannot override … on a user build"                                                                         |

So **no activity window can pass touches to the app beneath it** on current Android. The page
behind the popup can be seen but not scrolled or selected while the popup is open. What
did work: no dimming, a window the size of the popup, changing its size and edge at run time.

Consequences:

- A new word comes from the popup itself: tapping a word in its sentence (the existing
  `ReadingSession.selectToken`). That is what updates in place. A word elsewhere on the page
  needs the popup closed first.
- Touches outside the popup are lost either way, so the window may as well be full-screen
  (as today) and draw the popup inside it. That avoids resizing a window in the middle of a
  drag, which is where jank would come from.

## 4. Approaches considered

1. **Full-screen transparent window, popup drawn inside, no scrim** (chosen). Today's
   `Theme.Poppy.Translucent` activity, minus the scrim, with the sheet replaced by a
   floating panel. Page frozen, as today. No permission, smallest change.
2. **Popup-sized window that lets touches through.** Rejected: impossible on Android 15+
   (section 3).
3. **An overlay window ("display over other apps", `SYSTEM_ALERT_WINDOW`).** Would keep
   the page usable, but needs a permission the reader grants in Android's settings.
   Deferred: a later, **opt-in** "Keep the page usable" mode, with approach 1 as the default.
   It needs its own design and a `SPEC.md` change. Untested on the phone.

The maintainer chose 1 now and 3 later (2027-01-02).

## 5. Behaviour

### 5.1 Placement

- Left and right margins 12 dp. The top dock sits 8 dp below the status bar; the bottom dock
  8 dp above the navigation bar (`WindowInsets.safeDrawing`). With the keyboard up, it sits
  above the keyboard.
- First use: bottom. After that, whichever edge it was last left on (saved in
  `PoppyPreferences`), and the last size, too.
- Dragging the handle past the middle of the screen moves it to the other edge; it keeps its
  size.

### 5.2 Sizes

| Size | Content                                                                                                         | Height                                                       |
| ---- | --------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ |
| Pill | headword · meaning, one line, centred, as wide as its text (max screen − 24 dp); a chevron button that grows it | 60 dp                                                        |
| Card | headword, meaning, form in plain words, word parts; the sentence above them when several words were selected    | its content, at most 45 % of the screen                      |
| Tall | the full reading view (`PoppyShell`): Word and Sentence tabs, scrolling; Open in Poppy button                   | screen − insets − 96 dp, so a band of the page stays in view |

- The handle is on the edge away from the dock: at the bottom of a top-docked popup, at the
  top of a bottom-docked one.
- Corners 22 dp at every size (the pill: fully round). Shadow: the theme's level-3 elevation.

### 5.3 Gestures

| Gesture                                                      | Result                                                                                                 |
| ------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------ |
| Drag the handle or the popup's empty area away from the dock | grows: pill → card → tall, settling at the nearest size on release (fling velocity picks the next one) |
| Drag toward the dock                                         | shrinks: tall → card → pill; past the pill, closes                                                     |
| Swipe the pill sideways                                      | closes                                                                                                 |
| Tap outside the popup                                        | closes                                                                                                 |
| Back                                                         | closes                                                                                                 |
| Tap a word in the popup's sentence                           | the popup shows that word, same size, same edge                                                        |
| Open in Poppy (tall only)                                    | starts `MainActivity` with the same `ReadingSession`, then the popup closes                            |

While tall, a vertical drag inside the scrolling content scrolls it; only at the top (or the
bottom, for a bottom dock) of the content does the drag move the popup, as nested scrolling
does for the sheet today.

### 5.4 Accessibility

- Every size change has a button as well as a gesture: the pill's chevron, and in the card
  and tall sizes, "Show more", "Show less" and "Close" as TalkBack custom actions on the
  handle.
- The handle is a 48 dp touch target. Size changes are announced ("Card", "Tall").
- With Reduce Motion (`ANIMATOR_DURATION_SCALE` 0), sizes change without animating.
- The pill's headword and every word part keep the BiDi rule of `AGENTS.md §6.2`: wrapped
  in FSI … PDI, laid out in the pack language's direction.

### 5.5 Handing over to the app

Only through Open in Poppy. `MainActivity` starts with
`NEW_TASK | CLEAR_TOP | SINGLE_TOP | NO_ANIMATION`, as today, and the popup finishes in
`onStop`. Because the tall popup no longer matches the app's frame, the hand-over is not
seamless: the app fades in over 150 ms (no fade with Reduce Motion).

## 6. What changes in code

- `ProcessTextActivity.kt`: `PopupSheet` (the `BottomSheetScaffold` and its scrim) is
  replaced by a `FloatingPopup` composable that owns dock, size and drag state. The
  "swiped to the top → `onOpenApp`" effect is removed; `onOpenApp` is called by the button.
- `PoppyShell`: `openness` stays the 0…1 measure the shell already uses to show the
  handle/search field; the popup passes 0 at every size, so the app's bottom navigation
  never comes in. The tall size shows the Word/Sentence content and the Open in Poppy button.
- A pill composable (new), reading the headword and meaning from `ReadingSession`.
- `PoppyPreferences`: `popupDock` (top|bottom) and `popupSize` (pill|card|tall).
- `res/values/themes.xml`: `Theme.Poppy.Translucent` unchanged.
- `SPEC.md §8.2`: rewrite "Popup and app are one surface" for the floating popup, record the
  section 3 findings and the opt-in overlay mode as future work.
- Tests: JVM unit tests for the size/dock state machine (grow, shrink, close, edge switch,
  persistence); a Compose UI test that tapping a sentence word keeps the size. Smoke test on
  the Pixel.

## 7. Left to the builder

- Animation specs (spring stiffness, settle thresholds), within "no jank, no jump".
- Whether the size state machine lives in `ReadingSession` or a small `PopupState` holder.
- The pill's text truncation for long meanings.
