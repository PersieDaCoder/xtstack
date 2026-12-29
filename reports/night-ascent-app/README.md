# Night Ascent, instrumented — the whole-app XTStack redesign

**Date:** 29 Dec 2026 · **Branch:** `feat/night-ascent-app` (PR to `main`) · **Design source of truth:** [DESIGN.md](../../DESIGN.md) · **Earlier passes:** [PR 8803 redesign](../pr-8803-redesign/README.md), [Rune Phase 1](../rune-phase-1/README.md)

After the user approved the Night Ascent PR screen ("It looks perfect"), this pass wrote the app-wide design system and applied it to every XTStack screen and overlay: Home, Work, Work item detail and prose, PR inbox, PR review (Overview, Files, Activity, threads, composer), Sprint backlog and taskboard, Query, Accounts, Settings, the command palette, and the create / send / bulk / breakdown / delete / leave / keys / remove / notices surfaces. Workflows, write safety, keyboard maps and pane behaviour are preserved; the order contracts were deliberately updated when the user asked for newest-updated-first sorting system-wide.

Night Ascent is the working instrument of XionTech's brand: flat Night / Night Band fields, 1px hairlines, Saira at 125% width for structure and figures, Host Grotesk for human words, Martian Mono for machine data, and a rationed amber for **you / now / new / current**. The mountain stays in the mark, the survey marks and the typography — never in wallpaper behind the data. [DESIGN.md](../../DESIGN.md) now states that grammar, its components, screen patterns, UX rules, voice, accessibility, exceptions and test gates.

The final full workspace run after the review and follow-ups is **558 passed, 0 failed** across 55 test targets and 3 doc-test targets ([tests.log](tests.log)).

---

## Opus 5.6 review

Opus 5.6 reviewed the work interactively (Claude Code in Rex, `claude-opus-5-6`; no files edited by Opus). The full replies are in [opus-5.6-review.md](opus-5.6-review.md).

**Round 1 — after the Home pass, before the other screens:**

> **Approve the direction. It looks like XionTech and still works as a tool.**

His Home fixes — keep Error for failed/blocked/conflict/late, equal-height survey marks, stack the "now" marks and state the untimed count, on-navy focus/marker token, rail follows the theme, compact header/footer, preview title edited once, Query view toggles stay segmented, disabled primaries not grey fills, DESIGN exceptions — were applied before the rest of the app was restyled.

**Round 2 — final app-wide review (28 screenshots + extras + DESIGN.md + source):**

> **Ship.** Correct the DESIGN.md errors in section 5 in the same PR.
>
> **Blocking defects: None.**

Opus accepted the contract-driven choices: **the author kept on Mine** (Mine spans several accounts, and `feedback_015` requires the author in the row text), **Inbox rows staying above the 64px floor** (`feedback_015` asserts it; they were 64px at his review and are 80px after the later readability pass), and **8px Saira avatar initials** on 18–24px squares (decorative, hidden from assistive tech, with the full name beside them; mono labels remain at the 10px floor).

After that review the lead also fixed Opus's three "Now" notes — Home title widths and a two-line `Waiting for others` row, a neutral Plan gaps reason dot, and the selected-row bottom marker line (Home and Inbox) — then corrected every DESIGN.md item Opus listed. His short follow-up review confirmed the Home fixes, asked for two remaining DESIGN sentences to be corrected (quiet disabled `Save comment`, and the 1px marker outline on a selected taskboard card), and said: *"Fix the two DESIGN.md lines below, then ship once the test rerun is green. I found no blocking design issue."* Both sentences were corrected, the Waiting holder was widened to 200px so "Kim Example wants changes" shows in full, and the suite was rerun green. His final confirmation:

> **Ship.** Both `DESIGN.md` lines (400 and 427) now match the code, "Kim Example wants changes" shows in full in both themes, and the log shows 548 passed, 0 failed, `EXIT:0`, finished after the last source edit.

### Post-review user follow-ups

Five changes were made after Opus's final review at the user's request; they are covered by the final 558-test run and the refreshed screenshots, but were not part of Opus's reviewed snapshot:

1. **Inbox place label on top:** `org / repo !id into target` moved from the trailing subtitle to a small mono label at the top of each row, with the title in the middle and author · main contributor below. Repository/branch casing is untouched, the source → target tooltip stays, and the row still carries every existing key and label.
2. **Newest-updated ordering, system-wide (§5.7):** every PR and work-item list now sorts by the subject's latest update descending — Inbox tabs/filters/search/typed IDs, Home PR and item groups plus `Waiting for others`, the Work list default, Sprint backlog (roots and siblings, children kept under their parent) and taskboard lanes, and Query results. Manual column sorts on Work/Query still override while active; semantic lists (due dates, threads, files, reviewers, comments) keep their purpose-built order. Three old creation-order tests and the typed-URL order assertion were updated, and a new `ordering.rs` suite locks in the rule across PRs, Work, Sprint, Query and Home.
3. **Reading rhythm / wider text gaps (§4.4):** line heights were opened up across all three voices (Host 14/22, 13/20, 12/18; mono 11/16; section heads 13/18), and rows/panels were spaced to match: Work/Sprint/Query rows 36→44px, Home rows 32→40px and Latest comments/Waiting 48→56px, Inbox rows 64→80px with 6px between the three text lines, item facts 28→34px, prose block gap 6→10px, section breathing 14→18px, taskboard card padding 10→14px/gap 6→10px, Home panel gap 12→16px, plus account-record and footer padding. Two below-the-fold click tests (`home.rs`, `item.rs`) now scroll their target into view before clicking, which is what a user does.
4. **No amber hover highlight:** PR rows and Inbox filter triggers no longer use `.hover_border(t.marker)`/`t.marker` hover fill; they use a neutral ink tint. The Files tree row hover is neutral too, and primary buttons no longer turn amber on hover (night: Snow → Limb Pale, pressed Mist; daylight: Brand Navy → Navy Ink press). Amber remains on the selected marker, route tag, active rule and keyboard focus ring. Documented as the No-Amber-Hover Rule in DESIGN.md §3.3.
5. **PR status is always explicit; auto-complete and abandon are controllable (§3.3, §7.5, §8.5–8.7):** every Inbox row leads its title line with an ADO-like status pill (`Active`, `Draft`, `Auto-complete`, `Completed`, `Abandoned`), and the same pill sits in the PR header on Overview, Files and Activity. The Overview now has an explicit Auto-complete row — state chip `On` / `Off` / `Not available`, a helper sentence that names who set it and any pending checks or conflicts, and a `Turn on` / `Turn off` outline pill for an active writable PR (`Turn on` is disabled with "Publish this draft" on a draft). `Abandon` is quiet danger text on active PRs, `Reactivate` is an outline pill on abandoned PRs, and completed PRs say auto-complete and abandon no longer apply instead of hiding the controls silently. Turning on still opens the merge-options dialog and then the write preview; turning off opens the cancel preview. In the smallest window at 125% the Inbox's right-hand cells compact so the status pill, title and avatar keep their room.

---

## Before → after

Screenshots are 1440×900 CSS at 2× pixel density unless the filename says `1100`.

| Before | After |
|---|---|
| ![Home before, dark](before/home-dark.png) | ![Home after, dark](after/home-dark.png) |
| ![Home before, daylight](before/home-light.png) | ![Home after, daylight](after/home-light.png) |
| ![Work before](before/work-selected.png) | ![Work after, dark](after/work-selected-dark.png) |
| ![Work item before](before/item.png) | ![Work item after, dark](after/item-dark.png) |
| ![PR inbox before](before/inbox-dark.png) | ![PR inbox after, dark](after/inbox-dark.png) |
| ![PR overview before](before/pr-overview.png) | ![PR overview after, dark](after/pr-overview-dark.png) |
| ![Sprint backlog before](before/sprint.png) | ![Sprint backlog after, dark](after/sprint-dark.png) |
| ![Sprint taskboard before](before/sprint-taskboard.png) | ![Sprint taskboard after, dark](after/sprint-taskboard-dark.png) |
| ![Query before](before/query.png) | ![Query after, dark](after/query-dark.png) |
| ![Accounts before](before/accounts.png) | ![Accounts after, dark](after/accounts-dark.png) |
| ![Command palette before](before/palette.png) | ![Command palette after, dark](after/palette-dark.png) |

The complete final set is in [`after/`](after/) (88 captures) beside the matching baseline in [`before/`](before/). Both themes and the 1100×640 window are included where they matter.

### More final evidence

| Area | Dark | Daylight | 1100×640 / state |
|---|---|---|---|
| Home | [dark](after/home-dark.png), [empty](after/home-empty-dark.png) | [light](after/home-light.png) | [dark](after/home-dark-1100.png), [light](after/home-light-1100.png) |
| Work | [selected](after/work-selected-dark.png), [filter panel](after/work-filter-menu-dark.png), [review dialog](after/review-changes-dark.png), [conflict dialog](after/review-conflict-dark.png) | [selected](after/work-selected-light.png), [list](after/work-light.png) | [selected](after/work-selected-1100-dark.png), [selected light](after/work-selected-1100-light.png) |
| Item & prose | [item](after/item-dark.png), [comment](after/item-comment-dark.png), [picker](after/item-picker-dark.png), [edit](after/item-edited-dark.png), [error](after/item-error-dark.png) | [item](after/item-light.png) | [1100](after/item-dark-1100.png) |
| PR inbox | [inbox](after/inbox-dark.png), [active tab](after/inbox-active-dark.png), [completed tab](after/inbox-completed-dark.png) | [inbox](after/inbox-light.png), [active tab](after/inbox-active-light.png), [completed tab](after/inbox-completed-light.png) | [1100 dark](after/inbox-1100-dark.png), [active 1100](after/inbox-active-1100-dark.png), [light](after/inbox-1100-light.png) |
| PR review | [overview](after/pr-overview-dark.png), [auto-complete on](after/pr-auto-complete-dark.png), [draft](after/pr-draft-overview-dark.png), [completed](after/pr-completed-dark.png), [abandoned](after/pr-abandoned-dark.png), [files](after/review-files-dark.png), [split](after/review-split-dark.png), [thread](after/review-thread-dark.png), [activity](after/pr-activity-dark.png), [conflict](after/pr-conflict-overview-dark.png) | [overview](after/pr-overview-light.png), [auto-complete](after/pr-auto-complete-light.png), [completed](after/pr-completed-light.png), [abandoned](after/pr-abandoned-light.png), [files](after/review-files-light.png), [conflict](after/pr-conflict-overview-light.png) | [overview](after/pr-overview-1100-dark.png), [auto-complete](after/pr-auto-complete-1100-dark.png), [completed](after/pr-completed-1100-dark.png), [files](after/review-files-1100-dark.png) |
| Dialogs | [submit](after/submit-dialog-dark.png), [new PR](after/pull-new-dialog-dark.png), [merge](after/pr-merge-dialog-dark.png) | | |
| Sprint | [backlog](after/sprint-dark.png), [selected](after/sprint-selected-dark.png), [taskboard](after/sprint-taskboard-dark.png) | [backlog](after/sprint-light.png), [taskboard](after/sprint-taskboard-light.png) | [backlog](after/sprint-1100-dark.png), [light](after/sprint-1100-light.png) |
| Query | [builder](after/query-dark.png), [results](after/query-results-dark.png), [tree](after/query-tree-dark.png), [WIQL](after/query-text-dark.png) | [builder](after/query-light.png), [results](after/query-results-light.png) | [results](after/query-1100-dark.png), [light](after/query-1100-light.png) |
| Accounts & overlays | [accounts](after/accounts-dark.png), [import notes](after/accounts-imported-dark.png), [settings](after/settings-dark.png), [palette](after/palette-dark.png), [create](after/create-dark.png), [bulk](after/bulk-dark.png), [breakdown](after/breakdown-dark.png), [keys](after/keys-dark.png), [remove](after/accounts-remove-dark.png), [leave](after/leave-dark.png), [add account](after/add-address-dark.png) | [accounts](after/accounts-light.png), [settings](after/settings-light.png), [palette](after/palette-light.png), [create](after/create-light.png), [keys](after/keys-light.png) | [accounts expiring](after/accounts-expiring-1100-dark.png), [settings](after/settings-1100-dark.png) |

---

## What changed in the app

### 1. The system and shared primitives

- **[DESIGN.md](../../DESIGN.md)** — the app's design source of truth: creative north star, do/don't, principles, colour + theme tokens, amber/no-amber rules, Saira/Host/Martian type roles, layout and split-pane geometry, elevation/shape/motion, every component, screen-by-screen UX, voice, accessibility/keyboard, implementation map, recipes, test gates and deliberate omissions. It records the real app (including the test-driven exceptions) rather than a prototype.
- **[README.md](../../README.md)** — links DESIGN.md and now uses the redesigned Home as its hero image.
- **`theme.rs`** — added Saira `SCREEN_TITLE` / `SCREEN_TITLE_NARROW`, `PANEL_TITLE`, `ITEM_TITLE` (preview/state), `FIGURE_BIG` / `FIGURE` / `FIGURE_SMALL`, `avatar_text`, and the `on_navy` marker token (amber on night, Limb Pale on daylight, so focus/attention marks stay visible on the Brand Navy Home field). Existing tone tokens are unchanged. The readability pass opened the leading floor across the shared type styles (Host 14/22, 13/20, 12/18; mono 11/16; section heads 13/18) and raised `ROW_H` to 44px, which resizes Work, Sprint backlog and Query results together.
- **`parts.rs`** — `screen_title`, `page_tab` (underline tabs with `role=tab`, counts, `a11y_selected`), neutral 2px `kind_chip` with semantic icon only, status colours reserved for genuinely blocked/failed/removed states, square Brand Navy avatars with Saira initials, quiet `icon_pill`, flat underline `picker` trigger, and quiet primary/outline/disabled behaviour. Hover is neutral everywhere: the night primary goes Snow → Limb Pale → Mist, the daylight primary stays Brand Navy with a Navy Ink press, and nothing turns amber on hover.
- **`lib.rs`** — quiet project switch with a mono `PROJECT` label and Host caption, quiet update action; rail stays the Phase-1 XT mark with a 2px current rule (following the theme).
- **Ordering and reading rhythm** — `core/home.rs`, `app/reviews.rs`, `app.rs`, `app/board.rs` and `app/query.rs` share one PR/work-item ordering rule (latest update first, §5.7 of DESIGN.md), and the shared metrics/row heights carry the roomier spacing into every screen rather than only the Inbox. Both rules are documented in DESIGN.md (§5.7 and §4.4).
- **Screens not split out below** (notices, palette, settings, keys/leave) follow the same field, pill, quiet-action and Saira rules; see the overlay section.

### 2. Home — the survey

- `glance.rs`: the Home strip is one square, hairline-bordered band: flat Brand Navy “Needs you” field, Night Band flow ledger with four rows, and the Ice/Night Band due ledger. No gradient, arcs, bars or floating cards.
- Needs-you figure in Saira (`88px` wide / `60px` narrow); “N new since …”; cause chips; `N in other projects`.
- **Survey marks are honest:** one equal-height 2px mark per waiting PR on a log time axis with ticks at 2d / 8h / 1h / now. Error marks only failing checks/conflicts; the rest use the on-navy marker. Marks that land on the same moment stack at “now”; `Time waited · N untimed` states the untimed rows.
- Strip height is 256px normally and **228px when the window is shorter than 720px**; narrow windows hide the plot and use the 60px figure so chips still fit at 125%.
- Flow: In review (ink) / To answer (marker) / Blocked (Error) / Ready (Limb), matching the Opus-approved red/amber split. Due dates: Late in Error, Today in marker, Next 7 days in ink; list rows use marker for today, Error for overdue and secondary for later.
- `dash.rs` / `facts.rs`: flat Night Band group fields with hairline headers, 16px between panels and 40px rows; every PR and work-item group plus `Waiting for others` is ordered by the subject's latest update, newest first, and the compact age shown is that update's age. The selected row is `t.chosen` + a **left-only** 2px marker; `Latest comments` and `Waiting for others` are 56px two-line rows, with the waiting title on its own full-width line and the holder (up to 200px, so “Kim Example wants changes” is readable) and age above it. Plan-gaps reasons are neutral (not amber/Error) on Home because the missing cells are marked in Error in Sprint.
- Wide windows keep the resizable two-column layout (`split-home`); narrow windows stack in one scroll. All existing keys and Home keyboard flows are unchanged.

### 3. Work

- `work.rs`: 56px page header spanning list + preview — Saira **My work**, mono count/scope/filter meta; Sync remains on the top bar. Search is an underline field; Filter is a quiet toggle with an active count; Clear is quiet.
- Filter panel: flat Night Band field, underline pickers/inputs only (Org, Type, State, Iteration, Sprint, Area, Assignee, Tags, title contains), quiet Clear all, single primary Apply (outline while running). All keys and click-without-scroll tests retained.
- `grid.rs`: flat table with no row rules, 44px rows, Saira/mono headers, Host titles, kind chip + status semantics preserved and responsive column drop order; the default order is latest `Changed` first until another column is chosen. The selected row is `t.lift` (Navy Ink night / Ice daylight) with the 2px marker on the **left** edge. Row keys are still `{org}/{id}`.
- Preview (`detail`): Night Band field. The Saira title is the single editable field (`edit-title`); the duplicate Title fact is gone. Header carries org (≥400px), `#id`, kind chip, status, rev (≥360px) and quiet Open. Facts are 34px-min hairline rows; Description/Acceptance use Saira heads with 10px block gaps and 14px after their closing rule; footer only shows pending/problem text when relevant, with quiet Delete at ≥400px, quiet More below 400px, and `Review changes` outline/disabled when clean and primary when actionable.
- Shared fixes: `more_menu` and parent `Open` are quiet; `blocks` headings use `section_title`; disabled Review/Apply/Review-confirm controls use outline disabled.
- Sync footer merges loaded orgs, filter summary and count; Retry is quiet. Review dialog: flat Field / Old / New diff grid with `diff_grounds` tints, word highlights, hairline rules and the existing `change-state` / `change-remaining` strings; `changes.rs` remains the pure diff algorithm.
- All work suites pass, including the exact `CHANGED`/`MISSING` and missing-plan labels at 125%.

### 4. Work item detail and prose

- `item.rs`: Saira `#id` route tag in `t.marker` beside the mixed-case Saira page title; quiet back/trail icon actions; kind chip, semantic status, square avatar assignee, mono changed/rev. Static Item facts now sit in the shared hairline side field; Children and Links are lists at the bottom with quiet actions.
- Sections use Saira heads + hairlines without double rules; comments/history are hairline lists with square avatars, mono times, and quiet Edit/Delete/Open; Attach files, Paste a screenshot and Add comment are quiet secondary actions; editing a comment offers primary `Save comment`, quiet/disabled while blank.
- `text.rs`: Markdown prose keeps Host body; headings become display-uppercase Saira section titles with hairline rules (source untouched); square hairline code blocks in Martian Mono, square tables, tightened lists/quotes/links. The composer toolbar is flat quiet text with a 2px marker underline for the active mark.
- `choose.rs`: people/tag pickers use quiet underline triggers, square avatar menu options and hairline tag chips; keys/labels/roles kept.
- Empty sections stay compact (`No text.`, `No comments.`, `No files.`, `No history.`); read-only/demo/error states keep edit/delete hidden or disabled with reasons.

### 5. PR inbox, review, Files and dialogs

- `inbox.rs`: Saira **Pull requests** title + meta inside `inbox-head`; underline `Mine / Active / Completed` tabs with counts; quiet underline repository/contributor/status triggers and search; flat Night Band list sorted newest-updated first in every tab/search/filter, with **80px** rows and fixed right columns for thread state and Updated. Every row now leads its title line with the shared status pill (Active / Draft / Auto-complete / Completed / Abandoned), backed by the faint row tint and `help`/aria. Each row is a three-line block beside the 36px author avatar separated by 6px gaps: the small mono place label at the top (`org / repo !id into target`, with source → target tooltip), then the pill + title, then the author · main-contributor line (the place no longer trails the subtitle). Mine still shows the author; contributor avatars remain only when known. The title carries its full text as a tooltip. The toolbar stays one row at 1100×640@100% and wraps below ~900 logical width; in the smallest window at 125% the right-hand cells compact (vote dot, conflict icon, comments icon + open count, Updated without its prefix) so the pill and title fit. `feedback_016`'s old "no status tags" assertion was updated to require the visible badge.
- `review.rs`: review header keeps the route/title unit, Saira title, branches, conflict warning; its meta row now starts with the shared status pill so the PR's state is visible on Files and Activity too; underline page tabs; Vote, Unified/Split are quiet/outlined controls above the tab hairline. Disabled Submit review is an outline pill. The header layout was rechecked at 100/110/125% with the pill present. Overview uses flat fields, Saira section heads, a Night Band Reviewers field, a conflict callout with only the 2px Error left rule, and one-row thread headers (file/line + status + Resolve/Status) while preserving the 2px thread cards and reply hierarchy.
- Files: flat compare bar, underline pickers, quiet changes-since control; adaptive tree header — full `FILES` + read count + `Unread` checkbox at wide panes, compact `FILES n/m` and shortened label or icon-only checkbox at tight widths, plus the hide-files icon; selected file has a 2px marker left rule; diff rows keep Martian Mono, diff grounds, split/unified and all keys. This fixed the four Files-header test failures at 100/110/125% and the hide-files click path.
- `pull.rs`: flat PR state line and admin actions (draft/publish quiet; Abandon quiet danger; Reactivate and Complete outline); directly below it is the always-visible Auto-complete row with the `On` / `Off` / `Not available` state chip, the setter/check-conflict helper and the `Turn on` / `Turn off` control (disabled on drafts, absent read-only, explained on completed/abandoned PRs). Flat Reviewers ledger, quiet link/unlink/open actions, flat conflict panel, quiet compare/discard controls; merge/new-PR/create-review dialogs use underline fields and quiet Cancel/Close with one primary decision. `parts::PrPhase` / `pr_badge` and the `AUTO` / `DRAFT` glyphs keep the Inbox and review status mapping identical; demo overviews now carry the PR's real status and auto-complete flag, and new `pr-draft-overview`, `pr-auto-complete`, `pr-completed` and `pr-abandoned` scenes cover the states.

### 6. Sprint and Query

- `sprint.rs`: Saira **Sprint** title integrated with quiet underline team/sprint pickers and quiet arrow icon actions; underline Backlog / Taskboard tabs; compact totals strip (Saira figures, mono hours, quiet missing-plan count); flat 44px backlog table with no row rules whose roots and siblings are ordered newest-changed first while children stay under their parent; taskboard lanes on canvas with Saira lane headers/counts and separate hairline-outlined cards, each card ordered newest-changed first within its lane (selected card has chosen fill + 1px marker outline; drag-over lane gets a 2px marker edge); card padding 14px, 10px internal gap and 12px between cards; one merged taskboard footer. Existing drag, keys, missing-plan and error-state contracts hold.
- `query.rs`: Saira **Query** title in the first toolbar row beside the name field; underline saved-query search, flat Night Band saved pane with 2px selected marker; hairline clause rows with quiet And/Or, underline field/operator/value triggers, quiet remove/parens; quiet Add row, Save on this Mac, New query, Edit query; Run is the single primary pill (outline when running/disabled). `Flat list / Tree` and `Rows / WIQL text` are compact pill segmented controls per Opus's note (not page tabs). Results default to newest `Changed` first (roots and siblings for a tree query) until another column is sorted; 44px rows and taller query/clause rows absorb the roomier type. Collapsed summary/Edit, count/footer, saved-tree selection and rerun behaviour are unchanged.

### 7. Accounts, Settings, palette and overlays

- `accounts.rs`: compact single-row header — Saira **Accounts** with Host count inline, quiet Settings/Import, primary Add (outline while busy). **Projects** is one flat Night Band ledger with underline route pickers (≥190px), quiet Confirm and quiet danger Remove. **Accounts and PATs** is one flat Night Band ledger of hairline-divided account records (not stacked cards): square avatar, email on org, mono PAT/last-check data, quiet Check again / Replace PAT / Add project / Disable, quiet danger Remove, and a 4-column Project / Work items / Code / Build access ledger; findings/remediation appear once per account inline. Add-account flow uses flat fields and a step ledger with quiet Back/Cancel, a loading mark and primary Next/Save. The 125% drop-button overflow is fixed.
- `settings.rs`: Saira section heads; Theme and Text size as compact rows of pills (one per choice); square marker/hairline checkboxes for notifications; quiet Check for updates/Open release and mono version.
- `palette.rs`: 16px Host input on an underline field, hairline rows with 2px left marker + chosen tint, mono Screen/Command meta, Saira `No results`; responsive list cap keeps the palette inside 1100×640 at 125%.
- `create.rs`, `send.rs`, `many.rs`, `notices.rs`: flat underline pickers/fields, Saira section heads, quiet secondary actions, dynamic outline/primary states, flat danger bands, square toast, and the existing dialog keys, `never_enter`, autofocus, change-state text and write-safety rules. `parts::picker` is shared across these dialogs.

---

## Verification

### Final full run

```
CARGO_INCREMENTAL=0 cargo test --workspace --no-fail-fast
```

**Exit 0 — 558 passed, 0 failed** across 55 test targets + 3 doc-test targets. Full log: [tests.log](tests.log).

| Suite | Result | Covers |
|---|---|---|
| `layout_014` | 28/28 | Home hero at 80/100/110/125%, Inbox bar, Query collapse, Accounts alignment and 125%, Review header + status badge 100/110/125%, automatic status/auto-complete controls at 100/125%, Sprint header, Work columns at 125%, missing plan, splits, focus |
| `design` | 8/8 | contrast in both themes, no amber text/line on daylight, amber budget on night, code contrast, a11y audit over all scenes, dialog fit at 1100×640, text-window containment, 10k-row filter timing |
| `home` | 20/20 | needs-you counts, chips, rows, selection, keyboard, comments, due items, progress, empty/read states |
| `night_ascent` | 7/7 | rail mark/rule, header/title at 100–125%, underline tabs, sections/hairlines, long-title tooltip, quiet-vs-decision actions |
| `ordering` | 5/5 | newest-updated PRs in every Inbox tab/search/typed IDs, default Work order, Sprint backlog/siblings and taskboard lanes, Query results, Home groups and Waiting for others |
| `layout` | 19/19 | Files tree hide/show, split panes, PR modes, list completeness |
| `item` | 16/16 | item header/meta, sections, comments, pickers, edit/read-only, attachments, errors |
| `screens` | 27/27 | rail text, every screen dispatch, empty/error/loading, filters, keybindings |
| `flows` | 37/37 | keyboard, comments, submit, keys, project switch, marks, account flows |
| `pulls` | 15/15 | PR flows, filters, inbox, review, auto-complete on/off, abandoned/completed/draft status states |
| `accounts` | 14/14 | accounts, PATs, flows, import, remove, route pickers |
| `feedback_015` … `feedback_022` | 71/71 | UI contract, row heights, PR statuses, conflicts, drafts, replies, focus rings, responsive layouts |
| Remaining targets | 289/289 | CLI/core/platform/UI lib, writes, sync, update, speed, live, etc. |

The first full run after the pause had **5 failures** — four in the PR Files tree header (overflow at 100/110/125% that also pushed the hide-files control out of its hit area) and one Accounts drop-button row outside its list at 125%. Both root causes were fixed and re-verified. The ordering follow-up surfaced two expectation changes (a core Home tie-break test and the typed-URL order in `speed.rs`) and the spacing pass pushed two below-the-fold controls out of click range until those tests scrolled them into view; all were fixed before the final green run above.

**Test changes are limited to the user-requested follow-ups:** the redesign pass itself changed no tests (548 tests; `night_ascent.rs` was already present from the Phase-1 pass). The ordering follow-up updated the order-specific assertions in `layout.rs`, `feedback_016.rs` and `speed.rs` and added `ordering.rs` (5 tests), moving the suite to 553 across 55 targets. The readability pass added `scroll_into_view` before the now-below-the-fold clicks in `home.rs` and `item.rs`; `layout_014` and `design` passed unchanged after the spacing increase. The status/auto-complete follow-up deliberately inverted `feedback_016`'s old "no status tags" assertion to require the visible pill, extended the `pulls.rs` auto-complete and abandon tests with On/Off and status-badge checks, added completed and draft state tests there, extended the review-header layout test with the badge, and added a status/auto-complete fit test — moving the suite to 556 across 55 targets (558 after merging `main`'s two update-action tests).

### Screenshot capture

All final `after/` shots were recaptured from the final tree after the hover and status/auto-complete passes (`cargo build -p xtstack-app`, then `--scene … --theme dark|light --size 1440x900|1100x640 --settle --snap …`); the log is [capture.log](capture.log). Before shots came from the pre-redesign binary in `/tmp/xtstack-before-all`. Settings/palette/Accounts 125% geometry are checked headlessly because the snapshot CLI has no text-scale flag.

### Reproduce

```sh
cargo test --workspace --no-fail-fast
cargo build -p xtstack-app
./target/debug/xtstack-gui --scene home --theme dark --size 1440x900 --settle --snap /tmp/home.png
```

---

## Design decisions, exceptions and remaining notes

- **Inbox rows keep the author on Mine** because `feedback_015` requires the author in row text, and the row height stays above its ≥64px contract; after the readability pass the rows are **80px** with 6px text gaps. The 48px/64px density suggestions from the earlier review could not override the test floor; Opus accepted the author retention, and fixed right columns, quieter chrome and the one-row 1100px toolbar are in place.
- **Inbox place label (post-review user tweak):** `org / repo !id into target` now sits at the top of each row as a small mono label, with the title in the middle and author/contributor below; the place no longer trails the subtitle. All suites and the full workspace rerun passed after this change ([tests.log](tests.log)); the `after/inbox-*` screenshots are recaptured.
- **PR status is never hidden (post-review user fix):** A pull request's ADO lifecycle (`Active`, `Draft`, `Auto-complete`, `Completed`, `Abandoned`) is a status pill at the start of the review header meta row and at the start of every Inbox row title. The Overview's Auto-complete row states `On`, `Off` or `Not available` explicitly; the previous UI only drew a chip when auto-complete was on, so absence was ambiguous. Active writable PRs get `Turn on` / `Turn off`; turning on still opens the merge-options dialog and then the write preview, and turning off opens the cancel preview. Completed PRs cannot be auto-completed or abandoned in ADO, so the page says that instead of hiding the controls silently; abandoned PRs show `Abandoned` and `Reactivate`. Drafts show `Turn on` disabled with "Publish this draft before setting auto-complete." The Inbox deliberately keeps its three tabs (no Abandoned tab — §8.5/tests), so after leaving an abandoned PR's page it is not listed again; the Review page stays open after abandoning so `Reactivate` is immediately reachable.
- **Newest-updated ordering (§5.7)** is the system-wide default for PR and work-item lists, including after filters/search/typed IDs. A user's column sort on Work or Query still overrides it while active; purpose-built lists (due dates, comments, threads, files, reviewers) keep their semantic order.
- **Reading rhythm (§4.4)** is intentionally roomier: fewer rows fit in the first viewport than before, and regions scroll. Do not collapse leading or row heights back to fit more rows; the extra space is what this pass was asked to fix.
- **Query's Flat/Tree and Rows/WIQL stay pill segmented controls;** Sprint Backlog/Taskboard, Inbox Mine/Active/Completed and PR Overview/Files/Activity are underline tabs. Opus specifically asked not to turn view toggles into tabs.
- **8px Saira initials** on 18–24px square avatars are the only sub-10px text; the 10px floor applies to Martian Mono labels/keycaps, and the full name always sits beside the avatar.
- **125% text is verified by `layout_014` / `design`** (1100×640, every scene, both themes) rather than by scaled PNGs, because the snapshot CLI lacks a text-scale flag.
- **Home at 1100 / short windows** hides the survey plot and uses the 60px figure; the strip drops from 256 to 228px below 720px height so wrapped chips remain inside at 125%.
- **Work preview at 340px** (default at 1100×640) hides `org` and `rev` in the preview header to avoid overflow; the table row still shows org and the facts include the full data. They return at ≥360/400px.
- **`changes.rs`** is only the pure diff algorithm; the review-diff rendering lives in `work.rs`.
- **No fabricated data:** no review score, merge threshold, evidence contact sheet, grouping of commits/pushes into a fake timeline, or fake read ticks; Activity remains three truthful ledgers, and the PR thread/composer hierarchy is preserved.
- **Non-blocking notes Opus left for "Later"** (not shipped, recorded honestly): Work's near-empty account strip below the list/footer and count repeated in header and footer; a few quiet-disabled actions (`Add comment`, `Clear all`) still read faint; a few close hairline pairs remain on Accounts/Item/Work; and at 1440 some long PR titles still truncate in the left Home groups (they fit at 1100 where detail columns are hidden). His "Now" notes were fixed (Home title width, two-line Waiting rows with full holder, neutral Plan-gaps dot, left-only selection markers), and the palette last-row clipping was resolved by raising its list cap to whole rows during the spacing pass.
- **DESIGN.md corrections applied after Opus's reviews:** `v` marks a file read / `V` marks unread and the Vote menu is Tab + 1–5; Item page title is `SCREEN_TITLE`, preview/state uses `ITEM_TITLE`; canvas tables select with `t.lift` and have no row rules; selected taskboard card has a 1px marker outline; Settings uses separate pills and Accounts count is Host; Add comment is quiet, Save comment is quiet-disabled when blank; Cancel is outline in Review changes/Delete/Errors; keycaps are filled; inline fields put labels on the left; PR admin actions are quiet except Complete; avatar initials stay at 8–9px on 18–24px squares. The follow-ups also updated DESIGN.md with §5.7 (ordering), §4.4 (reading rhythm), the No-Amber-Hover Rule, the new type/row metrics, and the 80px Inbox rows.
