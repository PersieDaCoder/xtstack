# Live updates and faster reads from Azure DevOps

Date: 2026-12-30. Branch `perf/azure-fetch`. Measured against `f076846`.

## Problem

Teammates work in Azure DevOps in the browser. Their changes showed late in XTStack, and the user had to sync by hand several times. Goal: see a change almost at once, with few requests and no throttling.

## Causes

1. **Changes were looked for too rarely.** Home lists every 2 min; Work, Inbox and PR threads every 5 min (`LISTS_EVERY`, `DEEP_EVERY` in `core/src/home/home_schedule.rs`). The quiet list refresh was skipped on the Review screen. A comment on the open PR waited for a manual sync.
2. **Reads ran in series.** Sign-in, then work items, then active PRs, then completed PRs, then one threads read for each active PR. Home did the same with PRs, sprints and items.
3. **Only 8 reads at a time.** A round trip takes about 150 to 200 ms however small the reply is, so 137 threads reads took about 4 s.
4. **Nothing showed until the last reply.** The lists waited for every PR thread.
5. **The wrong PAT was tried first.** Home asked each PAT of an organization in turn, also when it knew which one had listed the PR. About 270 of 738 requests were not needed.
6. **A refresh by hand dropped too much.** It cleared the work item types (1.8 MB) and file contents too.

Drawing is not the main cause: 2 to 32 ms for each frame on the saved lists (38 items, 361 PRs), measured while builds ran.

## Solution

### Live pulse (new)

`core/src/data/live_pulse.rs` asks what changed. `ui/src/data/live_pulse_state.rs` decides when to ask and what to update.

| Look | Every | Requests |
|---|---|---|
| Changed work items: yours, those on the screens, those of the open sprint | 2 s | 1 WIQL for each PAT and organization, plus 1 batch read if something changed |
| Threads of the open PR | 2 s | 1 |
| Active PR lists (votes, pushes, status, new and closed) | 8 s | 12 on this account set |
| Threads of 12 other watched PRs, in turns | 8 s | 12 |

- The window has focus: the times above. Another window has focus: 5 s (PR lists 8 s) for 10 min, then 30 s. On return to the window: at once.
- Each PAT on each organization has its own `since` and its own waits. After an error it waits 10 s, after a refusal 5 min, or longer if `Retry-After` says so. The others go on. A return to the window ends only the 10 s wait. While `Retry-After` runs, the automatic full refresh and Home reads wait too. The item lists of that PAT are read when the wait ends.
- A look is not sent again and does not sleep. `Retry-After` on a good reply counts too.
- The time runs from the end of one look to the start of the next. Only one look runs at a time.
- The WIQL uses `timePrecision=true` and `ChangedDate >= since`. `since` is the newest change seen, by the clock of the server, minus 10 s. Until the first change it stays at 5 min before the first look. A repeat is dropped by its revision, and an item is never replaced by an older revision.
- A PR has a mark: a hash of status, title, reviewers and votes, head commit, target, merge status, draft and auto-complete.
- A known item is replaced in place. A new item, a new state or a new assignee reads the work item lists again, without the PRs (`load_items_with`). A list that does not come keeps its old items and is asked for again after 30 s. The filter stays. A new or closed PR reads all of the lists. A changed PR reads only its own threads and checks for Home (`HomeAsk::changed`).
- Pulse requests carry `Cache-Control: no-cache`, and `Reuse` lets them pass. `Reuse`, `Cached` and `Shared` are all cleared before the reads that follow a change.
- The first look at a PR is compared with what the app shows. A change during an overview read starts one more read after it.
- An edit that is not saved stays, and so does a vote that is not sent.
- The 2 and 5 min refreshes stay as a safety net.

### The preview beside a list (Blood app)

The list rows do not have the parent or the children. When the selection rests on an item for 250 ms (`PEEK_MS` in `packages/gui/item_open_state.blood`), the preview reads the details of that item: 1 request, plus up to 3 for linked items, comments and history. Each item is read one time, and again after the pulse sees a change. Nothing is read while the preview is hidden or while `Retry-After` runs. Pictures of comments are read only when the item opens.

### Faster reads

- Items, PR lists and sprints are read at the same time (`core/src/data/read_snapshot.rs`, `core/src/home/read_home.rs`).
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
| Work item lists after a change | 175 to 178 requests | 0.7 s, 11 requests, 13 KB |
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

## Notifications

Most mails from Azure DevOps are about work items: mentions, assignments and changes. The app told only about pull requests. Now one look gives both.

- The pulse WIQL has `OR [System.Id] IN (@RecentMentions)`, so a mention on an item of somebody else is seen too. The macro works over REST on both organizations that were tried.
- A change makes a Home read. That read has one more WIQL for each PAT and organization (`list_mentions`, items changed in the last 7 days), and one batch read when an item is not in your own list. Comments are read only for an item whose comment count grew, or that is new to the app.
- `home::look` compares the reply with the marks and gives the events. `System.ChangedBy` leaves out your own changes. Only the last revision is known: if you change the state and somebody edits the item before the next look, the state change counts as theirs.
- `App::take_events` posts the banners and fills the list behind the bell (`notifications.json`: titles and names, no comment text).
- The measured request counts above are from before this change.

## Tests

`cargo test --workspace`: 656 passed, 0 failed, after the merge with `main`. New: `core/tests/live_pulse_tests.rs`, `ui/tests/live_pulse_screen_tests.rs`, `ui/tests/early_lists_tests.rs` and one test in `core/tests/request_count_tests.rs`.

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
2. It is assumed that WIQL sees a change at once. A comment on a work item does raise its revision: 28 of 28 cases, on 2 items.
3. A PAT that is refused is asked again after 5 min. Until the next list refresh, no message says that this organization is not watched.
4. The first look at the PR lists only learns their marks. A vote or push between the list load and that look waits for the 5 min refresh. A comment does not.
5. Comments on PRs that are not open take about 75 s with 111 watched PRs, and longer with more.
6. A deleted work item, and one that moves to another project, is seen only by the list refresh.
7. One slow pulse read can stop the looks for up to 60 s, the limit of one request.
8. The PR lists are about 720 KB (unpacked) each 8 s, also when nothing changed.
9. At most 400 known ids go in one WIQL, and at most 200 changed items come back. Anything over that is dropped without a message.
10. A WIQL costs about 0.004 to 0.006 TSTU. Git replies carry no cost header, so the cost of the PR part is not known. A full day was not tried.
11. The measurements are from before the merge with #72, #73 and #74. Those do not change the reads.
12. The app does not know if you are at the computer. In focus, it keeps the full pace while you are away.
13. While one organization asks to wait, the automatic full refresh and Home reads wait for all organizations, for at most 1 h. The small looks at the others go on.
