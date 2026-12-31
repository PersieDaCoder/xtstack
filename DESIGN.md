# Design System: XTStack

**Creative North Star: “Night Ascent, instrumented.”**

XTStack is XionTech's desktop workbench for Azure DevOps. The landing page tells the story of the climb; XTStack is the instrument you carry at the top of it. It uses the grammar of [XionTech's Night Ascent](../xt-landing-page/DESIGN.md) — flat Night fields, 1px hairlines, Saira at 125% width, Host Grotesk prose, Martian Mono machine labels, and a rationed amber — and leaves the storytelling apparatus outside the door. There is no mountain wallpaper behind the data, no scroll choreography, no marketing headline where a screen title belongs.

**The mountain is in the mark, the survey rules and the typography — never behind the work.**

This document is the source of truth for the XTStack desktop app: its visual system, components, screen patterns, UX rules, voice and accessibility. The landing page remains the parent brand system. Where a landing-page rule serves a scroll story rather than a dense, keyboard-first tool, the app adaptation is stated here.

---

## 1. The short version

| | Before this redesign | The new app |
|---|---|---|
| Surfaces | Rounded cards, soft borders, a gradient hero, floating tiles | Flat Night / Night Band fields, square corners, 1px hairlines, no shadows, no gradients, no glass |
| Voice | Saira loaded but barely used; titles and figures in Host Grotesk; mono labels everywhere | Saira 125% for page titles, item/PR titles, route tags, section heads and figures; Host Grotesk for prose; Martian Mono for machine data and labels, starting at 11px |
| Amber | A general accent, warning colour, decoration | **You / now / new / current**: route tag, active rule, current selection, unread/new marks, focus ring; errors use Error; in-progress and additions use Limb/Glacier. Hover is neutral, never amber |
| Chips and status | Rainbow outlined boxes in six hues; circular pastel avatars | Neutral 2px chips with small semantic icons; square Brand Navy avatars with Saira initials; green gone from chrome |
| Actions | Outlined pills everywhere | Pills only for decisions and primaries; Edit, Open, Remove, Clear, Reply, Show all and other secondary actions are quiet Host Grotesk text; fields are single-hairline underlines |
| Navigation | Section labels at different scales, pill tabs | One screen grammar: Saira page title + meta + hairline, then underline page tabs and quiet controls; the rail carries the XT mark and a 2px current rule |
| Home | Navy-to-blue gradient slab with arcs and bars over a card grid | A flat Brand Navy survey field: Saira “Needs you” figure, log-time tick marks, quiet causes; two hairline ledgers for pull requests and due dates |
| UX | Every screen invented its own header, density and action hierarchy | One header/tab/footer rhythm, one state vocabulary, readable disabled states, consistent empty/loading/error voice, preserved keyboard flows |

The redesign touched every screen: Home, Work (list, filters, preview, table), Work item detail and prose, PR inbox, PR review (Overview, Files, Activity, threads, composer), Sprint backlog and taskboard, Query builder and results, Accounts, Settings, the command palette, and all dialogs, notices and empty states.

---

## 2. Principles

1. **Work first; the brand is in the frame.** XionTech identity comes from the XT mark, the field structure, Saira's voice, survey rules and the rationed amber. It never comes from scenery behind the data, celebratory decoration or climbing copy in labels.
2. **One field, one hairline.** Group with a field change or a 1px rule, not with a stack of boxes inside boxes. A field earns its outline only when it must be distinguished from its parent.
3. **Three voices, never mixed.** Saira carries structure and figures. Host Grotesk carries human words. Martian Mono carries what the machine says. No sentence is set in mono; no user title is uppercased; no paragraph is set in Saira.
4. **Amber is personal and temporal.** Amber is *you*, *now*, *new*, *current* and the keyboard *focus* ring. It is never a warning, a section colour, a generic icon hue, decoration or a hover highlight. Error is a different voice.
5. **Decision pills, quiet actions.** If it commits, confirms, decides or is the single primary action of a region, it is a pill. If it merely helps, it is quiet text with a generous hit area.
6. **Flat is depth.** Layers change field (Night → Night Band → Navy Ink lift; Snow → Ice) and gain a stronger hairline. Nothing gets a shadow, glow or blur.
7. **The screen is a survey.** Figures, ticks, rules, ledger rows and markers make state legible at a glance. Charts are instruments, not illustration: no bar chart where four numbers do the job, no arc where a tick does.
8. **Daylight is a peer.** The light theme is designed, not inverted: Snow canvas, Ice fields, Navy Ink text, Brand Navy controls, no amber on light except the XT mark's fixed check.
9. **Every state has words and a way back.** Loading, empty, stale, failed and permission-limited states say what happened in plain language and offer the next useful action. No dead ends, no fake data, no silent failure.
10. **Keyboard is a first-class pointer.** Every flow is reachable by keyboard, focus is always visible when it should be, and shortcuts are shown where they are useful, not as decoration.

---

## 3. Colors

### 3.1 Brand palette

| Token | Hex | Where it lives |
|---|---|---|
| **Night** | `#030813` | App canvas and top bar on night; the base of every dark surface |
| **Night Band** | `#07101F` | Fields, panels, rails, footers, thread cards on night; raised dialogs |
| **Brand Navy** | `#103060` | Home's “Needs you” field; square avatars; Brand Navy marker and fills on daylight; always the logo navy |
| **Navy Ink** | `#0B1A33` | Primary text on Snow/Ice; selected/lifted fields on night; text on amber fills |
| **Snow** | `#FFFFFF` | Primary ink on night; daylight canvas; the XT mark's light parts |
| **Ice** | `#F3F5F9` | Daylight fields, rail, footers and hover cells |
| **Mist** | `#A9B4CC` | Secondary text and quiet icons on night |
| **Slate** | `#4A5670` | Secondary text and quiet icons on daylight |
| **Dim Night** | `#76839F` | Micro labels and tertiary data on night |
| **Xion Amber** | `#F8C000` | **Marker only**: route tag, active rule, new/current marks and focus ring; never hover, never generic chrome |
| **Amber Hi** | `#FFD23D` | Brand palette step retained for the amber family; no current UI hover uses it |
| **Glacier** | `#2E6BF0` | Limb blue: in-progress, additions, approval dots, info |
| **Limb Mid** | `#6F9AF5` | Bright active text/icons on night |
| **Glacier Ink** | `#2766EF` | Active text/icons on daylight |
| **Limb Pale** | `#DBE6FD` | Quiet light ink on the Brand Navy Home field and in Dawn material |
| **Error** | `#FF9A7A` | Error text, invalid rules, blocked/removed/failed states on night |
| **Deep Red** | `#B42318` | Error text, invalid rules, blocked/removed states and danger actions on daylight |

Green is not a UI colour. Success and additions are Limb/Glacier; approved and resolved states are neutral with an icon; only diff additions, `+` stats and approve dots may use Limb/Glacier. Error is reserved for things that are actually wrong or blocking (failed checks, merge conflicts, blockers, destructive actions, invalid fields, missing required plan data). Everything else is ink, Mist or Dim.

### 3.2 Theme tokens

The app reads colour only through `tone(dark)` in [theme.rs](crates/xtstack-ui/src/theme.rs). Components must not reach for raw brand hexes when a tone token exists.

| Token | Night | Daylight | Use |
|---|---|---|---|
| `canvas` | Night `#030813` | Snow `#FFFFFF` | App background |
| `panel` | Night Band `#07101F` | Ice `#F3F5F9` | Rail, top-level fields, footers, sidebars |
| `lift` | `#0B1A33` | Ice `#F3F5F9` | Hover/selected lift, table selection |
| `chosen` | Navy Ink `#0B1A33` | Snow `#FFFFFF` | Selected row/option fill (paired with a 2px marker rule) |
| `float` | Night Band `#07101F` | Snow `#FFFFFF` | Menus, dialogs, raised fields |
| `ink` | Snow | Navy Ink | Primary text |
| `second` | Mist | Slate | Secondary text, quiet actions, metadata |
| `third` | Dim Night | Slate | Tertiary data, micro labels |
| `hairline` | Snow 12% | Navy Ink 12% | Dividers, field borders, inactive rules |
| `outline` | Snow 32% | Navy Ink 32% | Field bottom rules, chip outlines, decision outlines |
| `marker` | Xion Amber `#F8C000` | Brand Navy `#103060` | Current/you/now rules and text where allowed; focus |
| `danger` | Error `#FF9A7A` | Deep Red `#B42318` | Errors, blockers, destructive actions |
| `active` | Limb Mid `#6F9AF5` | Glacier Ink `#2766EF` | In-progress, links, approvals |
| `active_dot` | Glacier `#2E6BF0` | Glacier `#2E6BF0` | Approval/info dots, read ticks, additions |
| `code` | Limb Mid | Brand Navy | Links, code accents, active data |
| `fill` | Snow | Brand Navy | Primary button fill, selected-control fill |
| `on_fill` | Navy Ink | Snow | Text on the fill |

### 3.3 Named rules

**The Amber Ration Rule.** On night, amber fills and graphics cover well under 5% of a resting viewport: a route tag, a 2px active rule, a selected row rule, one figure accent, a keyboard focus ring. Amber is never a large field and never generic chrome. `design::amber_fills_stay_small_on_dark` enforces the budget.

**The No-Amber-Hover Rule.** Hovering a row, card, field, filter, file-tree row or button never paints amber. Hover feedback is a neutral ink tint (4–8%) or a neutral surface shift; a primary button on night shifts Snow → Limb Pale → Mist. Amber stays on the current/selected marker, route tag and keyboard focus ring only, so moving the pointer never produces a yellow flash. `hover_fill`/`hover_border` helpers must use `t.ink`, `t.lift` or another neutral, never `t.marker`/`AMBER`.

**The Status-Is-Always-Visible Rule.** A pull request always says what ADO would say: **Active, Draft, Auto-complete, Completed or Abandoned**. The PR page carries a status pill in its header (on every page: Overview, Files, Activity) and the Inbox carries the same pill at the start of every row's title line; row tint and `help`/aria reinforce it and are never the only channel. The Overview also states Auto-complete explicitly as `On`, `Off` or `Not available`, with a `Turn on` / `Turn off` control whenever the pull request is active and writable. `Abandon` is visible on active PRs and `Reactivate` on abandoned PRs; a completed PR explains that auto-complete and abandon no longer apply instead of silently hiding the controls. No capability is discoverable only through a tooltip or by guessing that an absent chip means "off".

**The No-Amber-On-Snow Rule.** On daylight, amber is never text, a border or a fill. Anything that would be amber on night becomes `t.marker` — Brand Navy — on daylight. That includes the PR route tag, active tabs, rail rule, selected row rules and focus rings. Amber exists on daylight only inside the XT mark's fixed check-swoosh, which is a brand logo exception and not UI amber. `design::amber_is_never_text_or_a_line_on_light` enforces this.

**The Logo Exception.** The XT mark is traced from the landing page: its navy parts use `currentColor`, and its amber check-swoosh is fixed at `#F8C000` ("the amber never changes"). On daylight the mark therefore keeps one small amber stroke. This is the only exception; do not copy the pattern to any other glyph, icon or rule.

**The Rail Rule.** The rail follows the theme: Night Band on night, Ice on daylight. It is the fixed brand anchor on the left, with the XT mark at the top and a 2px `t.marker` rule at the active cell's edge — amber on night, Brand Navy on daylight. The rail does not float, fill or turn amber.

**The Error-Not-Accent Rule.** Red/Error is used only when something failed, is blocked, is invalid or is about to be destroyed. `In review`, `To review`, `New`, `Resolved`, `Closed`, `Auto-complete`, draft state and type colours are not errors.

**The No-Rainbow Rule.** Type and state icons may carry a small semantic hue: bug and blocking states use Error; in-progress and stories use Limb; everything else is ink, Mist or Dim. Status text is ink unless the state is dangerous. Row backgrounds are not washed with status tints; the one semantic status pill in the app is the PR status badge (Active/Auto-complete blue, Abandoned Error, Completed muted, Draft ink), paired with the PR Inbox row's faint tint for the same state. Chips are neutral 2px outlines with an icon and a label.

**The Light-Is-Depth Rule.** A surface rises by changing field and adding a hairline, never by adding a shadow. The one raised system is a dialog/menu on its scrim with a 1px outline; the scrim is flat, not blurred.

### 3.4 Contrast

- All visible enabled text is tested at ≥ 4.5:1 against its composited background in every scene, both themes (`design::all_text_has_enough_contrast`).
- Diff grounds, ink, secondary and code colours are tested at ≥ 4.5:1 on every added/removed surface.
- Error on Brand Navy in the Home hero is checked by the suite; do not introduce new text colours outside the tokens without measuring them.
- Disabled controls remain legible; avoid 45%-opacity fills where an outline or quiet treatment can carry the disabled state.
- Never rely on colour alone: state names, icons and text labels always accompany a colour.

---

## 4. Typography

### 4.1 Faces

- **Default pairing (Night Ascent):** **Saira Variable** (self-hosted, width 125%, weights 700–800) is the display and structural voice: screen titles, PR routes and titles, item titles, section heads and figures. Saira at 125% has the squared, rounded-corner forms of the XIONTECH wordmark. **Host Grotesk Variable** (400/500/600) is the human voice: prose, row titles, names, explanations, quiet actions, empty-state hints. **Martian Mono Variable** (400/500, 100% width) is the machine voice: labels, controls, statuses, counts, IDs, dates, paths, keycaps, code. **11px is the mono floor; 13px is the UI-copy floor; 14px is reading prose.**
- **Picked fonts:** Settings has two font lists, **Titles and text** and **Data and code**. Each list offers the XTStack default, the system font, every family installed on the computer (`rune::text::installed_families`) and the faces that ship with XTStack (Inter, JetBrains Mono, IBM Plex Sans, IBM Plex Mono). A picked text family sets the display role too. Each picked family is a list that ends with the default face, so a font that was uninstalled, or has no Latin letters, leaves readable text. All bundled faces ship in `assets/fonts` with their OFL files and register once in [theme.rs](crates/xtstack-ui/src/theme.rs); `AppSpec.fonts` lists every file. Type roles keep the same sizes, line heights and tracking for every family.
- **Dynamic tokens:** typography tokens are functions (`body_style()`, `body_medium_style()`, `label_style()`, `screen_title_style()`, …) resolved against the active `Faces` (built from `FontPrefs`), and palette tokens resolve against the active `ThemeChoice`. `view` brackets each build in `theme::with_appearance`; `kit(dark)` keeps one Kit per theme × fonts × mode. `FontPrefs` also updates Rune's `Family::Sans` / `Family::Mono` slots through `tx.set_font_families` so kit controls using the default slots follow the same fonts. Single-line fields use `field_style()` so Rune's kit field geometry resolves to 30px; Rune's default multi-line field (13/17.5) is replaced by `body_long_style()` at 14/22 so editing a description never changes its rhythm. The Rune kit's segmented control (13/13 labels) is replaced by `parts::segmented` at 13/20.

### 4.2 Roles

| Role | Token | Face & metrics | Case | Used for |
|---|---|---|---|---|
| Screen title | `SCREEN_TITLE` / `SCREEN_TITLE_NARROW` | Saira 125%, 780, 30/36 (24/30 narrow), tracking −0.3 | Mixed | Work, Inbox, Item, Sprint, Query, Accounts; “Needs you” on Home uses a section head + figure instead |
| PR route | `PR_ROUTE` / `PR_ROUTE_NARROW` | Saira 125%, 800, 30/36 (24/30), −0.35 | As written (`#8803`) | PR header route tag in `t.marker` |
| PR title | `PR_TITLE` / `PR_TITLE_NARROW` | Saira 125%, 760, 24/30 (20/26), −0.2 | As written | Mixed-case pull request title, one line with tooltip truncation |
| Item page title | `SCREEN_TITLE` / `SCREEN_TITLE_NARROW` | Saira 125%, 780, 30/36 (24/30 narrow), −0.3 | As written | Item screen title beside the `#id` route tag |
| Item title (preview/state) | `ITEM_TITLE` | Saira 125%, 760, 22/28, −0.15 | As written | Work preview title and loading/empty/error statements |
| Section head | `SECTION_TITLE` / `section_title()` | Saira 125%, 700, 13/18, +0.45 | Uppercase | Description, Work items, Comments, Reviewers, Due dates, My PRs, etc. |
| Dialog title | `PANEL_TITLE` | Saira 125%, 760, 14/20, +0.32 | Uppercase | Dialog titles (SETTINGS, NEW ITEM, KEYS, GO TO) |
| Figure big | `FIGURE_BIG` | Saira 125%, 760, 88/92, −2.6 | Digits | Home “Needs you” at wide sizes |
| Figure | `FIGURE` | Saira 125%, 760, 60/64, −1.6 | Digits | Home “Needs you” at narrow sizes |
| Figure small | `FIGURE_SMALL` | Saira 125%, 760, 28/32, −0.4 | Digits | Home flow and due counts, Sprint totals, taskboard lane counts |
| Reading prose | `body_long_style()` | Host Grotesk 400, 14/22 | Sentence | Descriptions, criteria, comments, PR bodies, notices, long-form editors |
| UI copy | `body_style()` | Host Grotesk 400, 13/20 | Sentence | Values, picker captions, table-cell text, notes, inline field errors, checkbox labels |
| Medium action / row title | `body_medium_style()` | Host Grotesk 500, 13/20 | Sentence | Quiet actions, Work/Sprint/Inbox row titles, filter captions, segmented labels |
| Strong / byline | `body_semibold_style()` | Host Grotesk 600, 13/20 | Sentence | Fresh/unread row titles, comment and history authors, active editor tool |
| Record title | `body_long_medium_style()` | Host Grotesk 500, 14/22 | Sentence | Inbox PR title, account record titles, remove-dialog subject |
| Compact meta | `body_small_style()` / `body_small_medium_style()` | Host Grotesk 400/500, 12/18 | Sentence | Inbox author line, helper hints, taskboard meta, compact names |
| Single-line field | `field_style()` | Host Grotesk 400, 13/18 | Sentence | All single-line inputs; 18px line + 12px kit padding = 30px field |
| Inline callout | `heading_style()` | Host Grotesk 500, 15/22 | Sentence | Inline callout headings where Saira would crowd (e.g. a conflict callout) only |
| Palette query | `search_style()` | Host Grotesk 400, 16/24 | Sentence | Command-palette query field only |
| Label | `LABEL` / `label()` | Martian Mono 500, 11/16, +0.44 | Uppercase | Field labels, column heads, section counts, chips, mono tags |
| Button | `BUTTON` | Martian Mono 500, 12/16, +0.36 | Uppercase | Primary/decision pill captions |
| Data | `DATA` | Martian Mono 400, 11/16, tabular figures | As written | IDs, counts, dates, branches, statuses, stats |
| Code | `CODE` | Martian Mono 400, 11/20 | As written | Diff/code, keyboard hints where mono is needed |
| Keycap / menu shortcut | `KeybindMetrics.label` | Martian Mono 500, 11/16, +0.44 on an 18px filled cap | As written | Keys dialog and menu shortcuts |
| Avatar initials | `avatar_text(square)` | Saira 760: 8/10 on 18–20px, 9/11 on 22–24px, 10/12 on 28px, 13/15 on 36px | As written | Fallback avatars; one fixed step per square size |

### 4.3 Named rules

**The Mixed-Case Title Rule.** User content and app page titles are never uppercased. PR titles, item titles, project/repository names, branch names, file paths, comments and person names keep their own casing. Saira's uppercase is reserved for short structural heads and labels.

**The Uppercase-Is-Structural Rule.** Uppercase belongs to Saira section heads, mono labels, mono chips and mono decision-button captions. Body text, hints, quiet actions and row titles are sentence case.

**The Mono-Means-Machine Rule.** Mono is for what is pressed or read as data: buttons, labels, counts, statuses, IDs, dates, paths, keycaps and code. Paragraphs, titles, names and explanations are never mono.

**The Saira-Structure Rule.** Saira carries the structure at a glance: a page or item title, a route tag, a section head, a figure. Saira is not a body face and is not used for long sentences.

**The Minimum Type Rule.** Martian Mono never renders below 11px in the app; ordinary UI copy starts at 12px and body copy at 13px. If a label does not fit, truncate with a tooltip or remove words — do not shrink the type.

The one exception is Saira initials inside square avatars: 8px on 18–20px squares, 9px on 22–24px squares, 10px on 28px and 13px on 36px. This is not mono text, and every mono label still starts at 11px. There is no 10px micro role in the rendered UI.

**The Readable Scale Rule.** Text scales 70–125% in Settings. Layouts are verified at 100%, 110% and 125% at 1100×640 with no overflow. Titles truncate with a tooltip; rows wrap or drop descending columns before they clip.

### 4.4 Reading rhythm

XTStack is dense, not cramped. The live app uses generous leading relative to these small sizes so stacked meta, titles and hints do not collapse into one block. Do not shrink these line heights to win vertical space; grow the row, wrap, truncate with a tooltip, or let the region scroll.

- **Leading:** Host reading prose and prose editors are 14/22; UI copy is 13/20; compact meta is 12/18; single-line fields are 13/18; mono data/labels are 11/16; Saira section heads are 13/18; code is 11/20. Editing and reading the same description use the same 14/22, so text does not move when a field gains focus.
- **Row heights:** Work, Sprint backlog and Query results follow the chosen density: Compact 44px, Comfortable 60px (default), Spacious 80px. Home rows are 40px; `Latest comments` and `Waiting for others` are 56px two-line rows; Inbox rows are 80px. Form and fact rows are 34px tall; fields are 30px high. Every single-line input, picker and chooser is 30px.
- **Text gaps inside a row:** Inbox place label → title → author line is separated by 6px gaps; Home group heads use 12px; item sidebar facts use a 128px label column, 14px gap and 6px inner inset (values start 148px after the label edge); prose blocks are separated by 12px and take 14px after their closing rule.
- **Panels and cards:** Home sections sit on a 16px gap and Home cards use 16px inner padding (12/10 in the tight strip); item reading and preview sections use 16px breathing room around rules; taskboard cards use 14px padding and 10px internal gap, with 12px between cards, and every card with the same line structure has the same height whether or not an avatar is present; account records use 10px top padding with separated meta and access bands.
- **Dialogs and controls:** dialogs use 20px horizontal/bottom padding and a 12px form rhythm (Settings uses 16px section gaps and 20px bottom padding); forms use the same 34px fact-row pitch in Create, Pull request, preview and Item details. Dialogs are checked to fit 1100×640 at every text size (`design::dialogs_fit_the_smallest_window_with_side_padding`), and clipped buttons are a bug even when the pane can scroll.

---

## 5. Layout and Space

### 5.1 Frame

- **Default window:** 1440×900. **Minimum:** 1100×640. XTStack is a desktop workbench; there is no mobile layout.
- **Rail:** 144px expanded, 48px collapsed. The XT mark sits in a 44px brand cell at the top; screen cells are 40px; collapse and Settings sit at the bottom.
- **Top bar:** 48px, canvas field, 16px horizontal padding, 1px hairline below. Project switch on the left; update and Sync on the right.
- **Screen gutter:** 16px everywhere: page heads, toolbars, card edges, reading panes and table cells (the 8px table inset plus 8px cell padding). Home section gap is 16px; card inner padding is 16px (12/10 in the tight hero); taskboard cards use 14px. Content is full-width in its pane.
- **Footer:** info footers are 32px, action footers are 48px (Item, Review draft bar, taskboard, account flow), `t.panel` fill, 1px hairline above, 16px horizontal padding. Every footer ends with the account chip. Info footers carry machine status, sync/source notes, hints and counts; action footers carry the decision controls.

```text
┌────────────┬───────────────────────────────────────────────────────────────┐
│ XT mark    │ PROJECT  All projects ▾                                sync  │  top bar 48px
│            ├───────────────────────────────────────────────────────────────┤
│ ● Home     │ Screen title (Saira 30)            meta / quiet actions      │  screen head 44–56px
│   Work     │ [Section meta or subtitle]                                    │
│   PRs      │ TAB ONE    TAB TWO    TAB THREE        compact controls      │  underline tabs 30px
│   Sprint   ├───────────────────────────────────────────────────────────────┤
│   Query    │                                                               │
│            │  Content: fields, ledgers, tables, split panes                │
│            │                                                               │
│ Collapse   ├───────────────────────────────────────────────────────────────┤
│ Settings   │ source · status · hint · count · account                      │  footer 32px (48 action)
└────────────┴───────────────────────────────────────────────────────────────┘
```

### 5.2 Screen grammar

All main screens share the same header rhythm:

1. `screen-head` — a Saira mixed-case title (`screen_title`, keyed `screen-title`, `role="heading"`) starting 10px below the top-bar rule at the 16px gutter, with optional mono/body meta and quiet primary/decision controls on the right. Work, Sprint, Inbox, Accounts and Query all put the title line box at y=59 in a 1440×900 window; Review aligns its route tag to the same y, and Item places its title below a 44px breadcrumb nav. Query uses the same 56px header band as Work so its toolbar/table no longer jump upward.
2. A row of underline page tabs when the screen has views, or a filter/toolbar row on a hairline.
3. Content, topped by a hairline only where the row above does not already draw one. **No double hairlines:** the last row of a section or the tab rule and the next section's rule are one line, not two.
4. Footer.

Existing keys such as `inbox-head`, `sprint-head`, `review-head`, `item-heading` remain the header containers where tests depend on them; `screen-head` is used on Work, Item, Sprint, Query, Accounts and Inbox in addition to its existing head. New screens must keep their title in `screen-title` (or their existing title key for Review/Item) and must not invent a second header style.

**Home is the exception.** Home does not add a page-title band. Its first view is the daily survey: the “Needs you” field is the page opener, with the brand-navy field spanning the left of the strip and the pull-request and due ledgers beside it. The rail and top bar already say Home.

### 5.3 Page tabs

- Page-level tabs are **underline tabs**: 30px high, `gap: 22px`, 2px `t.marker` bottom rule on the active tab, flush with the 1px hairline below. Inactive ink is `t.second`; active ink is `t.ink`. Counts are `DATA` in `t.second` and are never amber.
- Use underline tabs for page views: PR `Overview / Files / Activity`, Inbox `Mine / Active / Completed`, and Sprint `Backlog / Taskboard` (their existing `page-*`, `tab-*` and `view-*` keys stay).
- Keep compact in-content toggles as pill segmented controls: `Unified / Split` in Files, and Query's `Flat list / Tree` and `Rows / WIQL text`. They are built by `parts::segmented` (232px default, 148px in the narrow PR header), use 13/20 medium labels so they match surrounding controls, and keep their existing keys (`query-mode`, `query-shape`, `diff-mode`) and radio semantics. On-segment text uses `t.on_fill` on `t.fill`; those controls keep their on-fill exception in the contrast suite.
- Every underline tab is focusable, has `role="tab"`, `a11y_selected`, and an accessible label that includes the count when a count is shown. Keyboard activation follows the screen's existing behaviour.

### 5.4 Fields and controls

- **Fields:** flat, square; one 1px bottom hairline (`t.outline`); 30px height (`field_style()` 13/18). Inline form rows put the mono 11px `t.second` label in a fixed 128px left column, 14px from the value column; the value's own 6px inset puts value text 148px after the label edge in Create, Pull request, Work preview and Item details alike. Stacked prose fields may put the label above. Focus turns the rule into a 2px `t.marker` rule. Invalid turns it `t.danger` and names the problem under the field. In-place title fields show their underline only while focused, so headers read like headers at rest.
- **Pickers and dropdown triggers:** an underline field with a caption and chevron — no box, no 2px radius, 30px high. Form pickers fill the value column and end at the same right edge as text inputs; inline pickers cap at 320px. On open the rule is `t.marker`. Menus are raised fields (`t.float`, 1px outline, square).
- **Buttons:** primary pill (`t.fill`, `t.on_fill`), outline/decision pill (`t.ink`, 1px `t.outline`), danger outline pill (`t.danger`), quiet action (Host Grotesk sentence case, `t.second`, transparent, hover cell tint), quiet icon (28px cell, no ring, hover cell tint). Primary buttons are the only filled pills and there is at most one per region. Pill labels are mono uppercase; quiet actions are never uppercased.
- **Selection:** selected rows/options on panels and lists use `t.chosen` (night: Navy Ink; daylight: Snow) plus a 2px `t.marker` rule at the inline-start edge. Canvas data tables (Work, Sprint backlog, Query results) use `t.lift` for the selected row — Navy Ink on night, Ice on daylight — so it lifts off the canvas, with the same 2px marker rule. Hover is a 4–6% ink cell tint. Focus is a 2px `t.marker` outline at 3px offset, visible only for keyboard/programmatic focus as Rune tracks it.
- **Disabled:** action remains in place with reduced ink; where a control is frequently disabled (Review changes with no edits, Submit with no draft), it stays an outline/quiet control with a readable disabled colour and a reason/hint. Never rely on a disabled grey fill as the only signal.

### 5.5 Split panes

| Pane | Default (wide) | Narrow (<1300) | Limits | Main minimum | Notes |
|---|---|---|---|---|---|
| Work preview | 420 | 340 | 300–760 | 420 | List + preview; drag/keyboard handle `split-preview` |
| Item side | 380 | 320 | 280–640 | 420 | Main prose + facts field; `split-side` |
| File tree | 272 | 220 | 180–560 | 360 | Tree leads; `split-files` |
| Saved queries | 240 | 160 | 160–420 | 560 | Saved pane leads; `split-saved` |
| Home columns | 440 | 400 | 320–800 | 480 | PR list + work items; `split-home` |

Split handles are 9px hit areas with a 1px hairline; hover strengthens; drag or arrow keys move; double-click resets. Hiding a pane keeps its width for the session. At 1100×640 every tested screen keeps its critical controls and content visible without page overflow; secondary columns drop before primary identity columns (Work keeps Org, ID, Title and State).

### 5.6 Responsive rules and truncation

- At 125% text on 1100×640, treat the logical workspace as ~880×512. Headers wrap as whole controls; filter bars may take a second row (Inbox wraps below ~900 logical width so its 1100×640@100% bar stays on one 56px row); titles wrap or truncate with tooltips; never clip a control mid-label.
- Long names, titles, branches and emails truncate with a full-value tooltip (`help`). Never uppercase user content to make it fit.
- Large text must not push actions out of their container, overlap the Home hero's chips, or collapse an editor/chooser below its tested size. Tests cover 70/80/90/100/110/125% at 1100×640 and 1440×900 (`layout_014`).
- **Density:** flat data tables default to **Comfortable** (60px rows, 48px header) and offer **Compact** (44px rows, 44px header — the original table height) and **Spacious** (80px rows, 56px header) in Settings > Tables; Settings states the current row/header pixels (`density-hint`) so the choice is legible before closing the dialog. Home rows 40px (Latest comments / Waiting for others 56px); PR inbox rows are 80px for their three lines of content; form fields are 30px and form/fact rows 34px; dialogs scroll their body while header and footer stay put. See §4.4 for the leading/gap floor.

### 5.7 Ordering: newest update first

- **Every list of pull requests and work items is ordered by the subject's latest update, descending.** For a PR that is `updated` (falling back to `created` when `updated` is empty); for a work item it is `changed`. The most recently updated row always comes first, system-wide:
  - **Inbox:** every tab, filter combination and search result — including typed IDs/URLs — uses the same newest-updated order.
  - **Home:** `My PRs`, `To review`, `Merged, item still open`, `Plan gaps`, `News on my items`, `Done today` and the `Waiting for others` list all use the subject's latest update; the compact age shown on a row is the age of that same update.
  - **Work:** the default table order is `Changed` descending until the user chooses another sortable column.
  - **Sprint:** backlog roots and siblings are newest-changed first while children remain under their parent; taskboard cards are newest-changed first within each lane (`column_cards`), and the card counts in the lane headers stay truthful.
  - **Query:** results default to `System.ChangedDate` descending until the user sorts by another result column.
- **Ties** are deterministic: PR lists tie by id then org/repo; Work/Sprint/Query work-item lists tie by id then org; Home keeps its existing group order for rows updated at the exact same moment. Timestamps are compared as dates, not raw strings.
- **Semantic lists keep their purpose-built order:** Home `Due dates` sorts by due date, `Latest comments` by latest comment time (newest first), `In progress` by latest change; PR threads/files/reviewers/checks, Accounts/Projects and pickers keep their domain order.
- A temporary table-column sort on Work or Query can override the default while active; the default for any fresh list is always latest-updated-first.

---

## 6. Elevation, Shape and Motion

### 6.1 Elevation

The system is flat. Depth is expressed by field change and hairlines, not shadow:

1. `canvas` — the screen ground.
2. `panel` — a field sitting on the canvas: sidebars, the Home strip, fixed rails, footers, thread fields, the item facts field.
3. `lift` / `chosen` — an interactive state inside a field: hover, selected row, table selection.
4. `float` — raised dialogs, menus and the command palette, always paired with a flat scrim and 1px `t.outline`.

No box-shadow, no drop shadow, no glow, no blur, no glass. The only "depth glow" in the brand belongs to the landing page's dawn horizon; it does not enter the app.

### 6.2 Shape

| Element | Radius | Notes |
|---|---|---|
| Fields, panels, dialogs, menus, tables, code, avatars | 0 | Square corners; the default |
| Chips and tags (status, kind, branch, count) | 2px | Hard survey tags |
| Conversation thread field / replies group | 2px | The one field shaped like a tag, so nested replies read as notes inside a conversation |
| Buttons and controls | 999px pill | The only rounded control |
| Marker rules | 2px wide | Active rail cell, selected row, active tab underline |
| Dots | 6px (or 4–6px status/read marks) | Approvals, state marks |
| XT mark | SVG, traced | The only drawn brand symbol; decorative, never focusable |

No rotated shapes are used in the app. The mountain/ridge/dawn imagery is not rendered behind app content.

### 6.3 Motion

- Hover/press/tint transitions: 160ms, `cubic-bezier(.445, .05, .55, .95)`.
- Focus: immediate 2px marker rule/outline.
- Active rules and selection: instant or a short grow from the start; no bounce.
- Spinner/loading: only when a real operation is pending; the UI says what is being read.
- No looping decorative motion, no parallax, no idle animation. `prefers-reduced-motion` removes non-essential transitions; Rune's settings honor it.
- Rune's snapshot/settle harness requires stable end states; avoid infinite motion in screens.

---

## 7. Components

### 7.1 Rail

- **Geometry:** 144px open / 48px collapsed, full height, `t.panel` fill, 1px right `t.hairline`; the `navigation` role with label `Screens`.
- **Brand:** the traced XT mark in a 44px top cell (34px open, 28px collapsed), decorative and `a11y_hidden`, never focusable, no text. Rail accessible text is exactly the screen names and controls.
- **Cells:** 40px high, 20px line icons, mono 11px uppercase labels when open (hidden when collapsed); hover tint; the active cell gets a 2px `t.marker` rule at the left edge, no filled tile. Current screen order: Home, Work, PRs, Sprint, Query; bottom: Collapse/Expand, Settings.
- **Rule:** the rail follows the theme; on night it is Night Band, on daylight Ice. Active rule is amber on night and Brand Navy on daylight (never amber on light). Do not add icons for decoration; every icon is a known screen or control.

### 7.2 Top bar

- **Project switch:** a quiet underline/cell: mono `PROJECT` label, the project caption in Host (`All projects` or `org / project`), chevron; 32px high, 8px padding, hover tint, 2px marker focus. Opens a searchable menu of projects grouped with counts and an “Add account or project” entry. It never displays a user-typed name with changed case.
- **Sync:** quiet 28px icon cell with accessible label `Sync` / `Syncing`, tooltip `Read the newest data... (⌘R or F5)`, disabled while busy. Updates appear as a quiet `Get x.y.z` action when available; it opens the release page, and a browser-open failure is reported in Settings and in the notice.
- **Account chip:** sits in the footer of each screen (not the top bar), showing the current work/PR account or account count, PAT expiry warning, and opening Accounts. The current account is scoped per screen; keep it close to the footer status.

### 7.3 Page header

- **Title:** Saira 30px mixed case, `screen-title`; no eyebrow above it, no uppercase transformation. Optional one-line meta: mono/quiet `items`, `PATs`, counts, sync state, or Host subtitle. Right side: at most one primary or decision action; everything else quiet. The header never carries a second navigation row of its own.
- **Tabs:** underline tabs row immediately below, with the rule below it; if there are no tabs, the next row starts with a hairline.
- **Home:** no title band; the survey strip is the opener.

### 7.4 Buttons

| Kind | Look | Caption | Where |
|---|---|---|---|
| Primary | Filled pill, `t.fill`/`t.on_fill`; neutral hover at night (Snow → Limb Pale, pressed Mist), Brand Navy with a Navy Ink press in daylight | Mono 12px uppercase | Run, Apply, Add account or project, Comment, Submit review, Review changes, Create/Run-style commit actions. One per region |
| Decision outline | Transparent pill, 1px `t.outline`, ink | Mono 12px uppercase | Resolve / Reactivate, Vote, Comment on pull request, Mark read, Complete, merge/create/review decisions, Cancel/Close in write-review and destructive dialogs |
| Danger outline | Transparent pill, 1px `t.danger`, danger ink | Mono 12px uppercase | Delete/Abandon where a pill is warranted; quiet danger text is preferred for destructive secondary actions |
| Quiet | No ring, Host Grotesk 500 13px sentence case, `t.second`, hover 6% ink cell | Sentence case | Edit, Open, Remove, Clear, Status, Reply, Unlink, Link, Show all/fewer, Add optional/required, Mark as draft/Abandon/Auto-complete/Reactivate/Publish, Cancel in simple dialogs, Check for updates, Check again, Disable, Replace PAT, Show files, etc. |
| Quiet icon | 28px cell, 15px icon, no ring, hover cell tint | Tooltip + accessible label | Back, trail, copy, close, sync, hide/show panes |

**Rules:** Use `Look::Quiet` for secondary actions. Use `Look::Primary` once per region. A row's actions align to the content edge; quiet buttons that carry button padding must not visually inset their label far from column edges. Focus ring is 2px marker; disabled stays readable and explains why where possible. Never mix uppercase mono captions and sentence-case captions on the same row of actions unless one is a quiet secondary action.

### 7.5 Chips, status and avatars

- **Chip:** 20px high, 2px radius, 1px hairline/outline, 6px horizontal padding, mono 11px uppercase. Neutral chrome; no filled colour chips, except the semantic PR status pill below.
- **Kind chip:** neutral 2px chip with a 12px type glyph. Bug/defect uses `t.danger`; user story uses `t.active`; task, feature, epic, test and issue use `t.second` (issue may use danger). The type label is `t.second`. No blue/gold/purple/orange/teal boxes.
- **Status:** icon + Host word in `t.ink`, except blocked/removed/failed which use `t.danger` and an Error icon. New/Active icons carry Limb; Resolved/Closed use neutral checks/circles. Work-item status keeps this quiet form.
- **PR status pill:** the ADO-like lifecycle label in mono 11px uppercase: Active (blue half-circle), Draft (ink pencil, neutral tint), Auto-complete (blue clock, blue tint), Completed (muted check, muted tint), Abandoned (Error x-circle and Error text). It is a 20px 2px-radius outlined pill with a ~10% semantic tint. It appears in the review header meta row and at the start of the Inbox row title line, so the same state reads identically on both surfaces. Amber is never used; on daylight the blue is Glacier Ink and the red is Deep Red.
- **Avatars:** five fixed square sizes — 18px inline meta/menus, 22px dense lists and tables, 24px bylines and identity rows, 28px account cards, 36px Inbox rows — Brand Navy fill, 1px hairline (Snow 10% night / Navy Ink 8% daylight), Saira 760 initials in Snow; photo avatars are cropped square. Initials use one fixed step per size (8/10 at 18–20px, 9/11 at 22–24px, 10/12 at 28px, 13/15 at 36px), never fractional scaling. Avatars are decorative (`a11y_hidden`); the adjacent name carries the accessible text. Unassigned/nobody never renders a fake avatar.
- **Figures:** Saira 760; labels are Host/mono secondary, and tabular digits are reserved for `DATA` (Martian Mono with `tnum`). Use the token sizes (88/60/28) or a smaller existing body style, never an arbitrary display size.

### 7.6 Fields, inputs and pickers

- Single-line inputs are flat underline fields; `field(k, focused, input)` supplies the marker/hairline rule. Text inputs inside dialogs follow the same rule; do not wrap them in square boxes.
- Textareas are flat, grow with content up to the screen's limit, keep the caret and selection visible, and use Host Grotesk 14/22 with zero horizontal inset, so read and edit modes share a left edge. Code/WIQL uses `CODE` (11/20).
- Pickers use the underline trigger; the menu is a raised field with 28–32px rows, square corners, checked/selected state (marker tick/rule or `t.chosen`), hover tint, focus ring. Combobox search sits in an underline field at the top of the menu.
- Tags/mentions are 2px quiet chips, never coloured blobs. A tag/chooser opened inside an editor does not steal focus from the surrounding flow.
- Keyboard: Enter activates the focused control inside the menu or moves to the next field per the screen's rule; plain Enter never sends/confirms a write; `⌘↵` confirms where the app defines it. Escape closes/backs out one level.

### 7.7 Tables and lists

- Header: mono `LABEL` 11px uppercase in `t.second`; table headers are 44px (Compact), 48px (Comfortable) or 56px (Spacious); no filled header band; hairline below.
- Rows: flat data tables are 60px by default (Comfortable); Compact is 44px and Spacious 80px. Home rows 40px, Latest comments / Waiting for others 56px; item/inbox rows taller for their content. Ledgers and Home lists separate rows with 1px `t.hairline`; the flat data tables (Work, Sprint backlog, Query results) draw no row rules, so selection, hover and spacing carry the scan. Selected rows use `t.chosen` on panels/lists and `t.lift` on canvas tables (night: Navy Ink; daylight: Ice/Snow as defined), always with the 2px marker left rule. Hover is a neutral 4–6% ink tint — never amber and never an amber border/outline. No zebra stripes.
- Text cells: Host titles (ink), mono IDs/numbers/dates/stats (`DATA`, tabular), secondary metadata `t.second`. Numeric columns right-align where the model is numeric; missing-plan cells say `Missing` in Error with a full label for assistive tech.
- **Columns:** ID and Title are the row identity and always show; every other column in Work, Sprint backlog and Query results is optional. Each list carries a quiet `Columns N` control (icon + visible count + chevron) that opens a checklist of the columns active in that context; `Show all columns`, `Reset table layout` and `Table settings...` close the menu. Toggling keeps the menu open, Escape closes it and returns focus. Work's menu follows the current scope: Org appears only with All projects and Missing plan replaces Changed while the missing-plan filter is on. Query's Columns control edits the query's returned columns; ID and Title stay locked. Settings > Tables owns density and the per-table checklists, order and reset; changes apply immediately. Table column order and resized widths persist for Work/Sprint and via query columns plus saved widths for Query; drag a divider to resize and double-click it to reset that column's width. The test key is `tables`.
- Tree/file rows: mono stats, Host names, 2px square read indicators where real read state exists, selected file's 2px marker rule. Do not invent read ticks or counts that are not in the model.
- On narrow panes, drop descending optional columns (Work: type, changed first; missing-plan: gate columns first) before primary identity columns (Org, ID, Title, State); ID and Title never drop, and the last remaining column never drops. Truncate with tooltips rather than clipping.

### 7.8 Thread cards and conversation

- Each thread lives in a flat Night Band field (1px hairline, 2px radius) on Overview; the root comment sits at the top, replies nested under a left rule and tinted group with a `1 reply` head. Same-author replies remain replies and are labelled `Replied`.
- The reply/composer group is part of the thread; `Reply` is a quiet action; `Resolve`/`Comment` keep decision pills. The composer is a flat underline input; attaching/pasting images and draft markers use quiet controls and mono `Draft`/`Not sent` labels.
- Evidence/previews are only shown when real image data exists; schematic placeholders are never presented as screenshots. Reviewer/description/work-item sections follow the Saira section-head + hairline pattern.

### 7.9 Dialogs, menus, palette and notices

- **Dialog:** square `t.float` field, 1px `t.outline`, 20px padding, title in `PANEL_TITLE` (uppercase mono-like Saira caps) or an existing keyed dialog title; body scrolls when needed; footer pinned with Cancel/Close (quiet in most dialogs; an outline pill beside the primary/destructive action in Review changes, Delete and Errors) and the decision pill(s). Widths: Settings 1120 (less in a small window, with 24px clear on each side), Delete/Leave 520, Merge 560, Plan/Submit/Many 640, Create/Palette 680/720, Review 720 (880 conflict), Keys 760, Breakdown 860. All fit inside 1100×640 with ≥10px clearance below the action and ≥19px horizontal text inset.
- **Palette:** query at the top on an underline field, hairline list of options with mono/shortcut detail, selected option `t.chosen` + 2px marker rule; empty state says `No results` with a plain hint; waits read `Reading Azure DevOps.` with a real pending mark.
- **Menus:** raised field on a flat scrim; 28–32px rows; checked/selected marker; keyboard closed by Escape; focus returns to trigger.
- **Notice/toast:** pinned bottom-right, 2px radius, `t.lift` fill, `t.outline` border, role `status`; optional quiet action; auto-dismiss (8s, 20s with action); sits above the footer.
- **Keys/Leave:** keys dialog is two columns with filled mono keycaps (no outline); leave dialog lists unsent counts and defaults focus to Keep working with `Quit` requiring an explicit decision.
- Scrims are flat alpha, never blurred. Dialogs do not cast shadows.

### 7.10 Empty, loading, stale and error states

One voice and one layout for all of them:

- **Title:** Saira mixed case via `ITEM_TITLE` or a screen's existing empty heading (`No pull requests here`, `No work items`, `No results yet`, `Reading work items`).
- **Body:** one Host Grotesk sentence in `t.second` explaining what is true and what to do next. No exclamation marks, no internal jargon, no fake data.
- **Action:** zero or one quiet/outline action (`Try again`, `Choose a project`, `Add an account`), with its shortcut if one exists.
- **Loading:** say what is being read (`Reading pull requests`, `Reading the sprint`, `Reading 2 accounts, 3 organizations`). A pending mark is shown only while a real operation is pending; no fake skeleton numbers.
- **Stale/error:** keep previously loaded data visible where safe, state `Not updated since …` and the error in a footer or inline field, with a quiet retry. Errors from several orgs collapse to one line per org; detailed errors open in the Errors dialog.
- **Preview panes:** when no row is selected, the pane says `No item selected` and `Select a row to read it. Press Enter to open it.` — centered, compact, never a large empty card.
- **Permission-limited:** read-only states explain why (demo, missing scope, failed account) and hide or disable writes; do not show controls that silently fail.

---

## 8. UX patterns and screen flows

### 8.1 Shell and navigation

- **Screens:** Home, Work, PRs (Inbox), Sprint, Query. `1`–`5` with ⌘ switch screens; the rail shows the current screen with a 2px marker rule. Settings (`⌘,` via palette/rail) and Accounts (footer account chip) are global surfaces.
- **Project scope:** the top-bar project switch filters Home, Work, Inbox, Sprint and Query; `⌘P` opens it, `⌘0` selects All projects. A chosen project persists across screens for the session; typing in the project menu filters by project, org or account. Changing scope drops data that does not belong to the new scope but keeps drafts where the model allows it.
- **Sync:** `⌘R` or `F5` re-reads lists, Home and the open item/PR; the Sync control reports `Syncing` and disables while busy. A failed sync keeps old rows and says what failed. The app also shows changes by others by itself: it looks every 2 seconds while the window has focus and refreshes all lists every 2 minutes.
- **Focus:** startup and programmatic screen opens do not draw a focus ring; keyboard navigation and Tab do. A screen opened from Home returns there on Escape; a screen opened from the list returns to the same row.

### 8.2 Home — “What needs you now?”

- **Purpose:** answer “what needs me?” before the day starts. Home is a survey, not a dashboard of charts.
- **Opener strip:** one 256px-high (228px when the window is shorter than 720px) hairline-bordered band with 16px cell padding (12/10 in the tight layout), three cells:
  - **Needs you** (flat Brand Navy field): Saira section head; huge Saira count; “8 new since 15:12” or “Nothing new”; a flat survey of waiting time (2d → now on a log scale) with one equal-height 2px mark per waiting PR — Error for failing checks/conflicts, the on-navy current marker (amber at night, Limb Pale in daylight) for the rest. Marks landing on the same moment stack at the “now” edge, and the quiet label reads `Time waited · N untimed` when any waiting row has no timestamp. Quiet cause chips (`2 to answer`, `2 failed checks`, `1 author reply`, `4 to review`) jump to the first matching row; `N in other projects` jumps to all projects. At narrow screens the tick plot is hidden and the count uses the 60px figure so the hero stays intact at 125%.
  - **My pull requests**: Saira section head + open/draft total; four hairline ledger rows (`In review`, `To answer`, `Blocked`, `Ready`) with Saira counts and Host labels; a row with items opens the first matching PR (or the Inbox Mine tab for In review); zero-count rows are quiet. No bar chart, no gradient.
  - **Due dates**: Saira figures for Late (Error) / Today (marker) / Next 7 days (ink); a hairline list of items due in the next 7 days, with the overdue value in Error, today in marker, future in secondary; each row opens its item.
- **Below the strip:** two resizable columns on wide windows, one scroll on narrow. Groups are flat Night Band fields with a 1px hairline, 16px inner padding and a Saira section header: `My PRs`, `To review`, `Merged, item still open`, `Plan gaps`, `News on my items`, `Done today`, plus `Latest comments`, `Waiting for others`, `In progress`. Every PR and work-item group — and `Waiting for others` — is ordered by the subject's latest update, newest first (§5.7). Standard rows are 40px, hairline-separated, with mono repo/id, a Host Grotesk 500 title, reason/facts and a compact age taken from that latest update; `Latest comments` rows and the half-width `Waiting for others` rows are 56px two-line rows so the full title/comment gets width (the waiting holder and age sit on the line above the title). Reason dots use Error only for failed/conflicting rows, the marker for new/personal comments, Limb for ready, and neutral ink/Mist for plan gaps. Selection uses `t.chosen` + the left 2px marker rule (never a bottom marker line). `Show all N` / `Show fewer` is quiet. The selected row's Enter action is shown in the footer.
- **States:** `Reading 2 accounts, 3 organizations` while loading; a read failure keeps old rows and shows `Not updated since …: <error>` with quiet Try again; all-clear shows `All clear. No pull request waits for you.` in the hero, `Nothing needs you now.` in the body and `Checked …`.
- **Keyboard:** ↑/↓ move the selected row, Tab moves to the next group, Enter opens the subject, `x` hides the selected row and moves selection, `1`–`5` switch screens. No fake avatars for status-only rows.

### 8.3 Work — list, filters, preview

- **Purpose:** find and inspect assigned work items across projects, and open an item for full reading/editing.
- **Header + tools:** a 56px Saira `My work` header row with mono count/scope/filter meta (`N of M items · scope · K filters`), spanning the list and preview, and a quiet `Columns N` control at the trailing edge; Sync stays only on the top bar. Search is an underline field (`/`), Filter is a quiet toggle with an active count, and Clear is quiet. Opening Filter reveals a Night Band panel with flat underline pickers for Org, Type, State, Iteration/Area/Sprint, Assignee (searchable people combobox) and Tags, plus a title-contains field; `Clear all` is quiet and `Apply` is the single primary pill (outline while running). Filters combine across facets and OR within a multi-select facet; the summary line states the active conditions. At 1100×640 controls wrap/fit within the list pane.
- **Table:** flat table without row rules; ID and Title always show; Org (only with All projects), Type, Assignee, State and Changed (or Missing plan while the missing-plan filter is on) are optional and chosen per table (§7.7); the default order is latest `Changed` first until another column is chosen (§5.7); active row `t.lift` (Navy Ink on night, Ice on daylight) + left 2px marker; row keys are `{org}/{id}`; click selects, Enter opens the item screen; `x` marks items for bulk actions and shows the marks bar. Title search ignores filters; an ID or URL resolves directly and shows matches across orgs when ambiguous.
- **Preview:** Night Band field. The Saira title is a single editable field (the only title; no duplicate Title fact). Its quiet header row carries `org` (≥400px), `#id`, kind chip, status, `rev` (≥360px) and `Open`; facts follow as a hairline ledger, then description/criteria prose. Inline editing stays in the preview (state/assignee/sprint/remaining/estimate/dates/title/description/criteria) and validates inline. The footer only shows pending/problem text when relevant, then quiet `Delete` (or quiet `More` under 400px) and `Review changes` (primary when there are changes; outline/disabled otherwise). `Review changes` opens the write preview; no write is sent without it. At narrow preview widths (<310/400) the action bar switches to a compact Review/More arrangement; keep all keys and actions inside the pane.
- **States:** no account (add/enable account action), reading, no items, no matches, filter errors, missing-plan sorting/highlighting, unsent changes count, stale read footer. The footer shows loaded orgs and accounts; errors open the Errors dialog.

### 8.4 Work item detail

- **Header:** quiet back/trail arrows; `org / project` mono breadcrumb; Saira route `#id` in marker plus mixed-case Saira title (editable in place); meta row of kind chip, status, assignee (square avatar), and `Changed … · rev N`. The title wraps to two lines; nothing pushes actions off-screen.
- **Main column:** Description, Acceptance criteria, Comments, Files, History; Saira uppercase section heads, hairlines between sections, Host prose with Markdown/code/table rendering. Comments show author, time, body and inline edit/delete only on your own comments; reply/composer is inline and flat. Attach files, Paste a screenshot and Add comment are quiet secondary actions; editing a comment offers Save comment (primary when valid, quiet and disabled when blank). Empty sections stay compact (`No text.`, `No comments.`, `No files.`, `No history.`) with one quiet action.
- **Side field:** Night Band field with hairline-separated facts rows: label (mono 11, second) + value (Host 14, ink), with underline pickers for editable fields, avatar rows for people, tag chips, and a parent row. Children and Links are lists at the bottom of this field (`No children.`, `No links.`) with quiet Open/Add/Remove/Unlink actions. At narrow widths it remains 280px min and scrolls; unavailable fields are shown as read-only notes rather than dead inputs.
- **Safety:** read-only/demo/error states hide or disable edit/delete; field validation is inline; `Review changes` previews all edits before writing; unsaved edits can be parked; Esc returns one step, `j`/`k` move between items, `⌘[` follows the trail. Comment pictures and attachments use the existing real upload flow; no placeholder evidence.
- **States:** loading, failed read with retry and no destructive controls, not-in-filter chip, pending changes in footer, errors dialog.

### 8.5 PR inbox

- **Purpose:** triage pull requests across accounts and projects. Three tabs: Mine, Active, Completed (never Abandoned).
- **Header/toolbar:** Saira `Pull requests` + scope meta; underline tabs with counts and `t.marker` active rule; flat underline filter triggers for repositories, creators/contributors and statuses with checkbox-style menus that stay open for multi-select; underline search on the right. The bar stays on one row (≤56px) at 1100×640@100%; below ~900 logical width it wraps to two rows. Active filter count is shown; `Clear filters` is a quiet icon action; filters within a facet are OR and across facets AND. Mine hides the creator filter and clears it on tab switch.
- **Rows:** 80px hairline-separated rows, sorted by latest PR update newest first in every tab/search/filter (§5.7), with a 36px square author avatar and a three-line identity block separated by 6px gaps: a small mono place label at the top (`org / repo !id into target`, original casing, with the source → target tooltip), then the PR **status pill** followed by the Host title, then the author · main-contributor line (square contributor avatar + `main contributor: …` when known). The pill shows Active, Draft, Auto-complete, Completed or Abandoned on every row, with a faint matching row tint and the `help`/aria sentence as reinforcement. Fixed right slots carry comment state (`n unresolved` / `Resolved`), the conflict flag (Error, with `Merge conflicts` copy) and updated recency. Contributors show a small square avatar beside their name only when known. Rows are options/buttons; click opens the PR on Overview, `/` searches across tabs, Esc clears; typed PR URLs queue and resolve asynchronously with `pr-missing` status. The author stays on Mine rows because the list contract tests require the author in the row text; do not drop it for density. The place label is a small mono label, not an uppercase heading: repository and branch casing must never be transformed. In the smallest window at 125% logical width the right-hand cells compact (vote becomes a dot, conflicts an icon, comments an icon + open count, Updated drops its prefix) so the 36px avatar, status pill and title keep their room; the full wording stays in tooltips, aria labels and the row's accessible name.
- **States:** reading, no matches (hint to clear filters/search), no PRs in tab/scope, filter errors, missing contributors read lazily. Footer shows the scope hint, missing/read status, account count and `n of m` scope count.

### 8.6 PR review

- **Header:** back (unless from Home); Saira route `#id` in marker + mixed-case Saira title (one line, truncated with full tooltip); meta starts with the **status pill**, then creator · org/repo (truncating with room), then branch relation `target ← source`, conflict warning if any. The pill follows the PR on every page: Active / Draft / Auto-complete / Completed / Abandoned. Row two: underline `Overview / Files / Activity` tabs with counts, optional Files controls, pill segmented `Unified / Split`, Vote (decision outline) at the right. Opus's Phase 1 verdict applies: keep the route/title as one unit, title dominates, quiet actions below.
- **Overview:** Saira section heads; the state line and admin actions remain where the workflow expects them and are restyled — `Mark as draft`/`Publish` are quiet text, `Abandon` is quiet danger text, `Reactivate` and `Complete` are outline pills. The state line is followed by an always-visible **Auto-complete row**: mono `AUTO-COMPLETE` label, an `On` / `Off` / `Not available` state chip with a status dot, a helper sentence (`Set by …` and pending checks / conflicts when on, `Turn it on…` when off, `Publish this draft…` for drafts), and a `Turn on` / `Turn off` outline pill for an active writable PR (disabled `Turn on` on a draft). Turning on opens the merge-options dialog and then the write preview; turning off opens the cancel preview. Completed PRs say auto-complete and abandon no longer apply; abandoned PRs say to reactivate, and the row above carries `Reactivate`. The conflict callout is a flat Error-ruled field with file list and quiet toggles. Description/Work items/Comments/Reviewers follow Saira + hairlines; Reviewers is a Night Band field filling the sidebar (200–260px); thread cards/replies as in 7.8; composer/reply keys and hierarchy preserved; no fake review score/evidence.
- **Files:** flat toolbar with underline compare fields and changes-since control, flat hairline file tree (grouped paths, read state if present, selected 2px marker), diff header with directory/filename, chip and `+n −n`, quiet actions; Martian Mono code on hairline rows with diff grounds, split/unified, wrapping split lines, hunk headers, line numbers. The tree header (`Files`, read count, `Unread` checkbox, hide-files icon) adapts to the tree width: full read count at wide widths, compact `FILES n/m` and shortened `Unread` below, and a 28px icon-only Unread target when tight. Tree/diff split handle, hide/show panes and read state keep their keys (`read-count`, `unread-only`, `hide-files`, `show-files`, `tree-pane`). Long paths and narrow panes wrap/truncate with tooltips.
- **Activity:** Builds, Pushes and Commits as hairline ledgers with Saira section heads/counts; no double rules; no fabricated timeline grouping beyond the model. Conflicts/draft/merge states stay truthful.
- **Draft bar:** 48px, `t.panel`, top hairline; draft count + vote summary, since-last-review chip, account chip, hint text, quiet `Show all files`, primary `Submit review` when a draft/vote change exists; disabled state explains. `Submit` opens a 640px confirmation naming the writing account, org and vote change; `new-push` blocks and offers the new-push path; `⌘↵` from Overview opens submit/adds to draft; Enter never sends.
- **Dialogs:** vote menu, merge/auto-complete, new PR, conflicts, submit, link work items, reviewers; all preserve their keys and fit 1100×640. Merge dialog defaults to deleting the source branch and not closing linked items; it names the account/org and warns about conflicts.
- **States:** loading, partial PR (binary files noted), errors with retry, no changes, conflicts, draft, abandoned/completed, read-only/live mode.

### 8.7 Sprint

- **Header:** Saira `Sprint` title integrated with the team picker, prev/next quiet arrows and sprint picker; underline `Backlog / Taskboard` tabs; quiet `Columns N` (backlog only) and quiet status filter. At 80–125% every control stays inside the window.
- **Totals:** hairline strip with date range, work days left, item/card count, remaining hours on open items, and a quiet missing-plan toggle with Error count when >0.
- **Backlog:** flat hairline table with parent/child nesting and configurable state/assignee/remaining/estimate/start/finish columns (ID and Title always show, §7.7); missing-plan cells say `Missing`/`N gaps` in Error; selection and unsent marks follow Work. Roots and siblings are ordered newest `Changed` first while children stay under their parent (§5.7). Clicking a row selects; Enter opens the item; `A` adds a task under the selected story with inherited sprint/area/parent.
- **Taskboard:** lanes for states (New/Active/Resolved/Closed etc.) are hairline-divided fields on canvas (no floating rounded boxes): Saira lane header + count, and each card is its own 1px hairline-outlined field separated by small vertical gaps (not rows in one table). Cards are ordered newest `Changed` first within each lane, and lane counts reflect the cards shown. Cards carry a Host task title, mono id/assignee/hours and a parent story line; the selected card gets the chosen fill and a 1px marker outline on all four sides, and the lane being dragged over gets a 2px marker edge; drag between lanes or Shift+Left/Right moves state as an unsent change through Review; invalid transitions explain; lanes scroll inside the board, not the page. One footer hint bar (drag/keyboard hint + notes + account), not stacked hint bars. `B` toggles view, `[`/`]` change sprint, `A` adds.
- **States:** reading, no sprint, no items, failed sprint read hides stale totals/controls (no stale numbers), read-only notice, notes (e.g. missing scope) as Error text with details, errors retry.

### 8.8 Query

- **Layout:** saved-queries Night Band field at left (resizable, narrow default 160) with a quiet underline search and hairline tree; builder/results pane on the right.
- **Builder:** Saira `Query` title in the first toolbar row, with the name field beside it and script/unsaved/stale meta; actions: `Run` is the one primary pill; `Save on this Mac`, `New query`, `Edit query`/`Remove` are quiet. WHERE clauses sit on hairline rows: And/Or is a quiet mono toggle, field/operator are underline pickers, value is an underline field/picker, swap/parens/remove are quiet icon cells; `Add row` quiet. `Rows / WIQL text` and `Flat list / Tree` are compact pill segmented controls (not page tabs), and `Columns N` is the same quiet Columns control as the other tables; it edits the current query's returned columns and keeps ID and Title locked. Clause rows wrap at narrow widths without overflowing.
- **After Run:** clauses collapse to one-line `query-summary` with quiet `Edit query`; the mode/shape controls stay on a single toolbar; results appear as the same flat hairline table as Work, ordered newest `Changed` first by default (newest first within each sibling group for a tree query), with count/stale/dropped notes in the footer. The query's returned columns are also editable from Settings > Tables > Query results; ID and Title stay visible, and changing them updates the query definition. While Query shows WIQL text or the text does not parse, those column controls are disabled with an explanation so hand-written WIQL is never overwritten. Rerun never flashes the editor back; switching Rows ↔ WIQL keeps text and marks stale when different.
- **States:** no results yet, no items match, running, query error, saved-query read error with retry, save success notice (local only, Azure DevOps not changed), long query name/value handling.

### 8.9 Accounts and Settings

- **Accounts screen:** one compact header row: Saira `Accounts` title + `accounts-state` Host count inline (`N PATs, N organizations, N projects`); quiet Settings/Import; one primary `Add account or project` pill (outline while busy). **Projects** is a flat Night Band ledger: Project / Work account / Code account, underline pickers (≥190px), quiet Confirm when edited and quiet danger Remove. **Accounts and PATs** is one flat Night Band ledger of hairline-divided account records (not stacked cards) with a square avatar, email on org, PAT expiry/last-check mono metadata, quiet Check again / Replace PAT / Add project / Disable / danger Remove, and a 4-column Project / Work items / Code / Build access ledger; findings and remediation appear once per account inline, not repeated per project; trouble fields use a flat Danger rule. The add-account flow is a constrained step ledger (Address → Scopes → Token → Access → Projects → Summary) with a quiet Back/Cancel, a loading mark and one primary Next/Save (outline while busy); shared warnings shown once; PAT never displayed or written to logs; keyboard-only flow works.
- **Settings:** 1120px dialog. Each group is one row: name and short note in a 200px column on the left, controls on the right, a hairline between groups. **Mode** (Dark / Light) is its own group, apart from the themes, and follows the system until a mode is clicked. **Theme** is four cards, Night Ascent, Gruvbox, Kanagawa and Catppuccin; each card is a small picture of My work in that theme's own colours for the current mode, and names the variant where the family has one (Kanagawa Wave/Lotus, Catppuccin Mocha/Latte). The current card has a 2px marker edge and a tick. Cards go two to a row when the control column is under 760px. **Font family** has two searchable lists of the installed fonts, with a sample of each family in its own face, and a live sample of title, text and data below. Data and code lists the monospaced families first. A picked family that is not installed is named in Danger ink. **Text size** is 70/80/90/100/110/125. **Tables** is a compact block: Row density pills (Compact / Comfortable / Spacious) apply to all three data tables and are followed by a live `density-hint` naming the chosen row/header heights ("Comfortable · 60 px rows · 48 px header · all tables"); Columns for tabs (Work / Sprint backlog / Query results) switch the checklist below; ID and Title render as static locked `Always shown` rows and optional columns as two-column checkbox rows with up/down reorder buttons (28px) and help on context columns; `Show all` and `Reset table` are quiet pills (disabled when they would do nothing); a count line and short context hint explain saving and Query's definition edit. Notifications are square checkboxes in two columns; the version/update block has quiet Check for updates, a status sentence and quiet Open release when available. Defaults: Night Ascent (following the system mode), the XTStack default fonts, scale 100%, rail open, Comfortable density (60px rows). Theme, mode, font, scale and Work/Sprint table layout, density and widths apply immediately and save on this computer; Query columns save with the query on this Mac. Opening Settings from a list selects its table tab; opening from a Columns menu selects the tab and focuses it. Esc closes and returns focus.
- **Remove/PAT dialogs:** 520px decision dialogs naming the account/project; destructive confirm is disabled until explicitly chosen; PAT replacement refuses another account's token and keeps drafts.

### 8.10 Command palette, keys, dialogs and notifications

- **`⌘K` palette:** underline query field autofocused; results grouped by action type with mono detail; commands cover navigation, new pull request, sync, project switch, review/submit/breakdown/marks, copy link, accounts, settings, theme, keys. `↑/↓/Enter`; no `New item` command or `⌘N` (removed deliberately). Esc closes and restores focus.
- **`?` keys:** two-column reference (screen / everywhere) in a 760px scrollable dialog with real keycaps; `Close` focused; Esc closes.
- **Dialogs:** Create item (720) has identity, planning and prose groups; required fields inline; review step before create; `⌘↵` continues/confirms; plain Enter never sends; failed/unsure saves keep the dialog and say what happened. Delete (520) requires typing the ID; `⌘↵`/Enter never delete. Review changes (720, 880 conflict) previews every change with old → new and conflict details before write; expired review can be rebuilt; off-schema markdown is read-only. Errors (640) lists one line per org, token/retry links, last complete read. Leave (520) lists unsent counts, defaults to Keep working, Quit requires explicit activation.
- **Bell:** last control of the top row, 16px bell with a marker dot and a mono count when something is unread; `⇧⌘N` toggles it. The 440px panel lists the last 200 notifications, newest first: unread dot, kind icon, what happened, title, age. Read rows stay, in second ink. `Mark all read` shows only with unread rows. When the system blocks the banners, a row on top says so and `Allow` opens the system settings. At most 5 banners for one read; the rest is only in the list. In Settings, under the switches, `Send a test banner` posts one that is not news, and a line says what to check when it does not show.
- **Notices:** bottom-right, role `status`, quiet action to jump to the affected item/screen; auto-dismiss; never replace an unrelated notice.

### 8.11 Write safety and state

- No write is sent directly from a list or form. Every create/edit/comment/review/merge/delete path goes through a review or confirmation step; the writing account and org are named; `⌘↵` is the confirmation shortcut; plain Enter never confirms a destructive or remote action.
- Unsent edits stay in the draft when a read fails, a new push arrives, a project changes or a late reply races an edit. The footer/marks bar states how many items have unsent changes, and leaving warns with counts.
- Demo mode never writes and says so (`DEMO: sends nothing` style); live read-only accounts hide/disable writes and explain why.
- Errors are shown where the action happened (inline field, dialog error, list footer) and in the Errors dialog for multi-org reads. No silent failures.

---

## 9. Voice and content

- **Plain business words.** Use the names people use in Azure DevOps: work items, pull requests, reviewers, checks, sprint, query, project, account. No climbing vocabulary in app labels (no “base camp”, “summit”, “route” in buttons); the mountain is the picture, not the copy.
- **The title is the subject.** A row's accessible name is a sentence: what it is, who, what state, how old. Hover help repeats the full value where truncation occurs. Labels are explicit: `Project`, `Vote`, `Filter`, `State`, `Changed`.
- **No fake facts.** Never fabricate a review score, merge threshold, evidence thumbnail, read tick, status count or teammate. If the model lacks it, omit the widget and say what is known. Score/threshold/evidence visuals from the prototype stay out until the model carries real data.
- **Counts and agreement.** Counts in headings/footers match the rows actually shown and the scope; a scope count is labelled as a scope (`n of m` in the current scope), not confused with a tab count. Empty and loading states never show old numbers as if current.
- **Time and names.** Keep user casing and project names exactly as entered; preserve branch names and paths as written. Relative ages on Home are compact (`19m`, `1h`, `2d`); list recency says `Updated Today / Yesterday / weekday / date`; record timestamps use local day/time as the surface already labels them. Do not introduce a raw ISO timestamp into a display row; keep full values in tooltips where needed.
- **Tone:** calm, specific, direct. No exclamation marks, no cheerleading, no blame. Errors say what happened, what is safe, and the next action. Empty states are facts, not jokes.
- **Buttons:** decision pills use short uppercase mono verbs/nouns (or the existing PR state labels); quiet actions use sentence-case verbs matching the target (`Edit`, `Show all`, `Check again`). Keep existing key-linked labels where tests or muscle memory rely on them.

---

## 10. Accessibility and keyboard

- **Contrast:** ≥4.5:1 for all visible enabled text in both themes (see 3.4); no colour-only meaning; focus 2px marker with offset; selected states have both fill and rule/aria.
- **Roles and names:** every control has a role, accessible label and key; `role="tab"`/`tablist` with `a11y_selected`; list rows are options/buttons with sentence labels; groups are `role="group"` with labels; dialogs are modal with a title and close; live status/errors are announced as status; avatars are hidden from the tree; decorative marks are hidden.
- **Keyboard:** all controls are focusable with a visible ring when navigated by keyboard; pointer/programmatic opens do not show a ring; focus is restored on dialog close; Tab order follows visual order; split handles are tab stops with arrow keys and reset; Esc backs out one level; Enter follows the screen's rule and never sends/confirms a write; `⌘↵` confirms where defined.
- **Global keys:** `⌘1` Home, `⌘2` Work, `⌘3` PRs, `⌘4` Sprint, `⌘5` Query, `⌘K` Go to, `⌘P` project, `⌘0` all projects, `⌘R`/`F5` sync, `/` search, `?` keys, `x` mark, Esc back.
- **Screen keys:** Home ↑/↓/Tab/Enter/x; Work `/`, Enter, `x`, arrows; Item `j`/`k`, `⌘[`, Esc, page scroll; Inbox `/`, Esc, Enter; Review `v` mark the current file read, `V` (Shift+v) mark it unread, `f` files, `]`/`[` file, `t` thread, `n`/`p` next/prev (following the Inbox's newest-updated order), Enter/draft, Vote menu via Tab to Vote and `1`–`5`, `⌘↵` submit; Sprint `[`/`]`, `b`, `a`, Shift+←/→; Query Enter/`⌘↵` run, Esc; dialogs Esc/`⌘↵` per rules. Shortcut hints stay in footers/tooltips, not decorative badges.
- **Targets:** interactive cells ≥24px with 28px preferred; primary/decision pills 28px; row hit areas ≥40px on Home and ≥44px on Work/Sprint/Query (PR rows 80px); split handles 9px; checkboxes 16px inside ≥28px rows; no tiny icon-only controls without labels/tooltips.
- **Text scaling and reduced motion:** layouts hold at 70–125%; motion is removed or reduced with `prefers-reduced-motion`; no essential information is carried only by an animation.
- **Audit:** all scenes pass `rune_kit::a11y_audit` (known Rune issues excluded: split handles `SmallTarget`, `diff` `FocusRoleMismatch`, `all` `LabelInNameMismatch`); `design::screens_pass_the_accessibility_audit` guards this.

---

## 11. Do's and Don'ts

### Do

- **Do** keep the XT mark in the rail, the 2px marker rule on current items and the Saira title/route/figure voice. That trio is the app's identity.
- **Do** use `tone(dark)` tokens and `parts` helpers; add a shared token/helper rather than a one-off hex or style.
- **Do** use `screen_title` + `screen-head` + underline `page_tab`s for a new screen, and keep all existing keys, roles and keyboard flows.
- **Do** use flat underline fields for inputs and pickers; quiet Host sentence-case actions for anything that is not a decision.
- **Do** pair a selected fill with a 2px marker rule and an accessible selected state.
- **Do** let content breathe: hairlines, gaps, section heads, 16px card and pane padding, 14px taskboard cards, 30px fields, 16px gutters. Low density is part of the identity; keep it in empty states and headers, not by hiding work.
- **Do** verify both themes, 1100×640, and 125% text after any layout change; capture a screenshot and inspect it, not just the tests.
- **Do** preserve write safety: review before write, name the account/org, `⌘↵` to confirm, plain Enter never sends.

### Don't

- **Don't** use shadows, glows, glass, blur, gradient fills, gradient text, rounded card stacks or decorative illustrations behind data.
- **Don't** use amber for warnings, generic icons, section labels, large fills, link colours at rest or anything on light surfaces (except the XT mark's check).
- **Don't** use green, gold, purple, orange or teal chip boxes; no rainbow. Icons may hint semantic hues only as defined in 7.5.
- **Don't** set body copy, titles, names, branches or user content in uppercase; don't use mono for prose or Saira for paragraphs.
- **Don't** put labels above headings (no eyebrows/kickers), add marketing headlines or climbing words to app controls, or make a screen title a slogan.
- **Don't** add a pill to every action; if everything is a pill, nothing is a decision. Don't leave secondary actions with a stray outline after switching to quiet.
- **Don't** show invented numbers or widgets: no fake score, threshold, evidence preview, read tick, reviewer status or teammate. Do not add “merge ready” decoration before the real gate exists.
- **Don't** make the UI shout with tiny grey text, 7–9px labels, 1px hairlines on top of 1px borders (double hairlines), or floating active rules. Align rules to one line.
- **Don't** break the behaviours: keys, ARIA roles, focus gating, Enter vs `⌘↵`, review-before-write, drafts kept on failure, project scoping, filters, split pane widths, and the existing keyboard map. Don't change tests to fit a visual idea.

---

## 12. Implementation map

### 12.1 Source of truth

- **Tokens and kit:** [theme.rs](crates/xtstack-ui/src/theme.rs) — Night Ascent, Gruvbox, Kanagawa and Catppuccin palettes (dark/light), typography roles, the installed-font list, the `space` ladder plus shared fact/form metrics, keybind/text-area/dialog/button/field/table style, per-theme font Kit cache, diff grounds, contrast helper, and the active-appearance scope used by `view`. Every gap, padding and inset in `crates/xtstack-ui/src` now names a `space` token or a shared metric; only zero and the 1px optical palette-list edge remain bare numbers.
- **Primitives:** [parts.rs](crates/xtstack-ui/src/parts.rs) — `Look` (Primary/Outline/Danger/Quiet), `pill`, `pill_exact`, `screen_title`, `section_title`, `page_tab`, `segmented` (the app's 13/20 replacement for Rune Kit's 13/13 control), `field`, `rule`, `chip`, `kind_chip`, `status`, `avatar_at`, `avatar_fallback`, `person_avatar*`, `picker`, `picker_full`, `icon_pill`, `fact`, `words`, `label`, `note`, key hints.
- **Shell:** [lib.rs](crates/xtstack-ui/src/lib.rs) — rail (XT mark, marker rule), top bar (project switch, update, sync), screen dispatch, dialog/layer composition.
- **Panes:** [panes.rs](crates/xtstack-ui/src/panes.rs) and [app/panes.rs](crates/xtstack-ui/src/app/panes.rs) — split handles, defaults, limits, save/restore.
- **Screens:** `dash.rs`/`glance.rs`/`facts.rs` (Home), `work.rs`/`grid.rs`/`changes.rs` (Work list, preview, table, and diff algorithm; the review-diff rendering is in `work.rs`), `item.rs`/`text.rs`/`choose.rs`/`rich.rs`/`html.rs` (Item + prose/choosers), `inbox.rs`/`pull.rs`/`review.rs` (inbox, PR review), `sprint.rs` (sprint/taskboard), `query.rs` (query), `accounts.rs`/`settings.rs`/`palette.rs`/`create.rs`/`send.rs`/`many.rs`/`notices.rs` (overlays), `icons.rs` (glyphs + XT mark).
- **Fonts:** `assets/fonts/` — Saira, Host Grotesk, Martian Mono, Inter, JetBrains Mono, IBM Plex Sans and IBM Plex Mono (400/500), each with its OFL licence; registered in `theme::register_fonts`.
- **Design evidence and design rationale:** [reports/pr-8803-redesign/README.md](reports/pr-8803-redesign/README.md) (prototype and the Night Ascent direction), [reports/rune-phase-1/README.md](reports/rune-phase-1/README.md) (PR Phase 1 in the real app), [reports/night-ascent-app/README.md](reports/night-ascent-app/README.md) (this pass: before/after screenshots, tests, review), [reports/table-customization/README.md](reports/table-customization/README.md) and [reports/theme-fonts/README.md](reports/theme-fonts/README.md) (the customization follow-ups).
- **Consistency audit:** [reports/ui-consistency/README.md](reports/ui-consistency/README.md) — typography, spacing, alignment, form, footer and editor findings with before/after screenshots and the new `consistency` test gates.

### 12.2 Recipes

**A new main screen**
```rust
// Header
col().key("screen-head").w_full().px(space::XL).pt(10.0).pb(space::SM).gap(space::XS)
  .child(row().w_full().items_center().gap(space::LG)
    .child(parts::screen_title("My screen", t.ink).key("screen-title").role("heading"))
    .child(parts::words(meta, DATA, t.second))
    .child(row().grow(1.0))
    .children(quiet_or_primary_actions))
  .child(tab_row)
// Content on canvas with hairline fields, section_title() and page/row rules
```
- Reuse `parts::page_tab` inside a `role("tablist")` row.
- Use `parts::field(k, focused, input)` for underline fields; never re-box an input.
- Use `Look::Quiet` for secondary actions; one `Look::Primary` per region; decision outlines only for decisions.
- Use `section_title()` + hairline for sections; `words(..., DATA, t.second)` for machine meta.
- Add keys to every focusable control and an accessible label to every icon-only/control; add the scene to `scenes::ALL` so contrast/a11y/amber tests cover it.

**A state (empty/loading/error)**
- Saira `ITEM_TITLE` (or existing heading) + Host `BODY` explanation + at most one quiet action; inline errors in `t.danger`; no fake data.

### 12.3 Test gates

Run from the repo root with the pinned Rust toolchain:

```sh
cargo test -p xtstack-ui --test design
cargo test -p xtstack-ui --test layout_014
cargo test -p xtstack-ui --test night_ascent
cargo test -p xtstack-ui --test ordering
cargo test -p xtstack-ui --test tables
cargo test -p xtstack-ui --test appearance
cargo test -p xtstack-ui --test consistency
cargo test -p xtstack-ui --test screens --test flows --test pulls --test feedback_015 --test feedback_016 --test feedback_017 --test feedback_018 --test feedback_019 --test feedback_020 --test feedback_021 --test feedback_022
cargo test --workspace --no-fail-fast
```

- `design`: contrast, no amber on light, amber budget, code colours, a11y audit across all scenes, dialog fit at 1100×640, text-window containment, filter performance.
- `layout_014`: Home chips, Inbox toolbar/tabs, Query controls, Accounts alignment, Review header + PR status badge + auto-complete row at 100/125%, Sprint header, Work columns at 100/110/125%, split panes, scroll/focus.
- `night_ascent`: rail mark/rule, header/title/truncation, underline tabs, section voice, Reviewers field, quiet-vs-decision actions.
- `ordering`: newest-updated order for Inbox tabs/search/typed IDs, Home groups and Waiting for others, Work default, Sprint backlog/siblings and taskboard lanes, and Query results (§5.7).
- `tables`: Columns menus on Work/Sprint/Query, context-aware Org/Missing plan rows, locked ID/Title identity, Settings visibility/density/order/reset/show-all, Query projection editing, settings round-trip and old settings compatibility, the 44/60/80px density scale reflected in Work, Sprint backlog, Query results and the Settings hint, Compact/Spacious overflow, and 1100×640 at 125%.
- `appearance`: token-level contrast for all eight theme/mode palettes, rendered contrast across 18 screens × 4 theme families × dark/light, live Settings switching, palette/font persistence and legacy defaults, resolved faces for the default, picked and system fonts, every installed family offered, the fallback for a missing family, a picture per theme in its own colours, the dialog size, and overflow checks at 1440×900 and 1100×640 at 125%.
- `consistency`: an allow-list of every named type role across 31 scenes (no stray size/weight/line-height/tracking tuples or fractional avatar initials), read/edit prose parity and left edges, shared screen-title baseline, table gutter alignment on all three data tables, Home column-head alignment, Create/Item form row pitch and value column, info/action footer heights, taskboard card height parity, Inbox meta right edge and footer order, and Settings helper alignment.
- `flows`/`screens`/`pulls`/`feedback_*`: keyboard, review-before-write, filters, sync, conflicts, drafts, replies, permissions, dialogs.

The redesign pass itself changed no test files and ended at 548 passing tests. The user-requested ordering follow-up updated the three creation-order assertions (`layout.rs`, `feedback_016.rs`) and the typed-URL order in `speed.rs`, and added `ordering.rs` (5 tests). The readability pass added `scroll_into_view` before two now-below-the-fold clicks (`home.rs`, `item.rs`) and left `layout_014` and `design` unchanged. The status/auto-complete follow-up inverted `feedback_016`'s old "no status tags" assertion to require the visible pill, extended `pulls.rs` with On/Off and completed/abandoned/draft coverage, added a status/auto-complete fit test to `layout_014`, and extended the review-header layout test with the badge. The branch was then merged with `main`, preserving its `Get x.y.z` update action and browser-open failure reporting plus those 2 tests. The final full workspace run is **558 tests across 55 targets plus 3 doc-test targets, all passing, 0 warnings** ([reports/night-ascent-app/tests.log](reports/night-ascent-app/tests.log)).

The table-customization follow-up added `tables.rs` (now 18 tests), five scenes (`settings-sprint`, `settings-query`, `work-columns`, `sprint-columns`, `query-columns`) for the design and snapshot gates, and one core settings round-trip assertion in `read.rs`.

The theme/font follow-up added `appearance.rs` (5 tests), nine scenes (`settings-gruvbox`, `settings-kanagawa`, `settings-catppuccin`, `settings-inter`, `settings-ibm-plex`, `settings-system-font`, `work-gruvbox`, `work-inter`, `home-kanagawa`), made `design::all_text_has_enough_contrast` theme-aware, and changed `update.rs` to scroll Settings' update controls into view because the dialog now scrolls past Theme and Font family. A density calibration then moved table rows to Compact 44 / Comfortable 60 / Spacious 80 with a live Settings hint and added one `tables` case (18 total). No assertion was dropped. That pass ends at **595 tests across 58 targets plus 3 doc-test targets, all passing, 0 warnings** ([reports/theme-fonts/tests.log](reports/theme-fonts/tests.log)).

The consistency pass added `consistency.rs` (10 tests). It removed all inline `TextStyle` overrides in favour of named roles, replaced Rune's 13/17.5 prose fields and 13/13 segmented labels, made in-place title underlines focus-only, unified Home/Accounts/Item/Settings padding and reading rhythm, normalised footers, form rows, table gutters, taskboard cards and Inbox meta alignment, and moved every spacing literal onto the `space` ladder. `home::settings_keep_the_switches` and the update checks scroll to controls that now sit below the Settings fold; no assertion was removed. The final full workspace run is **595 tests across 58 targets plus 3 doc-test targets, all passing, 0 warnings** ([reports/ui-consistency/tests.log](reports/ui-consistency/tests.log)).

### 12.4 What is deliberately not in the app

The PR 8803 prototype explored a 25-tick review-score ruler, a merge threshold, evidence contact sheets and a dawn takeover. The real model does not carry a numeric score, merge threshold or embedded evidence thumbnails, so those are **not fabricated** in the app. If the data model gains them, add them through the same system: Saira figure + survey ticks/rider, real counts, no fake readiness. Likewise, Activity stays three truthful ledgers (Builds/Pushes/Commits) until push→commit grouping is modelled.

### 12.5 Keeping the system honest

- If a screen needs a new visual idiom, add it to this document and a shared primitive/test before using it in three places.
- If a test must change because the design changes a user-visible contract, say so explicitly in the PR/commit and explain why; never delete a test to make a visual pass.
- The design is verified by tests plus screenshots in both themes. Read the after screenshots; if a screen still looks like the old app, it is not done.
