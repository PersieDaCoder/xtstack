# Live updates and faster reads from Azure DevOps

Date: 2026-12-30. Branch `perf/azure-fetch`, from `origin/main` (`f076846`).

## Problem

Teammates work in Azure DevOps in the browser. Their changes showed late in XTStack, and the user had to sync by hand several times. Goal: see a change almost at once, with few requests and no throttling.

## Causes

1. **Changes were looked for too rarely.** Home lists every 2 min; Work, Inbox and PR threads every 5 min (`LISTS_EVERY`, `DEEP_EVERY` in `core/src/home.rs`). The quiet list refresh was skipped on the Review screen. A comment on the open PR waited for a manual sync.
2. **Reads ran in series.** Sign-in, then work items, then active PRs, then completed PRs, then one threads read for each active PR. Home did the same with PRs, sprints and items.
3. **Only 8 reads at a time.** A round trip takes about 150 to 200 ms however small the reply is, so 137 threads reads took about 4 s.
4. **Nothing showed until the last reply.** The lists waited for every PR thread.
5. **The wrong PAT was tried first.** Home asked each PAT of an organization in turn, also when it knew which one had listed the PR. About 270 of 738 requests were not needed.
6. **A refresh by hand dropped too much.** It cleared the work item types (1.8 MB) and file contents too.

Drawing is not the main cause: 2 to 32 ms for each frame on the saved lists (38 items, 361 PRs), measured while builds ran.

## Solution

### Live pulse (new)

`core/src/live/pulse.rs` asks what changed. `ui/src/app/pulse.rs` decides when to ask and what to update.

| Look | Every | Requests |
|---|---|---|
| Changed work items: yours, those on the screens, those of the open sprint | 2 s | 1 WIQL for each PAT and organization, plus 1 batch read if something changed |
| Threads of the open PR | 2 s | 1 |
| Active PR lists (votes, pushes, status, new and closed) | 8 s | 12 on this account set |
| Threads of 12 other watched PRs, in turns | 8 s | 12 |

- The window has focus: the times above. In the background: 30 s. On return to the window: at once.
- After an error: 30 s, or longer if `Retry-After` says so.
- The time runs from the end of one look to the start of the next. Only one look runs at a time.
- The WIQL uses `timePrecision=true` and `ChangedDate >= since`. `since` is the newest change seen, by the clock of the server, minus 10 s. A repeat is dropped by its revision.
- A PR has a mark: a hash of status, title, reviewers and votes, head commit, target, merge status, draft and auto-complete.
- A known item is replaced in place. A new item, a new state or a new assignee reads the lists again. A changed PR reads only its own threads and checks for Home (`HomeAsk::changed`).
- Pulse requests carry `Cache-Control: no-cache`, and `Reuse` lets them pass. Kept replies are dropped before the reads that follow a change.
- An edit that is not saved stays.
- The 2 and 5 min refreshes stay as a safety net.

### Faster reads

- Items, PR lists and sprints are read at the same time (`live.rs`, `live/home.rs`).
- `WIDTH` is 24, was 8. The connection pool keeps 48 for each host, was 16.
- `load_snapshot_early` gives the lists before the threads. `App::receive_early` keeps the known thread counts until the rest arrives.
- `Org::first_from` starts with the PAT that listed the PR.
- PR files and threads are read at the same time. The last 12 opened PRs show from memory at once and are then read again.
- A refresh by hand uses `stale`, not `forget`, and work item types stay.

## Measured

Real accounts, reads only. 4 connections, 38 to 39 items, 361 PRs (137 active).

| Action | Before | After |
|---|---:|---:|
| Lists on the screen, cold | 6.1 to 7.1 s | 1.0 to 1.5 s |
| Lists with all threads | 6.1 to 7.1 s | 2.5 to 3.1 s |
| Home, deep, cold | 14.5 to 18.7 s, 738 requests | 3.8 to 4.0 s, 464 to 466 requests |
| Home, light poll | 1.7 to 1.9 s | 0.9 to 1.1 s |
| Open PR, files | 0.9 to 1.3 s | 0.45 to 0.53 s |
| Pulse, nothing new | - | 0.3 to 0.4 s, 5 requests, 4 KB |
| Pulse with PR lists | - | 0.4 s, 17 requests, 725 KB |

Five minutes of pulses at the pace of the app: 124 looks, 1364 requests, 33.5 MB (unpacked), 0 failed, 0 throttled, no `Retry-After`. Median 0.34 s, p95 0.79 s, max 0.99 s.

Time until a change shows. **Calculated** from the interval and the measured reply times, not timed end to end:

| Change by a teammate | Before | After |
|---|---|---|
| Work item | 2 to 5 min | about 3 s |
| Comment on the open PR | manual sync | about 3 s |
| Vote, push, new PR | 2 to 5 min | about 9 s |
| Comment on another PR | up to 5 min | about 75 s |

Measure again (reads only; prints counts and times, no names):

```bash
cargo run --release -p xtstack-app --example live_perf            # one of each action
cargo run --release -p xtstack-app --example live_perf -- --soak  # adds 5 minutes of pulses
cargo run --release -p xtstack-app --example ui_perf              # frame times, no network
```

## Tests

`cargo test --workspace`: 572 passed, 0 failed. New: `core/tests/pulse.rs`, `ui/tests/live.rs`, `ui/tests/early.rs` and one test in `core/tests/calls.rs`.

## Other options

| Option | Delay | Why not now |
|---|---|---|
| Service Hooks with a relay | seconds (assumed) | Needs project admin rights and a public HTTPS server. See `crates/xtstack-core/PUSH.md`. |
| Service Hooks to Azure Service Bus or a Storage queue | seconds (assumed) | No server, but needs admin rights, an Azure resource and a key for each user. Not tested. |
| SignalR hubs of the web UI | about 1 s (assumed) | Internal and undocumented. No known support for PATs. |
| Reporting work item revisions | as the poll interval | Work items only, for the whole project. Exists behind `XTSTACK_SYNC=1`. Not compared with the WIQL. |
| Data providers of the web UI (`Contribution/HierarchyQuery`) | - | Undocumented. Could give comment counts for many PRs in one request. Not tested. |

## Not proven, and known weak points

1. No real edit by a teammate was watched in the running app. The soak drove the core loop, not the app window, and did not include the 2 and 5 min refreshes.
2. It is assumed that WIQL sees a change at once, and that a comment on a work item raises its revision and `ChangedDate`.
3. One organization that fails (for example, an expired PAT) marks the whole look as failed. Then **all** organizations are looked at only every 30 s.
4. The first look at a PR only learns its mark. A change between the list load and that first look waits for the 5 min refresh.
5. Comments on PRs that are not open take about 75 s with 111 watched PRs, and longer with more.
6. A deleted work item, and one that moves to another project, is seen only by the list refresh.
7. A good reply that carries `Retry-After` is held for that time before it is used (`Client::run`; old behaviour, not seen in the measurements).
8. The PR lists are about 720 KB (unpacked) each 8 s, also when nothing changed.
9. At most 400 known ids go in one WIQL, and at most 200 changed items come back. Anything over that is dropped without a message.
10. The TSTU cost of the pulse is not known. Azure DevOps showed no throttling in 5 min; a full day was not tried.
11. `feat/in-app-update` also changes `app.rs` and `dash.rs`, so expect small merge conflicts.
