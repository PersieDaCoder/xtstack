# Rune Phase 1 — Night Ascent starts landing in the real app

**Date:** 29 Dec 2026 · **Branch:** `fix/comment-pictures` (uncommitted, as before) · **Design:** [PR 8803 Night Ascent redesign](../pr-8803-redesign/README.md)

Phase 1 is in the Rune app. The pull request screen now opens with the XionTech mark and an amber route tag, a Saira title, underline page tabs, Saira section heads, a hairline survey layout and a Night Band reviewer field. The review workflow is the same, keys are preserved, and the whole workspace test suite passes.

I followed **Opus 5.6** (interactive Claude session in Rex, `claude-opus-5-6` — not `claude -p`) on the scope; Fable was stopped at your request. Opus's full replies are in [opus-5.6-review.md](opus-5.6-review.md). His final verdict after the fixes:

> **"Ship it. I see no blocking fix.** The three bugs are closed, and I accept the logo exception. The quiet buttons let the content lead. The long-title case rests on your test, because these shots use the short title."

---

## Before → after

| Before | After |
|---|---|
| ![Before: PR overview](before-pr-overview.png) | ![After: PR overview, dark](after-pr-overview-dark.png) |
| Host Grotesk title, segmented tab pills, Vote in the header, outlined pills everywhere | Saira route tag + mixed-case title, underline tabs, quiet secondary actions, Saira section heads, hairlines, XT rail |

More evidence:

| View | File |
|---|---|
| Overview, dark, 1600×1000 | [after-pr-overview-dark.png](after-pr-overview-dark.png) |
| Overview, daylight, 1440×900 | [after-pr-overview-light.png](after-pr-overview-light.png) |
| Activity, dark, 1600×1000 | [after-pr-activity-dark.png](after-pr-activity-dark.png) |
| Files, dark, 1600×1000 | [after-pr-files-dark.png](after-pr-files-dark.png) |
| PR list / rail, dark, 1440×900 | [after-inbox-dark.png](after-inbox-dark.png) |
| Overview, 1100×640 (100%) | [after-pr-overview-1100x640.png](after-pr-overview-1100x640.png) |
| Files, 1100×640 (100%) | [after-pr-files-1100x640.png](after-pr-files-1100x640.png) |
| Before | [before-pr-overview.png](before-pr-overview.png) · [before-pr-activity.png](before-pr-activity.png) |

Scenes in the shots are the demo data (`pr-overview`, `pr-activity`, `review`, `inbox`) at 2× pixel density. The live PR 8803 uses the same screens.

---

## What changed in the app

### 1. Type & voice

- **`theme.rs`** — added `PR_ROUTE` / `PR_ROUTE_NARROW` (Saira 800, 30/24px, 125% width), `PR_TITLE` / `PR_TITLE_NARROW` (Saira 760, 24/20px), `SECTION_TITLE` (Saira 700, 13px uppercase tracking), and the `saira_w` helper. Existing `tone` values and all previous type styles are untouched.
- **PR header (`review.rs`)** — the title block is now one unit:
  - `pr-route`: `#<id>` in Saira at the route size, coloured `t.marker` (amber `#F8C000` on night, Brand Navy on daylight — never amber text on light).
  - `pr-title`: the real title in **mixed-case Saira**, 24px on wide windows / 20px under 1300. One line, truncated, with the full title in the tooltip (`help`).
  - `pr-meta`: creator + org / repo (the PR id moved out of the meta line because the route tag carries it; key and creator kept).
  - `pr-branches`: the existing `target ← source` line stays in the title block with the same key and text.
  - `pr-conflicts`: unchanged behaviour and keys; still in the header on conflicts.
- **Section heads (`pull.rs`, `review.rs`)** — `section_title()` / `SECTION_TITLE` replace the mono labels for Description, Work items, Comments, Builders/Pushes/Commits, Reviewers and "Title and description". Saira uppercase at 13px, `#fff` in dark, Navy Ink in light.

### 2. Header, tabs and rail

- **Two-row header at every width** (the old `narrow` branch is gone):
  - Row 1: back button · `pr-route` + `pr-title` / meta / branches / conflicts.
  - Row 2: underline page tabs · optional Files controls · spacer · Unified/Split (Files only) · Vote.
  - Vote stays in `review-head` in this phase, so the existing review tests and keyboard flow are unchanged.
  - The active tab is a 2px `t.marker` rule, flush with the header hairline. Keys stay `pr-page`, `page-overview`, `page-files`, `page-activity`, with `role="tab"`, `aria-selected`, focusable and click/keyboard activation. Counts show after `Files` / `Activity` when known.
- **Rail (`lib.rs`)** — the XT mark (traced from `xt-landing-page/src/data/site.ts`) is at the top of the rail, decorative, `a11y_hidden`, never focusable and with no text, so the rail's accessible text stays exactly `home, work, prs, sprint, query, collapse, settings`. The active screen gets a 2px left rule in `t.marker` instead of a filled tile; in daylight that rule is Brand Navy, not amber. Widths stay 144 / 48 and the collapse toggle still works.

### 3. Overview surface

- **Hairline survey layout** — the main column has a hairline before Description, between Description and Work items, and the top rule matches the Reviewers field. The rule after the work-item link field was removed after Opus caught a double hairline (the field's own underline plus the section rule).
- **Reviewers is a Night Band field** — square corners, 1px hairline, 12px horizontal / 10px vertical padding, full sidebar width (`pr-reviewers` still measures exactly `pr-sidebar`, so the layout tests did not change). The sidebar stays 252/220px wide; the full Checks/Details ledger is the next pass (it needs a model/layout decision because `feedback_016` forbids `pr-checks` on Overview and the sidebar contract is 200–260px).
- **Quiet secondary actions** — new `Look::Quiet` in `parts.rs`: Host Grotesk 13px/500, sentence case, no outline, a subtle cell tint on hover. Applied to Edit, Remove, Open, Unlink, Link, Status, Reply, Changes since, Add optional / Add required. Decision pills keep their outlined look: Resolve/Reactivate, Comment on pull request, Vote, Submit review, Mark as read, and the PR state actions (Mark as draft / Abandon / Auto-complete / Complete).
- **Spacing** — section gaps are 8–10px and thread blocks are one step tighter, so the first reply and its composer still fit in a 1440×900 window.

### 4. Activity / Files / Inbox

- Activity's Builds / Pushes / Commits keep their keys and content, now with Saira section titles and single hairlines. **The Activity timeline, merge of pushes+commits and "new since your review" marker are deferred to Phase 4.**
- Files inherits the new header/tabs/rail and remains the existing Rune workbench (`tree-pane`, `diff-pane`, `diff-mode`, compare bar); the prototype's compare toolbar, tree ticks and diff restyle are deferred to Phase 3.
- Inbox inherits the new rail mark/rule and is otherwise untouched.

### 5. The XT mark's amber, on purpose

`design::amber_is_never_text_or_a_line_on_light` checks text/rule/fill colours. The XT mark is an SVG icon whose navy parts follow `currentColor` and whose check-swoosh is the fixed brand amber `#F8C000` — exactly as `DESIGN.md` specifies: *"The navy parts use currentColor, so the mark goes white on night and navy on snow. The amber never changes."* Opus flagged it; I kept it and record it here as an explicit logo exception, not UI amber. On daylight the active rail rule, route tag, tab rule and links are all Brand Navy.

---

## Tests

**Full workspace:** `CARGO_INCREMENTAL=0 cargo test --workspace --no-fail-fast` → **exit 0**, **548 passed** across 57 test targets (including doc tests). No existing test was modified in this pass.

| Suite | Result |
|---|---|
| `night_ascent` (new) | **7 / 7** |
| `design` (contrast, amber-on-light, amber budget, a11y audit, all scenes) | 8 / 8 |
| `layout_014` (PR header at 100/110/125%, layouts, dialogs) | 27 / 27 |
| `feedback_016` (PR layout/tabs/activity) | 9 / 9 |
| `feedback_017` (conflicts, narrow windows, larger text) | 10 / 10 |
| `feedback_021` (reply hierarchy) | 7 / 7 |
| `feedback_022` (focus ring) | 4 / 4 |
| `flows` (review, comments, submit, keys) | 37 / 37 |
| `pulls` (PR flows) | 13 / 13 |
| `screens` (rail text, screens) | 27 / 27 |

**New tests — `crates/xtstack-ui/tests/night_ascent.rs`:**

1. `rail_carries_the_xt_mark_and_a_marker_rule` — XT mark inside the rail; a 2px `tone.marker` rule in the active cell in both themes; rail accessible text unchanged.
2. `a_collapsed_rail_keeps_its_mark_without_text` — collapsing to 48px keeps the mark, drops text.
3. `review_header_carries_a_route_tag_and_saira_title_without_overlap` — at 1100×640, 100/110/125% in both themes: `#<id>` route, title within the head and >220px wide, no overlap, marker-coloured route (never amber on light), ink-coloured title, no overflow.
4. `review_pages_are_underline_tabs_with_the_same_keys` — tablist/tab roles, labels, inside the tab row; page switching keeps `pr-page`/`page-*`.
5. `overview_sections_use_the_night_ascent_section_voice_and_keep_their_rules` — Comments heading/count, square hairline Reviewers field, Description stays in the main column.
6. `a_long_title_truncates_inside_the_header_and_keeps_its_full_tooltip` — a 150-character title at 1100×640 @125% in both themes, full title in `help`, no overflow.
7. `secondary_actions_are_quiet_text_while_decisions_keep_their_pill_outline` — Reply/Status use `t.second`; Resolve and Comment keep `t.ink`.

Run just the new tests:

```sh
cargo test -p xtstack-ui --test night_ascent
```

Snapshot commands used for the evidence:

```sh
cargo build -p xtstack-app
./target/debug/xtstack-gui --scene pr-overview --theme dark --size 1600x1000 --settle --snap reports/rune-phase-1/after-pr-overview-dark.png
./target/debug/xtstack-gui --scene pr-overview --theme light --size 1440x900 --settle --snap reports/rune-phase-1/after-pr-overview-light.png
./target/debug/xtstack-gui --scene pr-activity --theme dark --size 1600x1000 --settle --snap reports/rune-phase-1/after-pr-activity-dark.png
./target/debug/xtstack-gui --scene review --theme dark --size 1600x1000 --settle --snap reports/rune-phase-1/after-pr-files-dark.png
./target/debug/xtstack-gui --scene inbox --theme dark --size 1440x900 --settle --snap reports/rune-phase-1/after-inbox-dark.png
```

---

## What Opus 5.6 reviewed, and what we changed

1. **Plan** — build the rail, review header and thread cards; keep `pr-*` keys and layout contracts; avoid Overview content changes because `feedback_016` asserts no `pr-checks` in Overview and the sidebar must remain 200–260px. Defer the score ruler, dawn, Files workbench and daylight redesign.
2. **Screenshot review** — "The `#559` and title line works. It reads as one unit, the title dominates, and the navy tag holds up on light. The header and rail now look like XionTech. Below the tabs, the screen still looks generic, because about 15 outlined uppercase pills compete with the content." Fixes requested: quiet secondary actions; compress thread header; double hairlines; floating tab rule; light XT mark amber.
3. **After fixes** — "**Ship it. I see no blocking fix.**"

Implemented now: quiet actions, Activity/Work-items hairlines, tab rule flush, long-title tests. Deferred to next pass (Opus's list):
- align quiet-action text to the column edges (the Button still carries its 14px pill padding, so Reply/Edit/Unlink/Remove are visually inset by ~14px; keep the hit area while aligning the ink);
- give Vote and Unified/Split 4px below the tab underline so they do not sit 1px above the rule;
- put the thread header (file/line + status + Resolve/Status actions) on one row.

---

## Deferred to Phase 2–5

- **Phase 2 — Overview content:** move the state line into header status chips + an overflow menu (admin actions); review card with score ruler/rider (needs a real score field or structured review parsing); evidence thread with counts/preview labels; inline composer and folded description. The friendly admin actions (`pr-draft`, `pr-abandon`, `pr-auto-set`, `pr-auto-cancel`, `pr-complete`, `pr-reactivate`) need to move into the overflow menu and their tests updated when that lands.
- **Phase 3 — Files:** compare toolbar, grouped file tree with read ticks, diff header, syntax palette, split wrapping, line `+` affordance. Current Files workbench is unchanged beyond the shared header/rail.
- **Phase 4 — Activity:** timeline grouping pushes under dates and commits under pushes; "You reviewed push 2" diamond; "New since your review"; Checks/Reviewers rail.
- **Phase 5 — Polish:** header compaction on scroll, sticky rail without nested-scroll caveats, quiet-action alignment, daylight logo note, keyboard map, a11y/contrast audit, final evidence.

The design direction, screenshots and full rationale remain in [reports/pr-8803-redesign/README.md](../pr-8803-redesign/README.md). Its "Status" note is updated to point here.

---

## Files changed in this pass

| File | Change |
|---|---|
| `crates/xtstack-ui/src/theme.rs` | Saira PR route/title/section styles, `saira_w` |
| `crates/xtstack-ui/src/icons.rs` | `XT_MARK` from the landing page |
| `crates/xtstack-ui/src/parts.rs` | `section_title()`, `Look::Quiet` |
| `crates/xtstack-ui/src/lib.rs` | XT mark at rail top, 2px `t.marker` active rule |
| `crates/xtstack-ui/src/review.rs` | two-row header, Saira route/title, underline tabs, Saira comments head, quiet actions/spacing |
| `crates/xtstack-ui/src/pull.rs` | Saira section titles, Overview hairlines, Reviewers Night Band field, quiet actions |
| `crates/xtstack-ui/tests/night_ascent.rs` | 7 new regression tests |
| `reports/rune-phase-1/**` | before/after screenshots, Opus 5.6 review, this report |

No commit was made. All earlier uncommitted work on `fix/comment-pictures` is preserved.
