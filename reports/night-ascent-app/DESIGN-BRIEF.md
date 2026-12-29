# Whole-app Night Ascent redesign — working brief for implementation agents

This file is the shared contract for the app-wide redesign. The final user-facing source of truth will be `DESIGN.md` at the repo root. Read `../xt-landing-page/DESIGN.md` (Night Ascent grammar), `reports/pr-8803-redesign/README.md` and `reports/rune-phase-1/README.md` first. Do not edit this brief, shared core files, remaining test files, or any file outside your assigned scope without messaging the lead.

## The direction

XTStack is the working instrument of XionTech's **Night Ascent**. The landing page is a climb; the app is the survey bench at the top of it: flat Night fields, 1px hairlines, exact type, and one amber reading for **you / now / new**. Nothing decorates the work. The mountain stays in the mark, the survey rules, the rider diamond and the typography — never in wallpaper, gradients, glass or shadows.

Core rules for every screen:
- **Surfaces:** Night canvas `t.canvas`, Night Band fields `t.panel`, lifts `t.lift`; daylight Snow canvas, Ice fields, Snow lifts. Square corners (radius 0 unless a 2px chip or 999px pill). 1px hairlines (`t.hairline`) separate; no shadows, no gradients, no glass, no blur, no glow.
- **Typography:** Saira 125% carries page titles (`screen_title` / `SCREEN_TITLE`), route tags (`PR_ROUTE`), work-item titles (`ITEM_TITLE`), section heads (`section_title` / `SECTION_TITLE`, uppercase 13px), and all figures (`FIGURE*`). Host Grotesk carries prose, row titles, names, descriptions, quiet actions. Martian Mono carries machine data, labels, status codes, counts, paths, buttons (`label`, `DATA`, `MICRO`, `BUTTON`) with a **10px floor**. Never uppercase user content, titles or prose. Titles are mixed case; only short section heads and mono labels are uppercase.
- **Amber:** only `t.marker` (amber on night, Brand Navy on daylight). Use it for the current route/active rule, current selection, focus/hover responses, and "new/needs you" signals. Never raw `AMBER` in text/lines/fills on light; never use amber for generic decoration, warnings, or large fills. Errors use `t.danger`. Success/additions use `t.active_dot`/Limb; green never returns to chrome.
- **Controls:** pills for actual buttons. Secondary actions (Edit, Open, Remove, Clear, Expand, Filters, Close, Show all, etc.) use `Look::Quiet` (Host Grotesk sentence case, no outline). Decision pills keep `Look::Outline`/`Look::Primary` (mono uppercase, pill). One primary filled pill per region. Fields are flat: one bottom hairline (`field(k, focused, input)`) or a hairline underline trigger; no boxed fields. Focus is 2px `t.marker`; hover is a cell tint. Disabled is readable, never a grey filled pill.
- **Tabs:** page-level tabs are underline tabs using `parts::page_tab(k, key, name, count, on)` inside a `role("tablist")` row: 30px high, 2px `t.marker` rule on the active tab, flush with the hairline below. Keep existing keys and `role=tab`/a11y_selected. Compact in-content toggles (Unified/Split) may stay pill segmented controls.
- **Status:** neutral 2px chips / mono data. Kind chips are neutral 2px hairline chips with a semantic icon; status uses icon + ink (danger only for blocked/removed/failed). No rainbow boxes. Avatars are square Brand Navy with Saira initials (already changed in `parts.rs`).
- **Figures:** use Saira (`FIGURE*`) for dashboard numbers and key counts; no giant Host Grotesk light figures. Prefer hairlines, rules, survey marks and ticks over rounded cards or floating panels.
- **Motion:** hover/press 160ms ease; focus immediate; active rule may grow; no looping decoration. Reduced motion is respected by Rune/kit.
- **Copy:** business words, sentence case prose, no climbing jargon in labels ("My work", not "Base camp"). Keep existing strings unless a new title/heading is required; preserve every existing key, role, label and flow.
- **Layout:** default 1440×900; min 1100×640; must hold at 100/110/125% text in both themes. Rail 144/48, top bar 48, footers 28. Rows are dense (36–48px), touch targets at least 28px, focusable. No new horizontal overflow.

## Shared primitives already in place (lead-owned, do not edit)

In `theme.rs`: `SCREEN_TITLE` (Saira 30/780 mixed case), `SCREEN_TITLE_NARROW` (24), `PR_ROUTE`/`PR_TITLE` (kept), `ITEM_TITLE` now Saira 22 mixed case, `SECTION_TITLE` Saira 13 uppercase, `FIGURE_BIG/FIGURE/FIGURE_SMALL` now Saira 760 (88/60/28), `PANEL_TITLE` Saira caps, `avatar_text(size)`; all existing `tone` tokens unchanged.
In `parts.rs`: `screen_title`, `section_title`, `page_tab`, `Look::Quiet` (existing from Phase 1), `field`, `rule`, `words`, `label`, `pill`, `pill_exact`, `icon_pill` (now quiet, no ring), `kind_chip` (now neutral hairline chip with semantic icon), `status` (icon + neutral/danger ink), `avatar_at`/`avatar_fallback` (square Brand Navy, Saira initials), `person_avatar*`, etc.
Shell: rail already has the XT mark + 2px marker active rule; top bar project switch is now quiet with a mono `PROJECT` caption; update action is quiet.
Do **not** re-add outlined pills to secondary actions, rounded cards, filled coloured chips, large gradients, shadows, or new fonts. Do not edit `theme.rs`, `parts.rs`, `lib.rs`, `panes.rs`, `dash.rs`, `glance.rs`, `facts.rs`, `icons.rs`, `scenes.rs`, or test files. If a shared helper is missing, message the lead.

## Standard page header

Main screens use a consistent header block:
- container `key("screen-head")` (or existing `inbox-head`; keep it) with `screen_title(..., t.ink).key("screen-title").role("heading")` (Inbox may also keep `inbox-head` around it; Work/Item/Sprint/Query/Accounts add `screen-head`), an optional mono/body meta line, and right-aligned actions.
- Then an underline tab row or hairline, then content. Keep header compact: 44–56px plus meta; at 1100×640 at 125% it must fit without pushing critical actions off-screen.
- Home is the exception: it opens directly on the daily "Needs you" survey (no page title band). `home-hero` remains the title/hero.
- Review already has `review-head` with route + title + tabs; keep it.

## Screen intents (UX as well as skin)

- **Home (lead-owned):** the "what needs you now" survey. Flat Night Band hero field, Saira "Needs you" figure, time-waited survey marks (no gradient backdrop), causes as quiet hairline chips; one flat field per group with Saira section heads, hairline rows, quiet show-all; Due dates as a field with Saira figures and hairline rows; no rounded card grid. Keep all home keys and flows.
- **Work:** page header "My work" + count/meta; quiet search/filter row with underline search and quiet Filter action; flat hairline table with selected row tint + 2px marker; preview pane as Night Band field with Saira title and mono metadata; quiet preview actions, one primary Review changes; flat filter panel (underline fields) using existing keys; empty/loading/error states use Saira headings.
- **Item:** Saira item route (`#id`) + title in header; meta row (kind chip, status, assignee, changed/rev); section heads Saira uppercase; main prose column on canvas with hairlines; sidebar fields on Night Band with hairline rows (no boxes); comments/history as hairline lists; quiet secondary actions, primary review action. Preserve all keys and editing modes.
- **Inbox/PR list:** Saira page title "Pull requests" + meta/count; underline Mine/Active/Completed tabs; filters as quiet underline fields/triggers; rows as hairline list with selected/hover states and 2px marker; square avatars; calm status indicators; primary actions quiet; footer unchanged.
- **PR review (Overview/Files/Activity):** extend Phase 1 — keep header, tabs, rail, quiet actions, section heads. Tighten remaining old surfaces: section rules, review summary, activity tables into hairline logs where feasible without fabricating data; Files workbench (tree/diff) into flat Night fields + hairline grid with marker selection, read ticks if data exists; no fake score/threshold/evidence. Preserve all `pr-*`, docs, reply, composer, vote, submit, conflict, merge keys and tests.
- **Sprint:** page title "Sprint" + team/sprint pickers (quiet underline triggers), underline Backlog/Taskboard tabs, status filter quiet; totals as Saira figures/mono on a hairline strip; backlog table flat hairline; taskboard columns as hairline-divided Night fields on canvas (no rounded card boxes), cards as flat hairline rows/fields with Saira title? (use Host title + mono meta), preserve drag keys and status counts; empty/error states.
- **Query:** Saira "Query" title; saved-query pane as Night Band field with quiet search, hairline tree, active query 2px marker; builder rows as flat underline fields/triggers on hairline rows; underline rows/WIQL and flat/tree tabs; Run as the one primary pill, save/new quiet; results table flat hairline; preserve all keys and keyboard flows.
- **Settings / Accounts / overlays:** square Night Band/Snow dialogs with 1px outline/hairline and Saira uppercase title (already `PANEL_TITLE`); flat underline fields, quiet secondary actions, decision pills; Accounts screen gets a Saira "Accounts" header + meta, projects/accounts as hairline fields/sections, quiet actions, primary Add account or project; palette is a flat field with underline input, hairline option rows and marker selection; dialogs/notices/toasts match; preserve keys and fit at 1100×640.
- **Shared states:** `work::empty` should become a Saira title + Host hint + quiet action; keep its signature. Loading/error states use the same voice.

## Evidence and verification

Run at least the relevant suites after your edits, and `cargo check -p xtstack-ui` before reporting. Do not modify tests to make them pass; if a test asserts old visuals and must change, report the exact test/line to the lead instead of changing it. Keep `cargo test -p xtstack-ui --test design` green: contrast ≥4.5, amber never text/line/fill on light, amber <5% viewport on dark, a11y audit clean, dialogs fit 1100×640. Capture before/after screenshots for your screens to `/tmp/night-ascent-<scope>/` with:
`./target/debug/xtstack-gui --scene <scene> --theme dark|light --size 1440x900 --settle --snap <path>`
(Do not launch `--live` or kill the live app; lead owns it.) Report: files changed, screenshots, tests run, and any unresolved issue/risk. Stay available for one follow-up round.
