# kit

The UI kit of XTStack in Blood: the themes, the text styles, the shapes and the controls. Namespace `kit`.
Every component takes its data as arguments and takes the theme as `theme: kit.Theme`. No component
reads global state. Each takes its `key` and its accessible label.
Import: `ui`, `ui.tokens`, `ui.app` and `color` are deps of this package. Components draw into a
`mut v: ui.View<Msg>`; `move msg: Msg` is the message sent on a press.

## Theme and tokens (palette.blood, theme.blood, design_tokens.blood)

| Call | Does |
|---|---|
| `kit.theme(kit.Family.NightAscent, dark)` | the theme of a family in a mode; `Family` is `NightAscent`, `Gruvbox`, `Kanagawa`, `Catppuccin` |
| `kit.default_theme(dark)` | the default family |
| `kit.tone_for(family, dark) -> kit.Tone` | the colours (`canvas`, `panel`, `ink`, `second`, `hairline`, `outline`, `marker`, `danger`, `fill`, `on_fill`, ...) |
| `kit.hex(0xRRGGBB)`, `kit.hex_a(0xRRGGBB, a)` | sRGB colours |
| `kit.contrast(a, b)`, `kit.over(top, under)` | WCAG ratio; sRGB blend |
| `kit.Role.tone(role, theme) -> kit.RoleTone`, `kit.Role.solid(role)` | the hue of a role on a surface (`Purple`, `Green`, `Blue`, `Red`, `Orange`, `Pink`, `Teal`, `Brown`) |
| `kit.sidebar_stops(theme) -> kit.SidebarStops` | sidebar tint `top`, `middle`, `bottom` |
| `kit.dot_ink(ink, dark)` | canvas dot colour |
| `kit.SPACE_XXS` ... `kit.SPACE_HUGE`, `kit.ROW_H`, `kit.PAGE_TAB_GAP`, `kit.FACT_LABEL_W`, `kit.FACT_ROW_H`, `kit.FACT_GAP` | spacing and metrics |
| `kit.CORNER_WINDOW` 12, `CORNER_CARD` 12, `CORNER_ROW` 8, `CORNER_CHIP` 6, `CORNER_MARK` 4, `CORNER_PILL` 999 | radii |
| `kit.DOT_PITCH`, `kit.DOT_SIZE` | canvas dots |

## Text styles (type_styles.blood)

Each returns a `ui.Font` for `ui.Style { font: ... }`: `kit.body_font()` (13/20), `body_medium_font()`, `body_semibold_font()`,
`body_long_font()` (14/22), `body_long_medium_font()`, `body_small_font()` (12/18), `body_small_medium_font()`,
`field_font()`, `label_font()` (12/16 medium), `button_font()`, `data_font()` (mono, tabular),
`code_font()`, `search_font()`, `heading_font()`, `section_title_font()`, `panel_title_font()`,
`item_title_font()`, `screen_title_font()`, `screen_title_narrow_font()`, `pr_route_font()`, `pr_title_font()`,
`figure_big_font()`, `figure_font()`, `figure_small_font()`, `avatar_font(size)`.
`kit.type_font(size, face, line, tracking)` builds another.

## Buttons (buttons.blood)

| Call | Does |
|---|---|
| `kit.pill(mut v, key, label, kit.Look.Primary, theme, move msg)` | pill, 28 pt; `Look`: `Primary`, `Outline`, `Danger`, `Ghost`, `Quiet` |
| `kit.primary_or_outline(mut v, key, label, enabled, theme, move msg)` | filled while it can act, outline when not |
| `kit.pill_if(mut v, key, label, look, enabled, theme, move msg)` | pill that can be disabled (opacity 0.45, no press) |
| `kit.quiet(mut v, key, name, theme, move msg)` | text action, 28 pt, cell tint on hover |
| `kit.quiet_if(mut v, key, name, enabled, theme, move msg)` | quiet action that can be unavailable |
| `kit.small_action(mut v, key, name, theme, move msg)` | 24 pt text action for tight rows |
| `kit.quiet_danger(mut v, key, name, theme, move msg)` | destructive text action |
| `kit.format_tool(mut v, key, face, name, on, theme, move msg)` | composer toolbar mark; `on` takes a grey fill |
| `kit.close_button(mut v, key, name, theme, move msg)` | 24 pt cross |

## Form controls (form_controls.blood)

| Call | Does |
|---|---|
| `kit.check_box(mut v, key, on, enabled, theme)` | the decorative box (16 pt, tick when on) |
| `kit.check_line(mut v, key, name, on, move msg, theme)` | checkbox with its name |
| `kit.check_control(mut v, key, name, on, enabled, move msg, theme)` | checkbox that can be off limits |
| `kit.text_input(mut v, key, name, f: ui.TextField, theme, send)` | one-line field, bordered; `send` takes `ui.FieldChange` |
| `kit.field_frame(mut v, key, focused, theme, |mut v| { ... })` | box that a field or a trigger sits in |
| `kit.menu_trigger(mut v, key, name, caption, open, theme, move msg)` | closed face of a picker (30 pt) |
| `kit.menu_options(mut v, key, [labels], chosen, theme, |i: u64| -> Msg)` | option list drawn under a trigger by the caller |
| `kit.segmented(mut v, key, [labels], selected, width, theme, |i: u64| -> Msg)` | segmented control, 30 pt; segments are `key-N` |

## Drawn lines of a text area (area_lines.blood)

The input of a text area is the editor of `ui` (`gui.area_editor`), which paints its own cursor and selection. These
calls give the app what the editor does not: the edges of a wrapped line, and the edge of a box with the keyboard.

| Call | Does |
|---|---|
| `kit.note_focus(mut v, id, width)` | at the start of a draw: the element with the keyboard |
| `kit.focused_lines(mut v, field, text, font)` | the drawn lines of `field` while it has the keyboard |
| `kit.has_keyboard(v, field)` | whether `field` has the keyboard |
| `kit.wrap_spans(mut v, text, font, width)` | the byte range of each wrapped line |

## Rows (rows.blood)

| Call | Does |
|---|---|
| `kit.nav_row(mut v, key, name, label, fact, mono, open, on, theme, move msg)` | sidebar row (32 pt); closed sidebar shows 36 pt width |
| `kit.nav_group(mut v, key, name, count, theme, |mut v| { ... })` | heading and rows; nothing when `count` is 0 |
| `kit.press_row(mut v, key, label, theme, move msg, |mut v| { ... })` | whole row presses |
| `kit.ruled_row(mut v, key, name, theme, |mut v| { ... })` | flat row with a hairline below |
| `kit.locked_row(mut v, key, name, theme)` | setting that cannot change |
| `kit.step_list(mut v, key, [names], now, theme)` | steps of a flow; earlier ones say Done |
| `kit.key_line(mut v, key, [caps], what, theme)` | keys dialog line |
| `kit.spoken_label(label, name, fact)` | the label a row speaks |

## Badges (badges.blood)

| Call | Does |
|---|---|
| `kit.tag(mut v, key, role, text, theme)` | tinted pill with one fact |
| `kit.count_badge(mut v, key, text, height, theme)` | grey number pill |
| `kit.dot(mut v, key, color)` | 6 pt dot |
| `kit.dot_line(mut v, key, text, mark, ink)` | dot and a word |
| `kit.step_bars(mut v, key, done, total, color, theme)` | progress bars |
| `kit.share_bar(mut v, key, name, count, total, role, theme)` | name, bar, mark and "n of m" |

## Surfaces (surfaces.blood)

| Call | Does |
|---|---|
| `kit.rule(mut v, key, theme)` | 1 pt hairline across the row |
| `kit.card_style(mut v, theme) -> ui.StyleId`, `kit.card(mut v, key, theme, |mut v| { ... })` | card: panel, hairline, clips its rows |
| `kit.dialog(mut v, key, title, width, theme, move close, |mut v| { ... })` | floating dialog with a title and a close cross (overlay) |
| `kit.dialog_body(mut v, key, |mut v| { ... })`, `kit.dialog_foot(mut v, key, |mut v| { ... })` | padded body; foot with a spacer first |
| `kit.empty_state(mut v, key, title, hint, theme)` | centred title and hint |
| `kit.toast(mut v, key, text, theme, move close, |mut v| { ... })` | short message; `act` draws e.g. Undo |
| `kit.selection_bar(mut v, key, count, hint, theme, |mut v| { ... })` | bar under a list with checked rows |
| `kit.section_card(mut v, key, title, count, theme, |mut v| tools, |mut v| body)` | card with a head and a body |
| `kit.card_rows(mut v, key, count, theme, |i: u64, mut v| { ... })` | rows with hairlines between them |
| `kit.list_section(mut v, key, title, count, theme)`, `kit.settings_section(mut v, key, name, note, theme, |mut v| ...)` | section heads |
| `kit.panel(mut v, key, name, count, theme, |mut v| ...)` | Home card with its count |
| `kit.dot_grid(mut v, key, w, h, theme)` | canvas dots |

## Tabs, tables, split panes

| Call | Does |
|---|---|
| `kit.tab_chip(mut v, key, label, name, count, width, icon_only, selected, closable, theme, |mut v| mark, |mut v| keys and drag of its button, move msg)` | one tab of a strip (32 pt) |
| `kit.tab_close(mut v, key, name, selected, theme, move msg)` | the cross of a tab |
| `kit.Col.new(id, title, width, drop)`, `kit.table_fit([cols], room, title_min) -> (Vec<kit.Col>, u64)` | columns, and the fit of them in a room |
| `kit.Density.metrics(d) -> (row, header)`; `kit.Density.Compact`, `Comfortable`, `Spacious` | row heights |
| `kit.table_frame(mut v, key, theme, |mut v| ...)` | card around a table |
| `kit.table_box(mut v, key, name, on, theme, move msg)` | the box that selects a row |
| `kit.split_layout_events(mut v, key, span, kit.SplitSide {...}, grip, theme, |mut v| main, |mut v| side, |ev| -> Option<Msg>, reset)` | side pane, drag handle and main pane (`Msg: std.Clone + std.Storable`) |
| `kit.split_icon(mut v, key, leads, ink, on)`, `kit.hide_pane(...)`, `kit.show_pane(...)` | pane buttons |

## Text: HTML, Markdown and rich text

| Call | Does |
|---|---|
| `kit.html_blocks(html) -> Vec<kit.HtmlBlock>` | `Heading`, `Paragraph`, `Bullet`, `Row { cells }`, `Image { src, alt }` |
| `kit.html_to_plain(html)`, `kit.html_from_plain(text)`, `kit.html_fidelity(html, round_trip) -> kit.HtmlFidelity` | plain text both ways; `round_trip` comes from core |
| `kit.html_unescape`, `kit.html_escape`, `kit.html_collapse`, `kit.html_attribute(tag, name)`, `kit.html_images(html)` | helpers |
| `kit.markdown_blocks(src) -> Vec<kit.MdBlock>`, `kit.prose(mut v, key, source, theme)` | Markdown as reading text |
| `kit.rich_new(html) -> kit.Rich`, `kit.Rich.html(r)`, `kit.Rich.text(r)`, `kit.Rich.changed(r)`, `kit.Rich.is_locked(r)`, `kit.Rich.set_first(r, text)` | rich text as pieces; tables stay locked |
| `kit.rich_mention(id, name)`, `kit.rich_mentions_in(html)`, `kit.rich_mentions_out(html)` | mention links and their pictures |

## Icons, status, people (icons.blood, controls.blood, bot_icons.blood, theme_cards.blood)

| Call | Does |
|---|---|
| `kit.icon(mut v, key, kit.Glyph.Bug, pt, color)` | icon of a `kit.Glyph` (system symbol) |
| `kit.kind_style(name) -> (kit.Glyph, kit.Hue)`, `kit.state_style(name) -> (kit.Glyph, kit.Hue)` | work item kind and state |
| `kit.status_mark(mut v, key, state, size, theme)`, `kit.status_line(mut v, key, state, theme)` | state icon and name |
| `kit.kind_chip(mut v, key, kind, theme)`, `kit.chip(mut v, key, name, theme)` | chips |
| `kit.PrPhase.of(status, draft, auto_complete)`, `kit.PrPhase.label(p)`, `kit.pr_badge(mut v, key, phase, theme)` | pull request lifecycle badge |
| `kit.initials(name)`, `kit.avatar(mut v, key, name, size, theme)` | initials avatar |
| `kit.fact(mut v, key, name, theme, |mut v| ...)`, `kit.note(mut v, key, text, theme)` | form fact row; note |
| `kit.connector_curve`, `kit.connector_elbow`, `kit.connector_barbs`, `kit.connector_solid(mut c, line, kit.ConnectorEnd.Arrow, ink)`, `kit.connector_dashed(mut c, line, ink)` | board connectors (canvas) |
| `kit.BotKind.Reviewer` ... `kit.mascot(mut v, key, b, size)`, `kit.BotKind.name(b)`, `kit.BotKind.key(b)` | the eight queue mascots (approximated shapes) |
| `kit.theme_card(mut v, family, dark, on, theme, move msg)`, `kit.theme_picture(mut v, key, family, dark)`, `kit.family_label(f)`, `kit.family_key(f)`, `kit.mode_label(f, dark)` | colour themes to pick |

## Charts (chart_plot.blood and the *_charts.blood modules)

Every chart takes `mut v: ui.View<Msg>`, `key`, `theme: kit.Theme`, `size: ui.Size` (the box of the chart), `name` (its accessible name) and its data as `kit.ChartItem`, `kit.ChartSeries`, `kit.ChartPair`, `kit.ChartNode`, ... (see the structs in each file). Labels are placed with padding inside a box the size of the chart (no absolute positioning exists); text width is estimated.

| Module | Entry points |
|---|---|
| bar_charts | `bars`, `row_bars`, `grouped_bars`, `stacked_bars`, `lollipops`, `bullets`, `waterfall`, `histogram`, `funnel` |
| line_charts | `lines`, `areas`, `sparklines` |
| point_charts | `scatter`, `bubbles`, `slopes`, `candles`, `parallels`, `progress`, `strips`, `box_plot`, `violins`, `ranges` |
| grid_charts | `heatmap`, `calendar`, `treemap`, `waffle` |
| round_charts | `donut`, `rose`, `radial_bars`, `gauge`, `sunburst`, `radar`, `chord`, `venn` |
| graph_charts | `network`, `arcs` |
| compare_charts | `mirror_bars`, `pareto`, `mosaic`, `error_bars`, `steps`, `bumps` |
| change_charts | `forecast`, `ridges`, `cumulative`, `chart_axes2`, `waterfall` helpers |
| matrix_charts | `correlations`, `punch_card`, `tile_map`, `link_matrix`, `hexagons`, `word_cloud` |
| hierarchy_charts | `org_tree`, `radial_tree`, `circle_pack`, `icicle`, `pyramid`, `fishbone`, `swimlanes`, `cycle` |

## Table helpers (table_columns.blood)

`kit.column_slug(label)`, `kit.column_key(label)`, `kit.header_case(label)`, `kit.effective_columns(columns, identity, rank) -> Vec<str>`.

## Hover help (hover_help.blood)

| Call | Does |
|---|---|
| `kit.help(mut v, key, text, theme)` | call it right after the control. When the pointer rests on that control for 450 ms (kept by the window, which then calls `kit.note_rest`), a bubble with `text` shows after it; the bubble takes no input and fades in over 120 ms. The text is also the description of the help node (`v.describe`), so it is the accessible help of the control. Help is not clamped to the window edge: keep it off controls at the right or bottom edge. |

Example: `kit.pill(mut v, "refresh", "Refresh", kit.Look.Outline, theme, msg)` then `kit.help(mut v, "refresh", "Read the newest data (Cmd+R or F5)", theme)`.

## Icons (icons.blood, bot_icons.blood, fonts/)

The icons are one bundled font, `packages/kit/fonts/xtstack-icons.ttf`, built by `packages/kit/fonts/build_icons.py` from `packages/kit/fonts/icon_shapes.json`. Each icon is one character: the `kit.Glyph` variant at index i is U+E000 + i; mascot bodies are U+E100 + `BotKind` index; mascot eyes are U+E200 + index; the app mark's amber swoosh is U+E300. `kit.icon` draws one glyph in a square box; `kit.icon_two` and `kit.mascot` stack two characters; `kit.app_mark` draws the app mark. The font is registered as `ui.FACE_USER` by `kit.register_fonts`. `icon_codes.blood` is generated: run the script again after a change of `icon_shapes.json`. Same look on macOS, Linux and Windows.

| Call | Does |
|---|---|
| `kit.icon(mut v, key, g, pt, colour)` | one glyph; decorative (never read out or searched) |
| `kit.icon_two(mut v, key, body, eyes, pt, body_colour, eye_colour)` | two characters on top of each other |
| `kit.glyph_code(g)`, `kit.all_glyphs()`, `kit.service_glyph(name)` | code of a glyph; every glyph; service mark by key or name |
| `kit.mascot(mut v, key, b, size)`, `kit.BotKind.body_code(b)`, `kit.BotKind.eyes_code(b)` | mascots |

## Rich text editing (rich_model.blood, rich_edit.blood, rich_html.blood, rich_text.blood)

The editing model keeps text with marks (bold, italic, underline, strike, code, link, colour), one block kind per line (paragraph, heading 1-6, bullet, ordered, quote, code, rule), and atoms (images and mentions) that sit inline as one unit. The doc comment at the top of rich_text.blood says how a widget uses it.

| Call | Does |
|---|---|
| `kit.rich_new(html) -> kit.Rich` | open a rich text from HTML; tables stay locked pieces |
| `kit.Rich.apply(mut r, piece, op)` | one `kit.RichOp`: `Type{text}`, `Atom{pill,label}`, `Enter`, `SoftBreak`, `Backspace`, `Delete`, `Move{step,extend}`, `Select{anchor,focus}`, `Format{format}`, `Kind{kind,toggle}`, `Indent{up}`, `Undo`, `Redo` |
| `kit.Rich.caret`, `kit.Rich.doc`, `kit.Rich.can_undo`, `kit.Rich.can_redo` | reads for the widget |
| `kit.Rich.html`, `kit.Rich.text`, `kit.Rich.changed`, `kit.Rich.loses` | save guards; `loses` uses core's `html_edit_loses` |
| `kit.Rich.set`, `kit.Rich.set_whole`, `kit.Rich.carry`, `kit.Rich.over` | refresh from the server |
| `kit.rich_can_edit(html)` | core's `html_can_write` |
| `kit.rich_mention(id, name)`, `kit.rich_mentions_in`, `kit.rich_mentions_out` | mention links and their pictures |

HTML written: `<p>`, `<h1>`-`<h6>`, `<ul>`/`<ol>` with `<li>`, `<blockquote>`, `<pre><code>`, `<hr>`, `<br>` for soft breaks; marks as `<a href>`, `<span style="color:#hex">`, `<strong>`, `<em>`, `<u>`, `<s>`, `<code>`; pictures as `<img src alt>`; mentions as the service's `data-vss-mention` link.

## Diagrams (diagrams.blood, mermaid_*.blood)

`kit.diagram(mut v, key, theme, width, name, source) -> kit.DiagramFit { drawn, height }` draws a Mermaid text with `ui.canvas` lines and triangles and text nodes for labels (measured with `v.measure_text`). It draws flowchart, stateDiagram-v2, pie, xychart-beta (bar and line) and sequenceDiagram. Any other kind (gantt, quadrantChart, timeline, journey, mindmap, gitGraph, sankey, block, classDiagram, erDiagram, requirementDiagram, C4), or a text that does not parse, is shown as its source in a monospaced card (`drawn` is false). Not yet scaled to `width`: a diagram wider than `width` is drawn at its natural size.

## Hover help and measurement

- `kit.help` (see above) shows after 450 ms of rest; the chart functions take `mut v` and measure every label with `v.measure_text` (`kit.chart_width`, `kit.chart_fit`, `kit.chart_widths` take `mut v`).
- `kit.split_layout_events`'s drag closure receives the distance from the drag start (ui's `DragEvent.dx` is cumulative).

## Prose and fonts

`kit.register_fonts(sh, dir)` registers JetBrains Mono (`fonts/`, converted from the WOFF2 files); `kit.font_files()` lists the five files.

## Checks

`blood check` and `blood test` in this package (palette, components, html, prose, rich text, connector, controls, fonts tests).
