# Opus 5.6 — interactive review, verbatim

Model: `claude-opus-5-6` in an interactive Claude Code session (spawned in Rex `rune-night-ascent`, not `claude -p`).

## 1. Phase 1 plan

**Build (a) now: rail, header and thread cards.** I read the code and tests but ran nothing.

### 1. Scope
- `feedback_016.rs:243` and `:255` assert that Overview has no `pr-checks`. Builds live in Activity on purpose.
- `layout_014.rs` limits `pr-sidebar` to 200-260px, too slim for the prototype ledger.
- The header gives most of the visual gain. For the sidebar, only restyle Reviewers as a hairline field. Put the ledger in its own pass.

### 2. Header
Use one two-row structure at all widths. The current `narrow` branch is the base.

```text
review-head (col)
  row 1: back | pr-route "#559" + pr-title
              | pr-meta
              | pr-branches
              | pr-conflicts (if any)
  row 2: pr-page tabs | show_files | spacer | diff-mode | vote
```

- **Tabs:** move them to the underline row. Keep `pr-page`, `page-overview`, `page-files` and `page-activity`.
- **Vote:** keep it in `review-head`, at the right of row 2. The footer already holds the account, changed chip, Show all, Next and Submit. Two `layout_014` tests require vote inside the head.
- **Tests:** no `layout_014` assertion needs to change. Add one: `pr-route` is inside the head and does not overlap `pr-title`, at 1100x640 and 100/110/125%.
- **Row 2:** keep `flex_wrap`. "Approved with suggestions" plus the Files controls can wrap at 125%.
- **Title:** Saira 24px, or 20px when narrow, mixed case, one line, truncated, with the full title in `.help()`. Give `pr-route` no shrink, and give `pr-title` `w(0).grow(1).min_w(0)`.
- **Metadata:** remove the PR number from `pr-meta`, because the route tag shows it. Keep the creator there (`feedback_016`).

### 3. Traps
- **XT mark shape:** `Icon.view` is one square number, but the source viewBox is `0 30 294 162`. Use `view: 294.0` and wrap the paths in `<g transform="translate(0 36)">`.
- **XT mark colour:** Rune supports mixed fixed colours and `currentColor`. On light, use `icon_one_color` with Brand Navy. `design.rs` checks element colours, so it will not catch amber inside an SVG.
- **XT mark a11y:** make it `a11y_hidden`, not focusable, with no text. `screens.rs:43` checks the exact rail text.
- **Rail rule:** use an absolute 2px child filled with `t.marker`, so the icons do not move. Never use `AMBER` directly. Keep `a11y_selected`; colour cannot be the only signal. Keep the 144/48px widths and the toggle, because tests fix both.
- **Saira:** build the style with `saira()`, which already sets `'wdth' 125`. The font file is a Latin subset, so check a Vietnamese title for mixed fallback glyphs.
- **Route tag:** use `t.marker`: amber on dark, navy on light.
- **Tabs:** `SegmentedControl` takes its look from the shared kit, so a global change also restyles Inbox and Query. If you build custom tabs, keep the roles, selected state, focus and any arrow-key behaviour of the current control. I did not confirm its arrow keys.
- **Contrast test:** it treats `on_fill` text under `/pr-page/` as sitting on a white pill. Use `t.ink` for the active tab and `t.second` for the others.

### 4. What I will check first
The **`#559` and title line**: shared baseline, clear gap, and a title that dominates without crowding the metadata. If that line looks like two separate labels, fix it before the thread cards.

**Next:** build row 1 only, then send dark 1600x1000 and light 1100x640 at 125%, both with a long title.

---

## 2. Review of the real-app screenshots

**Ship this pass after the three small bugs below.**

**1. Verdict**
- The `#559` and title line works. It reads as one unit, the title dominates, and the navy tag holds up on light.
- The header and rail now look like XionTech. Below the tabs, the screen still looks generic, because about 15 outlined uppercase pills compete with the content.

**2. Highest-impact fixes**
1. **Quiet the secondary buttons (now).** Use Host Grotesk sentence case with no outline for Edit, Open, Unlink, Remove, Status and Reply. Keep the outline for Vote, Resolve, Comment and the PR state actions. Add a new `Look` so other screens do not change.
2. **Compress the thread header (next pass).** Put file and line, status, Resolve and Status on one row, with the actions at the right. Each card gets one row shorter, and the comment becomes the first thing you read.

**3. Visual bugs**
- **Double hairlines:** the last row's rule and the next section's rule are about 8px apart in Activity. The same happens below the work-item link field, and Activity's first rule repeats the header rule. Remove the last row's border and the first section's rule.
- **Floating tab rule:** the active underline stops about 4px above the header hairline. Make it sit on the hairline.
- **Amber on light:** the light XT mark still has an amber stroke. Use `icon_one_color` with Brand Navy, or record the logo as an explicit exception.

**Next:** fix the three bugs, then send Overview and Files at 1100x640, 125%, with a long title. These shots do not test truncation or row wrapping.

---

## 3. Final verdict after fixes

**Ship it. I see no blocking fix.** The three bugs are closed, and I accept the logo exception. The quiet buttons let the content lead. The long-title case rests on your test, because these shots use the short title.

Next pass, in this order:
1. **Quiet button alignment:** the hidden pill padding insets Reply, Edit, Unlink and Remove by about 14px. Align their text to the column edges, and keep the hit area.
2. **Vote and Unified/Split:** they now sit about 1px above the header rule. Add 4px below them, but keep the tab underline on the rule.
3. **Thread header:** put it on one row.

---

