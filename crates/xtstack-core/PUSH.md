# Push updates instead of polling: evaluation

Status: proposed. Nothing in the app uses push today. `xtstack_core::data::service_hook_events` holds the parts that do not
need a server: the event parser and the relay contract.

## Decision

1. Done: the two loads of a deep tick share one reply for the same read (`xtstack_core::ado_http::share`). No
   server, no admin, no new trust.
2. Next, if wanted: Service Hooks with a small relay, opt-in, for teams that have an admin for it. Keep a
   slow full read as the net.
3. Do not use the `/_signalr/` hubs.

## Measured

`cargo test -p xtstack-core --test request_traffic_tests -- --nocapture`. Request counts are exact for the fake world.
Bytes depend on the fixture sizes and are not Azure DevOps sizes. One PAT, idle, no changes; merged v0.1.2 request cuts are active.

| Requests | small before | small after | large before | large after |
|---|---:|---:|---:|---:|
| One deep tick (Home deep + list refresh) | 39 | 27 | 69 | 52 |
| Idle hour (24 list reads + 12 deep ticks) | 684 | 540 | 1404 | 1200 |

Small is 1 project, 8 active PRs, 15 work items. Large is 4 projects, 40 PRs, 120 items. A Home lists
read (every 2 min) is 9 / 24.

The repeats were identity, project list, active PR lists, one work item query, and every PR's threads. The
list refresh now asks for threads at the same address as Home. A reply is shared for 10 s, only for reads,
only for the same PAT, and only after a clean 200. A write by the app drops all of them.

Replies in series for one deep tick (the wait), with a fake 50 ms reply: 11 to 11 small, 13 to 12 large.
These are timings, so they move by one or two between runs.

A change is seen after at most 2 min for lists, and at most 5 min for PR threads and checks. Those are the
timer constants in `home/home_schedule.rs`.

## Options

| Option | Delay to see a change | Idle requests per hour, small / large | Needs |
|---|---|---|---|
| Polling, before this share change | up to 2 to 5 min | 684 / 1404 | nothing |
| Polling, now | up to 2 to 5 min | 540 / 1200 | nothing |
| Service Hooks, relay, full read every 15 min | seconds (assumed) | 108 / 208 (modelled) | admin, HTTPS service |
| Service Hooks, relay, full read every hour | seconds (assumed) | 27 / 52 (modelled) | admin, HTTPS service |
| Work item revisions watermark | as today | implemented opt-in (`XTSTACK_SYNC=1`); see `EVAL.md` | local item store (`sync.json`) |
| SignalR | - | - | not supported |

The push numbers are a model of a targeted refresh that the app does not have: one batch read for a work
item, three reads (PR, threads, checks) for a PR. With 30 events an hour and an hourly full read: 87 / 112.
With 300 events an hour and a full read every 15 min, the small world sends more than polling does (708
against 540); the large world saves (808 against 1200) unless events that arrive together are read
together.

No option here reaches 1000x. That needs no full read at all, and then a lost event stays lost.

## Service Hooks

Facts from Microsoft Learn ([events](https://learn.microsoft.com/en-us/azure/devops/service-hooks/events),
[webhooks](https://learn.microsoft.com/en-us/azure/devops/service-hooks/services/webhooks),
[troubleshoot](https://learn.microsoft.com/en-us/azure/devops/service-hooks/troubleshoot),
[overview](https://learn.microsoft.com/en-us/azure/devops/service-hooks/overview)):

- Events: `workitem.created`, `.updated`, `.deleted`, `.restored`, `.commented`; `git.pullrequest.created`,
  `.updated`, `.merged` (a merge was attempted); `ms.vss-code.git-pullrequest-comment-event`;
  `build.complete`. One subscription per event type and project.
- Filters: area path, work item type, tag and changed field for work items; repository and branch for PRs.
- Creating one needs "Edit subscriptions" and "View subscriptions". By default only project administrators
  have them.
- Authentication: HTTP basic auth, which needs HTTPS. No payload signature is documented. Localhost and
  special address ranges cannot be targets.
- Payload limit: 2 MB.
- Replies 408, 502, 503, 504: up to 8 retries in 183 s. Reply 410: disabled. Any other error: probation,
  where new events are lost, then up to 7 retries at most 15 h apart, then disabled.
- Also disabled after six months without a delivery, or when the creator leaves the project.
- Ordering and delivery time are not documented.

So a full read on a slow timer, and at app start and after sleep, is required.

## How a desktop app receives them

A relay with a public HTTPS address:

- `POST /hook`: `Relay::accept`. 401 for a wrong password, otherwise 200, so a body of no use does not put
  the subscription on probation.
- `GET /events?epoch=&seq=`: `Relay::since`, as a long poll. `reconcile: true` means read everything.
  The relay must sign the reader in first, with a key of its own. It never gets a PAT.
- State is in memory, so run one instance. A restart takes a new `epoch`.

Set each subscription to "Resource details: Minimal" and "Messages: None", so titles and comments stay in
Azure DevOps. A hint is an organization, a kind and an id, and the app reads the rest with its own PAT, so a
forged, repeated or late event costs one read and changes nothing. **Not checked:** which fields "Minimal"
really sends. Test one delivery of each type before relying on it.

In the app this needs: a relay address and key, off by default, with the key in the vault; a request path
for that one host that cannot carry a PAT (`client.rs` allows only Azure DevOps hosts); and the targeted
refresh.

Service Hooks can also write to an Azure Service Bus or Storage queue
([consumers](https://learn.microsoft.com/en-us/azure/devops/service-hooks/consumers)). Then there is no
server to run, but each developer needs their own queue or topic subscription and an Azure key. The
receiving side was not evaluated.

## Work item revisions watermark

`_apis/wit/reporting/workitemrevisions` with `continuationToken`, `includeLatestOnly`, `includeDeleted` and
`fields` returns only what changed
([reference](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/reporting-work-item-revisions/read-reporting-revisions-get)).
It covers work items only, for everyone in scope and not just the user. The PR list has no "changed since"
filter, so PR reads stay as they are. Implemented opt-in in v0.1.2 (`XTSTACK_SYNC=1`; see `EVAL.md`) with
a persisted watermark in `sync.json`; still experimental and not proven against a real organization.

## SignalR

The web UI gets live updates over internal `/_signalr/` hubs. The extension packages publish some event
types, but no endpoint, sign-in or contract for a client outside the browser, and nothing about PATs. It
would break without notice. Do not ship it.

Rate limit, for scale: 200 TSTUs in five minutes per user, with `Retry-After` and `X-RateLimit-*` headers
([rate limits](https://learn.microsoft.com/en-us/azure/devops/integrate/concepts/rate-limits)). A request
count does not convert to TSTUs.
