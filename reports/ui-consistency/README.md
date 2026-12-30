# UI consistency pass — typography, spacing and alignment

Date: 2026-12-30 · Status: implemented in the working tree

## 1. What was inconsistent

The app already had colour themes and type tokens, but rendering showed several parallel systems:

- Rune's default multi-line field drew every description/comment/WIQL editor at **13/17.5** with an 8px inset while the read view used **14/22** at the section edge. Focusing a description moved and tightened its text.
- Rune's segmented control drew `Rows / WIQL text`, `Flat list / Tree` and `Unified / Split` at **13/13** with regular weight; other controls were 13/20.
- Rune's keycaps and menu shortcuts rendered **Host 12/11**, not the mono keycaps the design specifies.
- Rendered typography needed **32 distinct styles**, including five fractional avatar-initial sizes (8.0, 8.14, 8.88, 10.36, 13.32), three body sizes (12/18, 13/20, 14/22) for similar row titles/hints, and 19 inline `TextStyle { weight: … }` overrides.
- Person names were mono in the PR header and taskboard. Row titles were 14/22 medium in Inbox, 13/20 regular in tables, and 13/20 semibold in Home.
- Spacing used every small integer from 1 to 24 (`gap(3)`, `gap(5)`, `gap(9)`, `gap(10)`, `gap(14)`, `gap(18)`, `gap(22)`), plus `px(7)`, `px(9)`, `px(18)`, `py(3)`, `pb(9)` and one-off label widths (112, 120, 128). There was no spacing token module.
- Table cells started at **8px** from the pane edge while the screen title, search, filters and default empty state sat at **16px**. Form pickers shrank to their caption while text inputs spanned the field column.
- Screen titles started at y=59 on Work/Inbox/Sprint, y=57 on Accounts, y=53 on Query, and Review's route at y=56.
- Info footers were 28px on Inbox/Accounts and 32px elsewhere; Item's action footer was 52px while Review's was 48px. Footer ordering put the account chip before the Inbox count while every other footer ended with the account chip.
- Create rows were 38px pitch (34px + 4 gap) with a different value column than Item/Preview's 28px rows (34px after the fix). Taskboard cards with an avatar were 4px taller than identical cards with "Nobody". Inbox's right-side meta was left-aligned inside fixed widths, leaving ragged right edges.
- Home cards used 18px top padding, 12px lower-card padding and a 14px tight mode; the Settings Tables hint started at x=552 while its pills started at x=560 and its other notes at x=440.

## 2. What changed

### 2.1 Type system

All rendered sizes/weights/line heights now come from named roles in [theme.rs](../../crates/xtstack-ui/src/theme.rs):

| Role | Metrics | Used for |
|---|---|---|
| Reading prose / prose editor | Host 14/22 regular | Item/PR descriptions, comments, notices, long-form editors |
| UI copy | Host 13/20 regular | values, picker captions, table text, notes, inline errors |
| Medium action / row title | Host 13/20 medium | quiet actions, Work/Sprint/Inbox row titles, filter captions, segmented labels |
| Strong / byline | Host 13/20 semibold | fresh/unread row titles, comment/history authors, active editor tool |
| Record title | Host 14/22 medium | Inbox PR title, account record titles |
| Compact meta | Host 12/18 regular/medium | Inbox author line, hints, taskboard meta |
| Single-line field | Host 13/18 regular | every input (30px height with kit padding) |
| Inline callout | Host 15/22 medium | conflict/callout headings only |
| Palette query | Host 16/24 regular | command palette only |
| Mono label / button / data / code | 11/16 medium / 12/16 medium / 11/16 regular / 11/20 regular | labels & chips / pills / IDs, dates, paths / code & WIQL |
| Keycap & shortcut | Mono 11/16 medium on an 18px filled cap | Keys dialog, Vote and More menus |
| Display | Saira 30/36, 24/30, 22/28, 13/18, 14/20, figures 88/60/28 | screens, routes/PR titles, item titles, section/panel titles, counts |
| Avatar initials | Saira 8/10, 9/11, 10/12, 13/15 | one fixed step for 18–20, 22–24, 28 and 36px squares |

Implemented details:

- `body_medium_style`, `body_semibold_style`, `body_long_medium_style`, `body_small_medium_style`, `field_style`, `search_style` replace every inline `TextStyle` override in the UI (`rg "TextStyle \{" crates/xtstack-ui/src` outside `theme.rs` returns only a function parameter).
- `view_title_style` and `micro_style` were retired. The preview's 10px org/rev metadata now uses `data_style` like the same metadata on Item.
- `k.ty.ui_compact = field_style()` makes single-line inputs 30px, matching pickers and choosers; `k.metrics.text_area` uses 14/22 with zero inset; WIQL gets an explicit 11/20 code field.
- `k.metrics.keybind` draws 18px filled mono caps; Vote and More pass `keybind_shortcuts(true)`.
- Row titles are `body_medium_style` across Home, Work, Sprint, Query and Inbox; fresh/unread rows use `body_semibold_style`. Record titles (account ledger, remove subject) use `body_long_medium_style`. PR creator and taskboard assignee are Host, not mono.
- In-place title fields draw their underline only while focused, so Item and Work preview headers read like headers at rest.
- Inbox right-hand meta (`threads`, `Updated`) is end-aligned inside its fixed columns; the footer places `15 of 15` before the account chip.

### 2.2 Spacing system

`theme::space` is now the single spacing ladder:

| Token | px | Typical use |
|---|---:|---|
| `XXS` | 2 | label → error, stacked sublines |
| `XS` | 4 | adjacent quiet actions, inline chips |
| `SM` | 6 | icon/dot → text, compact clusters |
| `MD` | 8 | control groups, section head → content, card gaps |
| `DENSE` | 10 | compact trigger padding and dense Home/card interiors |
| `LG` | 12 | default form/dialog rhythm, footer/toolbar group gaps |
| `CARD` | 14 | taskboard/Home card padding, fact gap, brand inset |
| `XL` | 16 | screen gutter, sections, reading panes, card padding |
| `XXL` | 20 | dialog body padding, hero body gap |
| `XXXL` | 24 | two-column gutter |
| `HUGE` | 32 | macro separation |

All gap/padding/margin calls in `crates/xtstack-ui/src` now use these tokens or a named component metric (`FACT_LABEL_W=128`, `FACT_ROW_H=34`, `FACT_GAP=14`, `PAGE_TAB_GAP=22`). Only zero and the 1px optical palette-list edge remain numeric.

Spacing/alignment changes:

- **One gutter:** the three data tables get an 8px outer inset on top of their 8px cell padding, so cell text starts at the same 16px edge as the screen title and search. All three tables pass the alignment test.
- **Screen headers:** Work, Sprint, Inbox, Accounts and Query all place their title line box at y=59 in a 1440×900 window; Review's route tag aligns to the same y. Query's header band is 56px like Work, so toolbar/table no longer jump up when switching screens.
- **Footers:** info footers 32px (Home, Work, Inbox, Accounts, Sprint backlog, Query); action footers 48px (Item, Review draft bar, taskboard, account flow); every footer ends with the account chip. Sprint and Query footers use 4px vertical padding so the 24px account chip fits a 32px bar.
- **Forms:** 30px fields, 34px fact-row pitch, a 128px label column and 14px gap; the 6px value inset aligns values 148px after the label edge in Create, Pull request, Work preview and Item details. Create's fact list uses zero row gap so its 34px pitch matches Item/Preview. Create's Type/Project and Pull request's Project/Repository pickers fill the form column and share the same right edge as text inputs.
- **Settings:** all sections use a title above the controls and share the 440px left edge; `Row density` and `Columns for` are sub-labels above their pill rows, and the density hint aligns with the pills. Section gap is 16px, inner gap 8px, body padding 20px.
- **Home:** normal cards use 16px inner padding and 16px gutters; the tight hero uses 12/10; section headings and rows share the same 16px inset; group-head gap is 12px and the trailing action slot is sized to the same gap so `Approved / Builds / Threads` start exactly over `1 of 2 / 2/2 / 3 open`.
- **Reading rhythm:** Item and PR overview/activity sections use 16px breathing room; prose blocks/paragraphs use 12px; comment cards are 12px apart.
- **Taskboard:** lane headers use 14px padding to align with cards; every card meta row reserves 22px, so avatar and "Nobody" cards have the same height (80px single-line, 108px parent+title in the demo data).
- **Micro spacing:** the old one-off `gap(3)`, `gap(5)`, `px(7)`, `px(9)`, `pb(9)`, `py(18)`, `gap(18)` and `gap(22)` values are gone; page-tab gap is the only 22px metric.

## 3. Verification

New `consistency` suite (10 tests) in [crates/xtstack-ui/tests/consistency.rs](../../crates/xtstack-ui/tests/consistency.rs):

1. `every_rendered_text_uses_a_named_type_role` — renders 31 scenes and rejects any size/weight/line-height/tracking tuple outside the token roles (this caught the 13/17.5 editors, 13/13 segments, 12/11 keycaps and fractional initials).
2. `prose_editors_share_the_reading_rhythm_and_left_edge` — Item, Create and Review composer are all 14/22 regular and start at their section label's x.
3. `screen_headers_share_one_baseline` — Work/Sprint/Inbox/Accounts/Query titles and the PR route all start at y=59.
4. `table_cells_sit_on_the_screen_gutter` — first column text starts on the screen title gutter for Work, Sprint backlog and Query results.
5. `forms_share_one_row_pitch_and_value_column` — Create and Item rows are 34px apart; Type/Pull form pickers span the column; values share the 148px offset.
6. `footers_use_the_shared_info_and_action_heights` — 32px info / 48px action bars.
7. `taskboard_cards_keep_one_height_per_structure` — avatar vs "Nobody" cards match.
8. `inbox_meta_columns_share_a_right_edge_and_accounts_stays_last` — Updated values end at one x; count precedes account.
9. `settings_helpers_share_the_control_column` — density pills, tabs, hint and font detail all start at x=440.
10. `home_column_heads_line_up_with_their_values` — Home's `Approved / Builds / Threads` heads sit directly over the first row's values.

Supporting suites re-run: `appearance`, `design`, `layout_014`, `tables`, `home`, `update`, `flows`, `pulls`, `feedback_*`. Two tests that click Settings controls now below the fold (`home::settings_keep_the_switches` and the earlier `update` tests) use the shared `click_scrolled` helper; no assertion was removed. Full workspace run: **595 passed, 0 failed across 58 targets plus 3 doc-test targets, 0 warnings** ([tests.log](tests.log)).

Screenshots (1440×900, rendered with the app's headless `--snap` path):

- Before/after Work: [before](before-work.png) → [after](after-work.png); light: [after-work-light](after-work-light.png)
- Before/after Item: [before](before-item.png) → [after](after-item.png)
- Before/after Settings: [before](before-settings.png) → [after](after-settings.png)
- Before/after Review composer: [before](before-review-compose.png) → [after](after-review-compose.png); light: [after-review-compose-light](after-review-compose-light.png)
- Home, taskboard, keys, accounts, query, PR overview, inbox, create: [after-home](after-home.png), [after-sprint-taskboard](after-sprint-taskboard.png), [after-keys](after-keys.png), [after-accounts](after-accounts.png), [after-query-results](after-query-results.png), [after-pr-overview](after-pr-overview.png), [after-inbox](after-inbox.png), [after-create](after-create.png)

## 4. Deliberate limits

- **Settings scrolls.** Adding top-aligned section labels made the dialog taller; on a 1440×900 window Notifications starts near the fold and Updates sits below it. The body scrolls by design, and the scroll target helper is used by tests. The dialog is not split into two columns or widened because that would not fit at 1100×640 with 125% text.
- **Quiet pill hit areas** keep 14px horizontal padding even where their text looks slightly inset from a card edge (e.g. Accounts action row); this preserves a comfortable target and consistent pill geometry. Quiet icon actions remain 28px cells.
- **Home's opener strip** remains three butt-joined cells with hairline separators, unlike the guttered cards below; its inner padding now matches at 16px. Adding gutters would change the hero's tested chip layout.
- **Structural exceptions** such as page-tab 22px, taskboard 14/10, DENSE 10px toolbar controls and CARD 14px fact gaps are named metrics, not silently repeated numbers.
- No new fonts, themes or user-facing customization were added in this pass; it is a pure consistency correction to the existing design.
