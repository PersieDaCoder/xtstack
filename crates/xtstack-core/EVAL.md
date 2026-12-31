# Azure DevOps API eval

How XTStack calls Azure DevOps, what it costs, and what the merged v0.1.2 stack changes. No network and no PATs.

```bash
cargo run -p xtstack-core --example ado_eval              # Reuse-only report
cargo run -p xtstack-core --example ado_eval -- --routes  # per endpoint, for every action
cargo run -p xtstack-core --example ado_eval -- --direct  # without the Reuse transport
cargo test -p xtstack-core --test request_budget_tests --test reuse_tests       # budgets and cache rules
cargo test -p xtstack-core --test request_count_tests -- --nocapture    # Cached transport + XTSTACK_SYNC
cargo test -p xtstack-core --test request_traffic_tests -- --nocapture  # Shared deep tick + push model
cargo test -p xtstack-core --test request_size_tests -- --nocapture # Memo, revision checks, bytes
```

`tests/support/meter.rs` records every request that goes through `client::Transport`. `tests/support/world.rs` is an invented server: 2 organizations, 2 PATs, 3 projects, 30 open work items per project, 12 open pull requests. `examples/ado_eval.rs` wraps that world with `Reuse`; the merged app uses `Shared -> Reuse -> Cached -> Memo -> Meter -> World`.

## What the numbers mean

| Number | How far to trust it |
| --- | --- |
| Requests, repeats | Exact for this fake world and action list. Counts grow with projects and pull requests. |
| Bytes | Invented payloads. Compare before with after, not with a real organization. |
| Time | A simulated 50 ms round trip per request. No server time, no TLS. Varies about 10% between runs. |
| Retries | 0 here. `tests/request_budget_tests.rs` checks that the meter counts them. |

## Before and after: merged v0.1.2

Before = `main` at `f902cca` (v0.1.1). After = all four request-cut PRs (#7, #8, #9, #10) merged and conflict-resolved, with the production stack `Shared -> Reuse -> Cached -> Memo`. Default means `XTSTACK_SYNC` is off.

| Action | Requests before | Requests after | Δ req | Bytes before | Bytes after | Δ bytes | Simulated ms before | Simulated ms after | Δ time |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Start the app | 97 | 62 | −36% | 741.5 KB | 623.8 KB | −16% | 1137 | 685 | −40% |
| Home poll, lists (every 2 min) | 25 | 16 | −36% | 400.7 KB | 170.7 KB | −57% | 750 | 284 | −62% |
| Home poll, deep (every 5 min) | 52 | 34 | −35% | 478.3 KB | 228.1 KB | −52% | 1015 | 409 | −60% |
| Snapshot (list refresh) | 26 | 19 | −27% | 235.6 KB | 213.1 KB | −10% | 520 | 293 | −44% |
| Deep tick (Home + snapshot) | 78 | 34 | −56% | 713.9 KB | 228.1 KB | −68% | 1021 | 348 | −66% |
| Open a work item | 13 | 7 | −46% | 28.7 KB | 22.7 KB | −21% | 175 | 117 | −33% |
| Open a pull request | 36 | 33 | −8% | 111.4 KB | 110.6 KB | −1% | 394 | 333 | −15% |
| Compare iterations | 24 | 3 | −88% | 96.8 KB | 8.8 KB | −91% | 393 | 169 | −57% |
| Sprint plan | 5 | 3 | −40% | 2.3 KB | 0.8 KB | −65% | 257 | 155 | −40% |
| Sprint items | 3 | 2 | −33% | 51.5 KB | 51.1 KB | −1% | 167 | 114 | −32% |
| Query run | 3 | 2 | −33% | 51.1 KB | 50.8 KB | −1% | 175 | 110 | −37% |
| Search words | 3 | 2 | −33% | 51.2 KB | 50.9 KB | −1% | 176 | 113 | −36% |
| Open by number | 6 | 4 | −33% | 7.9 KB | 7.3 KB | −8% | 172 | 117 | −32% |
| Changed items | 3 | 2 | −33% | 51.3 KB | 51.0 KB | −1% | 174 | 106 | −39% |
| Mentions | 33 | 32 | −3% | 118.1 KB | 117.7 KB | 0% | 407 | 344 | −15% |
| People picker | 4 | 3 | −25% | 2.3 KB | 2.0 KB | −13% | 213 | 165 | −23% |
| Boards | 3 | 2 | −33% | 0.8 KB | 0.4 KB | −50% | 170 | 116 | −32% |
| Repos + branches | 4 | 2 | −50% | 2.6 KB | 2.1 KB | −19% | 218 | 112 | −49% |
| `xtstack pr list` | 61 | 31 | −49% | 488.7 KB | 82.4 KB | −83% | 1008 | 230 | −77% |
| Auth login (verify ×2) | 13 | 12 | −8% | 16.6 KB | 16.3 KB | −2% | 579 | 515 | −11% |
| Write: update item | 3 | 3 | 0% | 5.6 KB | 5.6 KB | 0% | 172 | 166 | −3% |
| Write: comment | 2 | 2 | 0% | 0.8 KB | 0.8 KB | 0% | 108 | 112 | ~0% |
| Write: PR vote | 4 | 4 | 0% | 2.9 KB | 2.9 KB | 0% | 233 | 222 | −5% |
| **Idle hour, nothing changes** | **1536** | **810** | **−47%** | **18,182.9 KB** | **6,840.6 KB** | **−62%** | — | — | — |

With `XTSTACK_SYNC=1` (opt-in reporting-revisions watermark): idle hour **729 requests / 6,878.6 KB** (extra reporting-revision calls make bytes roughly flat while requests fall another 10%); startup **65 req / 477.2 KB**; Home lists **13 req / 167.1 KB**; Home deep **31 req / 224.5 KB**; deep tick **31 req / 224.5 KB**.

Aggregate across the common action list (including writes + idle hour): **2039 -> 1125 requests (−45%)**, **21.84 -> 8.89 MB (−59%)**, **9750 -> 5386 simulated ms (−45%)**. Polling-only actions (lists + deep + snapshot + deep tick): **181 -> 103 requests (−43%)**, **1.83 -> 0.84 MB (−54%)**, **3306 -> 1334 ms (−60%)**.

**The 1000x goal is not reached.** Best action is 8x fewer requests / 11x fewer bytes (compare iterations); idle hour is 1.9x fewer requests / 2.7x fewer bytes (2.1x requests with sync). Open pull requests barely move (8% fewer requests, bytes unchanged) because PR blobs dominate; writes are intentionally unchanged. Not measured: real Azure DevOps latency, payload sizes, rate limits, or TSTU cost.

### `examples/ado_eval` (Reuse-only, reproducible)

`cargo run -p xtstack-core --example ado_eval` reproduces the `Reuse` slice alone: startup **97 -> 62** requests (741.5 -> 623.8 KB, 1137 -> ~671 ms), Home lists **25 -> 19**, Home deep **52 -> 37**, deep tick **78 -> 40**, open item **13 -> 6**, open PR **36 -> 33**, compare **24 -> 3**, open PR again **36 -> 13**, `pr list` **61 -> 33**, idle hour **1536 -> 984** requests (identity reads 96 -> 12). The full-stack table above adds `Cached`, `Memo`, and `Shared`.

### Other harnesses on merged `main`

- `tests/request_count_tests.rs`: plain -> `Cached` -> `Cached + XTSTACK_SYNC`. Snapshot 28 / 28 / 32 requests; Home quick 22 / 18 / 16; Home deep 44 / 40 / 38; refresh nothing changed 28 / 26 / 22 requests and **656,670 / 656,426 / 10,494 bytes**; one item changed 28 / 26 / 26 requests and **656,672 / 656,428 / 18,036 bytes**; open item 5 / 3 / 3; open PR 25 / 23 / 23; reopen PR 25 / 3 / 3 and **158,113 / 1,869 / 1,869 bytes**.
- `tests/request_traffic_tests.rs`: `Shared` deep tick and push model. Small 1-project world: deep tick 39 -> 27, idle hour 684 -> 540; large 4-project world: deep tick 69 -> 52, idle hour 1404 -> 1200. 30 events/hour with hourly reconcile: 87 small / 112 large; 300 events/hour: 627 / 652.
- `tests/request_size_tests.rs`: `Memo` + revision checks. First Home 34 calls / 619.7 KB, lists poll 6 / 8.7 KB, deep poll 23 / 8.9 KB, snapshot 12 / 229.2 KB; snapshot again 12 / 8.7 KB.
- `tests/request_budget_tests.rs`: request budgets for the action list; without `Reuse`, merged cuts still bring idle hour to 1368 requests.

## What merged v0.1.2 does

1. **`reuse.rs` (PR #9)**: coalesces identical overlapping reads and reuses replies for 10 s; keeps identity, projects, work item types and current sprint for 10 min; keeps file blobs up to 32 MB. Only clean 200 replies; writes, auth changes and 401/redirects drop kept replies.
2. **`cache.rs` (PR #8)**: `Cached` transport keeps identity/types 60 min, projects 10 min, list IDs 15 min, items 60 min, and blobs. Reads one org-wide PR list and filters per project (fallback per project if refused). Optional `XTSTACK_SYNC=1` follows the Reporting Work Item Revisions API per org/project with a persisted `continuationToken` watermark in `sync.json` and falls back to full reads if refused.
3. **`memo.rs` (PR #10)**: `Memo` on the transport remembers identity/projects/types per PAT, checks changed work items with `workitemsbatch` revisions (full fields/links re-read at most every 10 min), parallelizes independent list reads, and raises ureq idle connections per host to 16.
4. **`share.rs` + PR threads alignment (PR #7)**: Home deep read and list refresh share one reply per PAT for 10 s; PR threads use the same URL from both paths. Also adds `events.rs` Service Hooks parser/relay contract and `PUSH.md`; push is not wired into the app.
5. **UI / CLI / build (PR #8, #10)**: Sync button + Cmd/Ctrl+R/F5; `xtstack pr list` skips work items/sprints; release profile fat LTO + `opt-level = "z"` for CLI crates; `package-macos.sh` runs `strip` and shares the stripped CLI binary; `rust-objcopy` may still warn on this toolchain.

## How each flow calls Azure DevOps

| Flow | Requests |
| --- | --- |
| Every operation | `connectionData` per PAT, now reused (60 min) instead of read per operation; fresh on auth/write/refusal. |
| Snapshot | per project: WIQL, `workitemsbatch` (200 ids per call); org-wide active PR lists by reviewer/creator; per PR: threads. Repeat polls use cached lists and revision checks. |
| Home | the same, plus completed PRs, current sprint, work item types, item links; quick refresh uses cached work-item fields when revisions did not move; per PR: commits, threads, checks, iterations. |
| Deep tick | Home and snapshot start together against the same `Shared` transport, so duplicate reads are coalesced. |
| Work item | detail and form at the same time; item detail reads `$expand=all`; comments/updates/links still fetched. |
| Pull request | diff, overview and builds at the same time; one blob per file side (20 for 10 files), blobs cached up to 32 MB. |
| Sprint, query | WIQL or iteration items, then `workitemsbatch`; lists cached by sync/revision state. |
| Mentions | one comment read per matching item, up to 50. |
| Auth login | verify twice; each verify reads identity, projects and probes WIQL, code and build. |
| Write | identity, a fresh pre-read, then the change; all kept replies dropped. |
| Update check | 1 GitHub request at startup. |

Compression was already on (gzip in ureq); ureq has no HTTP/2.

## Freshness rules

- Shared/Reuse replies: 10 s; metadata (identity, projects, types, current sprint) up to 10 min; blobs until app close or 32 MB.
- Cached `XTSTACK_SYNC` mode: project lists 15 min, items 60 min; unchanged project uses no WIQL/`workitemsbatch`; changed project uses WIQL then only changed/missing items; full fallback after 15 min / 60 min / write / refused call.
- Memo revision checks: work item fields/links checked by `System.Rev`; full fields/links re-read at least every 10 min; renames of area/iteration can lag up to 10 min.
- A write drops kept replies before and after it is sent; auth orders drop them too; HTTP 401/203/redirect/HTML and anonymous replies are never kept; failed replies are never kept; files stay in memory after account removal until app close (known limit).
- Lists are started every 2 min; deep Home every 5 min; `Pace` respects `Retry-After` holds. `XTSTACK_SYNC=1` can lag up to 15 min for a change Azure DevOps does not report and 1 hour for renamed areas/iterations; it is off by default and not yet proven against a real organization.

## Next steps

| # | Change | Effect | Cost and risk |
| --- | --- | --- | --- |
| 1 | Live measurement on a real org; validate cached revision/watermark behavior and rate-limit headers | Replaces assumptions | Needs real PATs; no live numbers yet |
| 2 | Service Hooks + small relay -> `events.rs` targeted refresh (`PUSH.md`) | Idle requests near 0 / seconds latency | Needs public HTTPS relay + admin; delivery gaps need slow full read |
| 3 | Read PR file blobs only when shown | Open 10-file PR: 33 -> about 13 | First view waits |
| 4 | Conditional requests (`If-None-Match`) if Azure DevOps supports them | Cuts unchanged GET bytes | Unverified |
| 5 | Persistent memory/file cache for blobs and links; size limits | Less re-fetch | Memory/disk tradeoff |
| 6 | Service Hooks SignalR/`/ _signalr/` | — | Undocumented/unsupported; do not ship |

Reporting API: [read reporting revisions](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/reporting-work-item-revisions/read-reporting-revisions-get?view=azure-devops-rest-7.1) (`continuationToken`, `isLastBatch`, `includeLatestOnly`, `includeDeleted`, `fields`; scope `vso.work`).

## Limits of the eval

- No real Azure DevOps: payload sizes, server latency and rate limits are unknown.
- The startup and deep tick are modelled as Home and snapshot side by side, as `Hub::install` and `tick_home` start them.
- Single-flight depends on timing in the app; the counts hold here because the 10 s window also covers reads that do not overlap.
- The full-stack table was produced during the 4-PR merge evaluation by wrapping the same fake transport in the merged production layers; `examples/ado_eval.rs` itself measures only the `Reuse` layer.
- Memory/disk cost rises with caches and `sync.json`; not measured.
