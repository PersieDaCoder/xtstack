# Table customization — UX evaluation and delivery

Date: 2026-12-30 · Status: implemented in the working tree

> **Density follow-up:** after feedback that the old 44px default read as cramped, the scale was
> recalibrated to **Compact 44px**, **Comfortable 60px** (default) and **Spacious 80px**, and
> Settings now prints the selected row/header heights. The screenshots and test counts below
> reflect that follow-up.

## 1. What was wrong

The flat data tables (Work, Sprint backlog, Query results) had no way to reduce noise or tune
scan density:

| Surface | Before |
|---|---|
| Work | Fixed columns; optional columns only dropped when the window narrowed. No control. |
| Sprint backlog | Same fixed seven/eight-column set. No control. |
| Query results | The builder had a `Columns 6` underline menu that edited the query projection; the other two tables had nothing, and nothing lived in Settings. |
| Row density | Fixed 44px everywhere; Settings had Theme, Text size, Notifications and Updates only. |
| Column order / widths | Header drag reorder and resize existed in Rune's table, but width was lost on restart and there was no reset or discoverability. |

Rune's `Table`/`TableState` already supported hidden columns, reordering, drag resizing and
double-click fitting. The problem was product design and wiring, not a missing data-grid engine.

## 2. What comparable products do

ReUI is a React/Tailwind registry built on TanStack Table and Base UI. Its Data Grid shows two
validated placements for visibility: a **Columns** checklist in the toolbar/card header and a
column submenu in each header. It relies on `enableHiding: false` to keep an identity column
visible; ReUI's own examples lock the user/name column. Density is a component flag (`dense`), and
its Pro "Columns" blocks show a combined display popover. Persistence, reset and select-all are
not part of the free primitive, so those are product work either way. See [ReUI Data Grid
docs](https://reui.io/docs/components/base/data-grid), [Column Controls](https://reui.io/components/data-grid/c-data-grid-18),
[Column Visibility](https://reui.io/components/data-grid/c-data-grid-20) and [Columns blocks](https://reui.io/blocks/data-grid/columns).

The wider field reinforces the same small set of jobs:

| Reference | Pattern worth copying | What not to copy |
|---|---|---|
| [TanStack Table visibility](https://tanstack.com/table/latest/docs/framework/react/guide/column-visibility) / [shadcn Data Table](https://ui.shadcn.com/docs/components/data-table) | Stable visibility state keyed by column id; `enableHiding` for identity columns; a View/Columns checklist near the data. | No persistence, bulk actions or reset in the recipe. |
| [AG Grid Columns Tool Panel](https://www.ag-grid.com/react-data-grid/tool-panel-columns/) / [column state](https://www.ag-grid.com/react-data-grid/column-state/) | Stable `colId`, scoped reset, show/hide all, drag order, and width/order/visibility as one restorable state. | A persistent side panel and dozens of options are too heavy for three compact lists. |
| [MUI X column visibility](https://mui.com/x/react-data-grid/column-visibility/) | Columns checklist with Show/Hide All, Reset, `hideable: false`, density presets (`standard` / `compact` / `comfortable`). | Pin/reorder behind Pro, and a toolbar density menu as a second control surface in v1. |
| [Airtable grid view](https://support.airtable.com/articles/7905594155-airtable-grid-view) | "Hide fields" next to the view, a find field, Show all, and a primary field that cannot be hidden. Changes auto-save. | Four row-height levels and a modal for every change. |
| [Linear display options](https://linear.app/docs/display-options) | Personal display preferences, explicit Reset, clear separation from filters. | Workspace-wide defaults for a single-user desktop client. |

**Binding on embedding a library:** ReUI is a React/Tailwind component collection and cannot run
inside XTStack (native Rust, Rune, no browser engine). The useful part to adopt is its interaction
model. Rune Kit's table already provides the low-level machinery; the implementation below builds
the ReUI-style checklist, Settings surface, persistence and keyboard fallbacks on top of it. No
cross-language UI layer was added: Rune Kit is the Rust-native component library and its `Table`
engine is used directly, so integration stays seamless for Rust (no webview, JS bridge or separate
frontend runtime).

## 3. Chosen UX

- **Identity is protected.** ID and Title always show. They are rendered as static locked
  `Always shown` rows in Settings and named in the Columns popover group label, so the list is
  never meaningless and the lock is explained rather than a dead checkbox.
- **Every other column is optional.** Each of Work, Sprint backlog and Query results never has
  fewer than ID + Title. Context-specific optional columns on Work:
  - **Org** is available while viewing all projects, and stays configurable in Settings; hiding it
    also keeps it hidden with All projects.
  - **Changed** is shown normally; **Missing plan** replaces it while the missing-plan filter is
    on. The in-table menu lists whichever one is active; Settings lists both with that note.
- **Two entry points, one source of truth.**
  - Every table has a quiet **`Columns N`** button (column icon + visible count + chevron). Work's
    sits at the trailing edge of the page header, Sprint's beside Status in the backlog view
    (hidden on the taskboard), and Query's replaces the old underline Columns trigger in the
    builder toolbar. Toggling keeps the popover open; Escape closes it and returns focus.
  - **Settings > Tables** has Row density, tabs for Work / Sprint backlog / Query results, a
    two-column checklist with up/down order buttons, Show all, Reset table, a count and a context
    hint. Opening Settings from a list selects that table; the menu's **Table settings…** opens the
    matching tab and focuses it.
- **Row density** is global to the three data tables: Compact 44/44px (row/header — the original
  table height), Comfortable 60/48px (default), Spacious 80/56px. Other lists, trees and forms
  are untouched. The Settings Tables block prints the live choice under the pills
  (`density-hint`, e.g. “Comfortable · 60 px rows · 48 px header · all tables”), and a
  `density_scale_is_visible_in_every_table_and_in_settings` test checks the rendered heights of
  Work, Sprint backlog and Query results for all three steps.
- **Order and widths** are first-class:
  - Drag a header sideways to reorder; drag a header divider to resize; double-click a divider to
    reset that column's width and forget the saved override. Drags commit through
    `on_column_resize_end`; the reset goes through `on_column_fit` so a restart cannot bring the
    old width back.
  - A header drag on a table with folded or hidden columns is folded into the full stored order
    by slot instead of replacing it, so a narrow window or a hidden column never deletes another
    column's place (or, for Query, another field from the query projection).
  - Settings arrows reorder the full column list, including hidden columns for Work/Sprint, and
    reset returns columns, order and widths to defaults.
- **Persistence is sparse and stable.** `Settings.tables` stores per-table `hidden` ids, full
  order ids and widths keyed by field id, plus density. Identity ids are never stored hidden.
  Old `settings.json` files load with Comfortable density and empty prefs. Query result widths
  persist globally by field id; Query column choice/order remains part of the saved query.
- **Query semantics are explicit.** Settings > Query results edits the current query's SELECT
  columns through `Queries::toggle_column`, preserving the existing builder contract and marking
  the query text changed. ID and Title are locked there too. Copy says so and warns that changes
  belong to the query and are kept with Save on this Mac; the table updates in place while the
  next Run refreshes live data.
- **Hand-written WIQL is protected.** While Query is showing WIQL text (or its text does not
  parse), Query column checkboxes, order buttons, Show all and Reset are disabled with an
  explanation, and the app methods guard against overwriting `text`. Editing columns from
  Settings can never discard hand-written query text.

## 4. Implementation map

| Area | Files |
|---|---|
| Persisted model (`TableDensity`, `TablePrefs`, `TableSettings`, `Settings.tables`) | `crates/xtstack-core/src/store.rs` |
| Column catalogue, identity rules, query normalization, shared popover and density metrics | `crates/xtstack-ui/src/grid.rs` |
| State actions: toggle, show all, reset, reorder, width, density, restore/apply, Settings form tab | `crates/xtstack-ui/src/app/settings.rs`, `app/dash.rs`, `app/query.rs` |
| Settings > Tables UI | `crates/xtstack-ui/src/settings.rs` |
| List wiring | `work.rs` (header + configurable cols), `sprint.rs` (header + counter + configurable cols), `query.rs` (shared control + effective query columns) |
| Tests and scenes | `crates/xtstack-ui/tests/tables.rs`, `scenes.rs`, `crates/xtstack-core/tests/read.rs` |

Test keys: `work-columns`, `sprint-columns`, `query-columns`, menu items `column-<slug>`,
`columns-show-all`, `columns-reset`, `columns-settings`; Settings `table-tab-<work|sprint|query>`,
`table-density-<compact|comfortable|spacious>`, `table-col-<tab>-<slug>`,
`table-fixed-<tab>-<slug>`, `table-up-…`, `table-down-…`, `table-show-all`, `table-reset`,
`table-count`, `table-hint`.

## 5. Verification

- `cargo test --workspace --offline --no-fail-fast` (pinned toolchain 1.99.1): **595 passed, 0
  failed across 58 targets plus 3 doc-test targets, 0 warnings** ([tests.log](tests.log)).
- `tables` target: 18 tests covering menu toggling/availability, context-aware Org/Missing
  plan, identity locks, Settings visibility/density/order/reset/show-all, Query projection and
  Query widths, WIQL editing locks and hidden Query controls, folded-column header-drag merging,
  double-click width reset, persistence + restore render, legacy settings, smallest window at
  125%, density heights across all three tables, and taskboard behaviour.
- `design` (contrast, amber, a11y audit, window containment) now also runs the new
  `settings-sprint`, `settings-query`, `work-columns`, `sprint-columns` and `query-columns`
  scenes, which are part of `scenes::ALL`.
- An independent review of the diff found and drove fixes for three subtle paths before the final
  run: Query header drags deleting folded columns, Query header drags rewriting WIQL text, and
  hidden/folded column slots drifting after a drag. Those paths are now covered by `tables.rs`.
- Screenshots below were generated with the app's headless `--snap` path at 1440×900.

### Before

![Work before](before-work.png)

![Settings before](before-settings.png)

### After

![Work Columns menu](after-work-columns.png)

![Settings > Tables, Work](after-settings-work.png)

![Settings > Tables, Query results](after-settings-query.png)

![Compact: 44px rows](after-work-compact.png)

![Comfortable: 60px rows (default)](after-work-comfortable.png)

![Spacious: 80px rows](after-work-spacious.png)

![Density hint in Settings](after-settings-density.png)

## 6. Deliberate limits / next candidates

- No pinning, column search, named layouts, row-height slider, or per-table density. With 8–16
  fields per table these would add UI without solving the main noise problem. Column search is
  the first candidate if the Query catalogue grows; today its 14 optional fields fit in seven rows.
- Header resize has no dedicated keyboard path in this pass; Settings reset remains the keyboard
  escape hatch. Rune's `keyboard_resize(true)` can add divider stops later if users ask for it.
- Query columns are part of the query definition rather than a second hidden-fields layer, to
  avoid two competing "Columns" meanings. The Settings copy names this explicitly.
- Columns fold away on narrow windows by the existing priority rules; the Columns menu count is
  the configured, in-scope count and the Settings hint says optional columns fold. Query's footer
  continues to report dropped columns explicitly.
