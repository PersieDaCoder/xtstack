# XTStack UX review — PR detail fixes + follow-up audit

Date: 2026-12-28
Scope: first fix the PR detail screens, then hunt for other screens with the same kinds of issues: wasted space, information in the wrong place, duplicated labels, and unexplained status values.

All screenshots below are from the bundled demo data at 1440×900, dark theme, with the sidebar open. No live account data is included.

## 1. Fixed in this pass

### PR Overview: two-column information layout
- Description and work items use the main column; reviewers now live in a slim right sidebar.
- Creator is shown in the PR header metadata.
- Comment threads render here with real authors, timestamps, all replies, resolve/status controls, drafts, and reply composers.
- Empty right-hand space beside the description is now used by the reviewer sidebar.

![Fixed PR Overview](fixed-pr-overview.png)

### PR Files: code only
- Removed the Files-side thread pane and inline thread cards.
- Files now consists of the file tree and diff. Commenting on a line opens the composer in Overview.

![Fixed PR Files](fixed-pr-files.png)

### PR Activity: builds, pushes, commits
- Policies/builds, pushes, and commits moved off Overview into a dedicated **Activity** tab.
- The build list only shows actual builds; non-build policy rows such as reviewer counts and work-item linking are no longer mixed into it.

![Fixed PR Activity](fixed-pr-activity.png)

## 2. Follow-up findings — not changed, for your decision

| ID | Priority | Finding | Suggested direction |
|---|---|---|---|
| A1 | P2 | Add account/project wizard uses only the left half of the window and repeats the same 401 warning per project | Use the width (two columns or a constrained centered panel), show shared warnings once, keep project-specific status inline |
| A2 | P2 | Home PR tables still use unexplained plain-text columns (`2/2`, `3 open`) and lack the resolved/unresolved and PR-status cues now used on the PR list | Reuse the PR-list semantics: explicit unresolved count / Resolved check, build fraction explanation, subtle status tint |
| A3 | P2 | Work/Sprint selection preview repeats the whole item editor inside a narrow split; the title is clipped and a large “No changes” footer consumes a row | Make the preview a compact summary with key fields + actions, or give the full editor its own wider view |
| A4 | P3 | Create item shows the same validation messages twice: inline under fields and again in the footer summary | Keep field-level errors; make the footer a count or an anchor link, not a repeat of the text |
| A5 | P3 | PR list footer count uses a different scope from the tab counts (`Mine 15 / Active 63 / Completed 14` vs `15 of 77`) | Label the denominator (“77 in scope”) or count within the active tab/filter set |
| A6 | P3 | Sprint taskboard repeats the parent story on every task card and stacks two separate hint bars at the bottom | Group cards by story (swimlanes) or reduce parent to a compact label; keep one contextual hint row |
| A7 | P3 | Accounts repeats the same long remediation sentence under each project row and stretches sparse routing columns across the full window | Move shared account-level diagnostics once above/beside the rows; constrain the routing table width |

### A1 — Add account/project wizard wastes half the window and repeats warnings

Red boxes show the empty right side/bottom and the repeated error text. In the summary step, the same “Code: HTTP 401 … Edit the PAT on the token page…” paragraph is rendered under every project even though it is one account-level fact.

![Add account summary](audit-add-summary-empty-space-annotated.png)

The project-selection step has the same issue: the checklist ends at roughly half the window width, leaving the rest blank.

![Add account project selection](audit-add-projects-empty-space-annotated.png)

**Suggested fix:** center/constrain the step content or use a second column for help/status; render a shared 401/remediation notice once and keep only project-specific results under each row.

### A2 — Home PR tables lack the new PR-list status clarity

The highlighted Builds/Threads columns use `2/2` and `3 open` without saying what they mean. There is no resolved check, unresolved label, or row tint for draft/auto-complete/completed rows here, so Home is now less clear than the PR list.

![Home PR tables](audit-home-annotated.png)

**Suggested fix:** reuse the PR-list status vocabulary and row tint in Home’s My PRs / To review tables, or add a legend and explicit `Resolved` / `N unresolved` wording.

### A3 — Work/Sprint preview is a cramped duplicate editor

Selecting a row opens the full item editor in a narrow split. Long titles are clipped in the single-line field, and the “No changes” footer occupies a full row while the same fields are already editable in the dedicated Item screen.

![Work selected item preview](audit-work-preview-annotated.png)

**Suggested fix:** make the split a quick-look summary (state, assignee, dates, description preview, primary actions) and reserve the full form for the Item screen; or let the editor open wider.

### A4 — Create item repeats validation errors

The red boxes show errors rendered under the fields, then repeated in the footer as “Delivery team needs a value. Reason needs a value.”

![Create item duplicate validation](audit-create-duplicate-errors-annotated.png)

**Suggested fix:** keep inline field errors and show only a count/anchor in the footer (for example “2 required fields need attention”).

### A5 — PR list footer count does not match tab counts

Tabs show `Mine 15`, `Active 63`, `Completed 14`, while the footer says `15 of 77`. The denominator is all loaded PRs in scope, not the current tab or filter set, so it reads as an inconsistent count.

![PR list footer count](audit-pr-footer-count-annotated.png)

**Suggested fix:** label the scope (`15 shown · 77 in scope`) or make the denominator follow the current tab/filter.

### A6 — Taskboard repeats parent story labels and double hints

Each task card repeats its parent story above the task title, and the bottom has two hint rows (“Drag a card…” and “B switches the view…”). The repetition adds visual noise without adding information per card.

![Sprint taskboard](audit-sprint-taskboard-annotated.png)

**Suggested fix:** group by story (swimlanes or collapsible groups) or shorten the parent label; consolidate the two hint bars into one contextual line.

### A7 — Accounts routing table repeats remediation text and stretches sparse columns

The routing table spreads Project / Work account / Code account across the full width and repeats the same long Code 401 remediation sentence for each affected project.

![Accounts screen](audit-accounts-annotated.png)

**Suggested fix:** show one account-level diagnostic banner and keep per-project cells compact; constrain the table to a readable max width or put access status in a collapsible detail.

## Verification

- `cargo test --workspace --no-fail-fast` — all tests passed (0 failures).
- Visual snapshots were rendered with the built desktop binary using the named demo scenes.
- Fixed PR screens are in this folder as `fixed-pr-overview.png`, `fixed-pr-files.png`, and `fixed-pr-activity.png`.
