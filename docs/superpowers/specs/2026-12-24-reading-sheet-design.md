# The reading view: one design for every language

Approved 2026-12-24. Mockup: https://claude.ai/artifact/PYA1w5K4LT1g72xTXtsGZF

## Why

German results had arcs, chips and codes; Arabic results had chips only. They looked like two apps, and both asked the reader to know codes such as `nsubj` or `N;MASC;SG`. The readers are linguistics researchers and advanced learners: they want the meaning first, then how the word is built, then what it does in the sentence, with the evidence one tap away.

## Approaches considered

|                                                       | Gain                                                                                                  | Cost                                                                          |
| :---------------------------------------------------- | :---------------------------------------------------------------------------------------------------- | :---------------------------------------------------------------------------- |
| Keep the arcs and restyle them                        | Familiar to linguists                                                                                 | Unreadable once a sentence wraps on a phone; empty for four of five languages |
| A different view per language                         | Each could be ideal                                                                                   | The inconsistency that prompted this                                          |
| **One layout, links as an indented outline (chosen)** | Works at any width and mirrors for right-to-left scripts; degrades to a plain word list without links | Crossing links are less visible than with arcs                                |

## Decisions

- Sentence on top, then a Word tab and a Sentence tab. Details: `SPEC.md` §8.3 and §8.4.
- No match percentages or lookup times. macOS keeps them behind a setting that is off by default.
- Arabic links stay off until the parser is accurate enough. A trial on open data reached 66 % correct heads; the minimum set for Arabic is 85 % (`SPEC.md` §10.6).
- Android popup and app draw the same view from the same state, so swiping up continues in the app (`SPEC.md` §8.2).
- Plain wording lives in Rust and is shared by all shells (`SPEC.md` §7.2).
- macOS and iOS share one SwiftUI source; Android mirrors it in Compose.

## Not in this change

Links for Arabic, Persian, Urdu and English; a copyable interlinear gloss; new vocabulary data.

## Build order

Engine wording and German splitting, Android, macOS, iOS.
