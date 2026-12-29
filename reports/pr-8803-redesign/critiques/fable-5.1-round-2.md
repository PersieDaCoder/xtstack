Verdict first: the identity is now unmistakable. `#8803` in amber Saira beside a mixed-case Saira title, flat Night Band fields, the square read markers and the diamond on the timeline make it XionTech in one glance. A designer would look twice at the title row and at the Activity timeline. They would not yet look twice at the score.

**What does the heavy lifting**

- The amber route tag plus mixed-case Saira title. This one row carries 60% of the voice. Dimmed `(47103)` is a good touch.
- Flat fields with hairline dividers in the rail. The rail reads as one ledger, not three cards. Light theme keeps this intact.
- Square markers and the rotated diamond on Activity. Push squares, review diamond, date contours: the survey language works here better than anywhere else.
- Dashed ruler under `FILES 22` echoing the score ruler. Small, repeated, correct.

**Ruler vs dial:** the ruler is the right call. It fits a field, costs no radius, and reads as survey. But as built it is weaker than the dial was: 5px ticks under a 54px figure, no threshold mark, diamond barely 7px. It is a footnote to the number.

**Three changes that remain**

1. Mono is over-applied. I asked for mono on readings. It is now on every human action: `SUBMIT REVIEW`, `MARK READ`, `SHOW FULL DESCRIPTION`, `EDIT`, `+ ADD`, `+ COMMENT`, tabs. The screen shouts like a terminal. Return actions to Host Grotesk sentence case 13px. Keep mono for counts, hashes, branches, timestamps, chips.
2. Make the ruler the signature. Span the full score cell, 1px ticks 6px tall, majors every 5 ticks at 8px, a hairline at 70 with mono `70` beneath it, diamond 9px. Then `BELOW MERGE THRESHOLD` becomes visible on the ruler instead of in a label.
3. Header height. Breadcrumb, title, meta, tabs consume 250px before content on a 1500px viewport, and the utility row and tab row both float right-aligned mono. Merge the `LAST ACTIVITY … SYNCED` strip into the breadcrumb row and drop 24px.

**Idea I would still fight for:** the merge-ready dawn state. When checks pass and the score crosses 70, the ruler diamond lands past the threshold, the `Submit review` pill turns amber, and the hairline under the header turns glacier. One state change, three elements, no new component. It is the only moment the product gets to feel like arrival, and without it the amber rationing has no payoff.

**Regressions and tensions**

- Light theme `Submit review` pill renders pale grey on all three light shots. It reads disabled. Dark renders snow and is correct.
- `4 MAJOR` and `VERDICT: REQUEST CHANGES` are coral on Night. At a glance coral competes with amber beside the ruler. Use the system red or desaturate.
- Push 3 spends amber three times in one block: filled square, chip, and the diamond two rows below. Move the chip to mist outline.
- Narrow view clips the source branch chip mid-word with no ellipsis.
- Evidence placeholders read as skeleton loaders. Add a hairline frame label like `PREVIEW` or they will be mistaken for a failed load.
- Diff gutter index ticks from Move 4 are absent. Minor.

Bar: the best PR review screen I have seen would let me read the verdict, the threshold distance, and what changed since my last look from the ruler and the timeline alone, before I read a single word.
