# Opus 5.6 reviews — Night Ascent whole-app redesign

Interactive Claude Code sessions in Rex, model `claude-opus-5-6` (not `claude -p`). No files were edited by Opus; the lead applied every change.

## Round 1 — after the Home pass (design direction and first fixes)

**Fix the red/amber split in `glance.rs` and Home rows before you restyle more screens.** Every screen will copy it.

## 1. Verdict
Approve the direction. It looks like XionTech and still works as a tool.
- **Rail:** follow the theme. A Night rail in daylight needs a second tone set and competes with the navy hero. Mark the prototype's rule as superseded.
- **Home:** no title band is right, and the ledger beats the bar chart. Three faults remain:
  - Error marks "3 new comments", "To answer" and "Hours, dates". Those mean "needs you". Keep Error for failed, blocked, conflict and late.
  - Survey mark height comes from `i % 3`, so it shows a value that does not exist. Use equal heights.
  - The hero says 9 but draws 5 marks. Untimed and just-now rows disappear. Stack the "now" marks and state the untimed count.

## 2. Moves, in order
1. **Needs-you signal:** marker dot plus ink text. Drop the Inbox row wash too; in daylight it looks like a selection.
2. **One header row, one footer:** put title, count, search and filter in 56px on Work. Merge Work's two footers. Fold Sprint's pickers and totals into two rows.
3. **Preview pane:** it shows the title twice. Make the Saira title the editable field, as Item does. Show the Review changes bar only when there are changes, and move Delete into More.
4. **Inbox:** cut 72px rows to 48px with fixed columns for repo/ID, threads, state and updated. On Mine, drop the repeated author.
5. **Accounts:** replace the stacked cards and their five pills each with one table: account, expiry, Work/Code/Build access, More. Show the 401 help under the failing row only.

For PR review, put file, status and Resolve on one thread row.

## 3. Do not copy
- **Landing page:** limbs, contours, giant type, letter shuffle, 44px controls, 0.4s easing.
- **PR prototype:** the 34px title, an amber route tag on every item, the rider diamond without a real scale, dot-matrix icons at 14px.
- **Underline tabs for Flat/Tree and Rows/WIQL:** the brief asks for them, but these are view toggles. Keep them segmented.

## 4. Traps
- **Daylight focus on the hero:** `t.marker` is Brand Navy on a Brand Navy field, so the focus ring disappears. Add an on-navy marker token.
- **Fixed 256px strip:** it takes 40% of a 640px window, and wrapped chips can clip at 125%. Use a minimum height, or drop the hero to one line. I have not seen a 125% shot.
- **`FIGURE_SMALL` in 36px:** "14" already fills it. Allow three digits and set `tnum`.
- **Disabled Primary:** `parts.rs` still uses 0.45 opacity, which gives the grey pill the brief bans.
- **DESIGN.md conflicts:** New/Active icons are blue in code but "neutral" in your policy. Avatar initials go below the 10px floor. Write the rule or the exception.

**Next:** send Home at 1100×640, 125%, both themes, with a hero chip focused.

## Round 2 — final app-wide review (final tree, 548/548 tests)

I've finished checking the screenshots against DESIGN.md and the source. I viewed all 28 you listed, plus `inbox-1100-dark`, `review-files-1100-dark`, `item-edited-dark`, `item-comment-dark`, `keys-light` and the old `home-dark`. I did not run the tests.

## 1. Verdict
**Ship.** Correct the DESIGN.md errors in section 5 in the same PR.

## 2. Blocking defects
**None.**

## 3. Non-blocking notes

**Now**
1. **`home-dark`, `home-light`:** PR titles truncate too early ("Fix sign-in page for…"). In Waiting for others, only "Sort…" and "Sho…" remain. The old Home had this too, and `home-dark-1100` shows full titles. Give the title column the spare width from the Approved/Author and reason columns.
2. **`home-dark`:** Plan gaps uses an amber dot, but `sprint-dark` shows missing plan data in Error. §2 says amber is never a warning. Use Error or neutral on Home.
3. **`home-dark`, `home-light`:** the selected row has a marker line along the bottom as well as the left rule. Remove the bottom one (`dash.rs:76`).

**Later**
1. **`work-selected-dark`:** an almost empty account strip sits below the list and preview footers. The count also appears in both header and footer.
2. **`accounts-dark`, `item-dark`, `work-selected-dark`:** some rules sit close together in pairs, against the "No double hairlines" rule.
3. **`item-dark`, `work-filter-menu-dark`:** disabled "Add comment" and "Clear all" look too faint. I judged this by eye.
4. **`palette-dark`:** the last visible row clips the "g" in "Change".

## 4. Exceptions
- **64px Inbox rows: acceptable.** Two lines and a 34px avatar fill the height, and `feedback_015` asserts it in two places.
- **Author on Mine: acceptable.** Mine covers several accounts, so the author shows which one opened the PR.
- **8px avatar initials: acceptable.** They are decorative and hidden from assistive tech. This holds only while the full name is beside them, so don't extend it to other text.

## 5. DESIGN.md statements that are still wrong

**Contradicted by the screenshots**

| Section | It says | The app shows |
|---|---|---|
| §4.2 | Work-item title uses `ITEM_TITLE` 22/28 | The Item screen uses `SCREEN_TITLE` 30/36; only the preview uses 22/28 |
| §5.4, §7.7, §8.3 | Selected rows use `t.chosen` (Snow in daylight) | The Work table uses `t.lift` (Ice) in daylight (`grid.rs:150`) |
| §7.7 | 1px hairline between table rows | Work, Sprint and Query tables have none |
| §8.7 | Mono lane header and count; hairline between cards | Saira lane header and count; separate outlined cards with gaps |
| §8.9 | Theme and Text size are segmented controls | Separate pills |
| §8.9 | Accounts count is mono | Host Grotesk |
| §8.4 | Add comment is the decision/primary action | Quiet action, even when enabled (`item.rs:269`) |
| §7.4, §7.9 | Cancel is quiet | Outline pill in `review-changes-dark` |
| §7.9 | Keycaps are hairline boxes | Filled, with no outline |
| §5.4 | Field label sits above | It sits to the left in Item, preview and Create |

**Contradicted by the source or by itself**
- **§10:** says Review `v`/`V` is vote. The code uses `v` for mark read and `V` for mark unread (`reviews.rs:1230`). Fix this one first, because it misstates a shortcut.
- **§7.5:** says initials are above the floor on every avatar larger than 18px. At `size * 0.37`, they stay below 10px until about 27px. §4.3 is correct.
- **§7.4:** lists PR state actions as decision outlines. Mark as draft, Abandon and Auto-complete are quiet; only Complete is a pill.

**Next action (under two minutes):** correct the `v`/`V` line in §10. I'm ready for the follow-up round.

## Round 3 — short follow-up (after DESIGN.md corrections and Home polish)

The lead corrected all listed DESIGN.md items, removed the selected-row bottom marker line (Home + Inbox), gave Home rows more title width and a two-line Waiting row, made Plan gaps neutral, and asked Opus to verify the corrections and refreshed Home screenshots.

**Fix the two `DESIGN.md` lines below, then ship once the test rerun is green.** I found no blocking design issue. `reports/night-ascent-app/tests.log` (548 ok, 11:56) is older than your Home and Inbox edits (11:59 to 12:01), so it does not cover them.

**DESIGN.md: two statements are still wrong**

Your 12 corrections are in the text. Two sentences near them do not match the code:

1. **§8.4, blank comment edit:** the text says `Save comment` is "outline/disabled when blank". The code uses a quiet disabled action (`item.rs`, `comment-save`). Change it to "quiet and disabled when blank".
2. **§8.7, selected taskboard card:** the text says "2px marker left rule and chosen fill". The code draws a 1px marker outline on all four sides, plus the chosen fill (`sprint.rs`, `card`). Change it to "1px marker outline and chosen fill".

**Home shots: no blocking problem**

All three changes show correctly in dark and light:
- "Waiting for others" has two-line rows with the full title.
- "Plan gaps" is neutral.
- The selected row has only the left rule.

Two non-blocking notes at 1440:

- **Now:** the "Waiting for others" holder is cut to "Kim Example w…", which hides "wants changes". There is empty space to its left. In `facts.rs`, `waiting`, increase the holder width from `130.0` to about `200.0`.
- **Later:** most titles in "My PRs" and "To review" still truncate at 1440. They fit at 1100, where the detail columns are hidden.

**Next:** correct the two sentences in §8.4 and §8.7. If you also change the holder width, do it before the final test run.
_After this reply the lead changed the two DESIGN.md sentences as requested, increased the Waiting holder width from 130 to 200px so “Kim Example wants changes” is fully visible, and reran the full workspace suite: 548 passed, 0 failed ([tests.log](tests.log))._

### Final confirmation after fixes + green rerun

**Ship.** Both `DESIGN.md` lines (400 and 427) now match the code, "Kim Example wants changes" shows in full in both themes, and the log shows 548 passed, 0 failed, `EXIT:0`, finished after the last source edit.
