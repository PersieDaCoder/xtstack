# Azure DevOps API eval

How XTStack calls Azure DevOps, what it costs, and what to do next.

```bash
cargo run -p xtstack-core --example ado_eval              # the report
cargo run -p xtstack-core --example ado_eval -- --routes  # per endpoint, for every action
cargo run -p xtstack-core --example ado_eval -- --direct  # without the Reuse transport
cargo test -p xtstack-core --test eval --test reuse       # budgets and cache rules
```

No network and no PAT. `tests/support/meter.rs` records every request that goes through `client::Transport`. `tests/support/world.rs` is an invented server: 2 organizations, 2 PATs, 3 projects, 30 open work items per project, 12 open pull requests.

## What the numbers mean

| Number | How far to trust it |
| --- | --- |
| Requests, repeats | Exact for this data set. The count grows with projects and pull requests. |
| Bytes | Invented payloads. Compare before with after, not with a real organization. |
| Time | A simulated 50 ms round trip per request. No server time, no TLS. Varies about 10% between runs. |
| Retries | 0 here. `tests/eval.rs` checks that the meter counts them. |

## Before and after

Before = commit "Add an offline eval of Azure DevOps request cost" (production code as on `main`).

| Action | Requests before | After | ms before | After |
| --- | ---: | ---: | ---: | ---: |
| Start the app | 97 | 74 | 1111 | 914 |
| Home poll, lists (every 2 min) | 25 | 20 | 724 | 596 |
| Home poll, deep (every 5 min) | 52 | 44 | 993 | 858 |
| Deep tick (Home + snapshot) | 78 | 47 | 988 | 689 |
| Open a work item | 13 | 6 | 164 | 120 |
| Open a pull request | 36 | 33 | 378 | 331 |
| Compare iterations (after opening) | 24 | 3 | 373 | 170 |
| Open the same pull request again | 36 | 13 | 378 | 169 |
| `xtstack pr list` | 61 | 44 | 981 | 601 |
| **Idle hour, nothing changes** | **1536** | **1092** | | |

Idle hour: identity reads 96 -> 12, work item type reads 108 -> 18, sent 505 KB -> 410 KB, received 17.7 MB -> 16.6 MB.

**The goal of 1000x was not reached.** The best single action is 8x (compare). The idle hour is 1.4x. Bytes are almost the same, because `workitemsbatch` is 14.9 of the 16.6 MB and this change does not touch it.

## How each flow calls Azure DevOps

| Flow | Requests |
| --- | --- |
| Every operation | `connectionData` per PAT, then the reads. Before this change, it was read again for each operation. |
| Snapshot | per project: WIQL, `workitemsbatch` (200 ids per call), PR lists by reviewer and by creator; per PR: threads |
| Home | the same, plus completed PRs, current sprint, work item types, item links; per PR: commits, threads, policy evaluations, iterations |
| Deep tick | Home **and** the snapshot, so the lists are read twice (`xtstack-ui/src/app/dash.rs`, `tick_home`) |
| Work item | detail and form at the same time: the item, its comments, updates, linked items, types |
| Pull request | diff, overview and builds at the same time; one blob per file side (20 for 10 files) |
| Sprint, query | WIQL or iteration items, then `workitemsbatch` |
| Mentions | one comment read per matching item, up to 50 |
| Auth login | verify twice; each verify reads identity, projects and probes WIQL, code and build |
| Write | identity, a fresh pre-read, then the change |
| Update check | 1 GitHub request at startup |

## What this change does

1. `reuse.rs`: a `Transport` that sends overlapping reads once, shares a reply for 10 s, keeps identity, projects, work item types and the current sprint for 10 min, and keeps file blobs (they never change) up to 32 MB.
2. Snapshot and Home read PR threads by the same URL.
3. Item detail reads `$expand=all`, as the form does.
4. `xtstack pr list` does not read work items and sprints.
5. ureq keeps 16 connections per host, not 3. Two waves of 8 reads: 13 connections before, 8 after (`tests/transport.rs`).

Compression was already on: ureq has `gzip` by default.

## Freshness rules

- A write drops everything that is kept except blobs, before and after it is sent. The checks before a write always reach the server.
- A refresh or retry that the user asks for drops it too. So does every account order except load.
- HTTP 401, 203, a redirect or a sign-in page drops what that PAT read.
- A failed reply is never kept. Callers that wait for the same read get the same failure.
- An anonymous identity (`200` for a refused PAT) is not kept.
- Blobs stay in memory until the app closes or the 32 MB limit, also after you remove an account.

## Next steps, in order

Estimates are for the idle hour of 1092 requests. None of these is built.

| # | Change | Effect | Cost and risk |
| --- | --- | --- | --- |
| 1 | Reporting Work Item Revisions with a saved watermark, in place of WIQL + full batches | -31% requests, about -90% received bytes | Needs a local item store. Returns all items, not only mine; first sync not measured. |
| 2 | No background threads and checks per PR; read on open | with 1: -58% requests | Home notices new comments and failed checks later. |
| 3 | Snapshot built from Home on the deep tick | 3 batch reads per tick, the largest ones | UI change. |
| 4 | Load a file blob when the file is shown | open a 10-file PR: 33 -> about 13 | First view of each file waits. |
| 5 | Service Hooks push | idle requests near 0 | Needs a public HTTPS relay that someone runs. |

Reporting API: [read reporting revisions](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/reporting-work-item-revisions/read-reporting-revisions-get?view=azure-devops-rest-7.1) (`continuationToken`, `isLastBatch`, `includeLatestOnly`, `includeDeleted`, `fields`; scope `vso.work`).

Not checked: whether these endpoints answer `If-None-Match`. No estimate is given for conditional requests.

## Limits of the eval

- No real Azure DevOps: payload sizes, server latency and rate limits are unknown.
- The startup and deep tick are modelled as Home and snapshot side by side, as `Hub::install` and `tick_home` start them.
- Single-flight depends on timing in the app. The counts hold here because the 10 s window also covers reads that do not overlap.
