# Architecture

Status: **Round 1 decided 2026-11-11.** The spec is [product/spec.md](product/spec.md); the engine is [Nudgewright](https://github.com/Enriquez-Johnmark/nudgewright) v0.4.5. The patterns reused come from [Lab Report Assistant](https://github.com/Enriquez-Johnmark/lab-report-assistant) and [Kompleto](https://github.com/Enriquez-Johnmark/kompleto).

## What the engine already gives

Checked in Nudgewright v0.4.5 before this was written:

| Engine module | Used for |
|---|---|
| `outbox` | Each reminder's email: approval bound to a content hash, sending exactly once, the crash test, pre-send checks that refuse a message or hold it until later, and cancelling an approved message before it goes (D3, E1–E5, F1) |
| `inbound` | Parsing replies and recognising automatic replies (F2) |
| `signed` | The opt-out link and the reply code (F3, F4) |
| `accounts` | Login by emailed link, sessions, the administrator and the care coordinator (H1) |
| `llm`, `cost_log` | Calling Claude and logging each call's cost (I3) |
| `audit` | The append-only log: a database trigger refuses updates and deletes (G1, G2) |
| `clock`, `ids`, `tenants` | Time only through the injected `Clock`; typed IDs; every query scoped to a `TenantId` (A4) |

## Code home (Round 1, 2026-11-11)

- **One Rust crate** with modules, the engine re-exported as `crate::engine`. Its own modules:

| Module | What it does | Criteria |
|---|---|---|
| `fhir` | Reads FHIR R4 into strict types (patients, results, visits, discharges, orders, appointments); refuses what it can't read | H2 |
| `fhir_server` | Fetches the clinic's data from its FHIR server, adapted from Lab Report Assistant: https only (or this computer), time and size limits, same server only | H2, H3 |
| `demo_data` | The generator of the made-up patients and their care, with the planted tricky cases | A1 |
| `rules` | The three rule types as plain functions over a patient's data; rule versions | B1–B5 |
| `follow_ups` | Follow-ups, their reminders and stops | B2–B4, E6, F1 |
| `drafting` | Builds the model request (kind, which reminder, tone); parses the answer; fills the fill-ins | A2, C1, C6 |
| `checks` | The draft checks and the reading level | C2–C5, C7, D4 |
| `review` | Approve, edit, use the template, new draft, skip | D1–D6 |
| `sending` | The pre-send checks, replies and the opt-out page | E1–E5, E7, F2–F4 |
| `evidence` | The evidence pack | J1 |
| `web` | The JSON API, the opt-out page and serving the React app | H1 |

- **The clinic is the engine's tenant.** Every repository function takes a `ClinicId` (the engine's `TenantId`). The exceptions:
  - system-wide workers (the outbox sender and job workers), which still name the row's tenant in every update;
  - login, before any clinic is known;
  - the opt-out page and the reply webhook, which find the follow-up from a signed code.
- **Drafting** is a sweep in the same worker: each minute it drafts every reminder that is due, one at a time. A failure is logged and retried on the next pass, and never stops the worker. With one clinic's few dozen reminders a day this is enough; many clinics, or a slow model, would move drafting to the engine's job queue, run in parallel.
- **The hourly fetch** is a sweep in the worker (`work`): each minute it fetches for every clinic not fetched from in the last hour, so a missed hour catches up. It assumes one worker; a second would need a lock on the clinic's row.
- **FHIR fetching stays in this product.** Nudgewright's rule is that the engine holds nothing domain-specific, so the Lab Report Assistant's fetch code is copied and adapted here rather than moved into the engine.

## Who is due is decided by rules, never the model (Round 1, 2026-11-11)

- Each rule type is a plain function from a patient's data and the rule's settings to "due, by this date, for this reason" or "not due". It makes no model call and no database call, so B1–B5 are unit tests.
- Each change to a rule stores a new **rule version**; a follow-up keeps the version that selected it.
- **One follow-up visit answers every follow-up of its type:** a booked or fulfilled `FOLLOWUP` appointment after a result or discharge stops each open after-result and after-discharge follow-up it comes after, since one visit can cover both; a `ROUTINE` one answers screening recalls.
- **The day the rules use** is the clinic's own day, in its time zone (`clinic set-time-zone`, `America/New_York` until set): choosing, the reminders' planned days and the sending hours all use it.
- A patient whose stored record **isn't current** (gone from the server at the last fetch, or their newer record refused) is never selected: the rules don't remind on stale data. Staff see the reason.

## One approval covers the text and the email (Round 1, 2026-11-11)

- The coordinator's approval, in **one database transaction**, stores the **content hash of the reminder's exact text** and puts its **email** into the outbox, already approved. Either both happen or neither ([ADR 0001](adr/0001-one-approval-covers-the-text-and-the-email.md)).

## Sending rules, checked again just before sending (Round 1, 2026-11-11)

A `PreSendCheck` runs at approval and again before each send:

- **held until later** (the engine's "not until"): more than 1 reminder that day or 3 that week for the patient, or outside 8 am–6 pm on weekdays, clinic time;
- **refused**: the follow-up has stopped, the patient asked not to be emailed, or the patient's record isn't current (they may have been removed from the clinic's server; their open follow-ups wait rather than stop, in case they come back).

A booking found at a fetch also **cancels** an approved reminder that hasn't gone yet.

## Replies and opting out (Round 1, 2026-11-11)

- Each reminder's reply-to address carries a **signed code**, so a reply finds its follow-up. Replies arrive on a signed inbound webhook; automatic replies are ignored. In the demo, a "simulate a reply" command stands in for real inbound mail.
- The **opt-out page** is server-rendered from a signed link, in the clinic letter style. Opening it shows a button; only pressing it records the opt-out, for that kind of reminder.

## Reading level (Round 1, 2026-11-11)

- The **Flesch–Kincaid grade** is computed in code on the draft with its fill-ins replaced by fixed sample words, so the same draft always scores the same.

## Recorded model answers (Round 1, 2026-11-11)

- As in Lab Report Assistant, Claude's answers are recorded once with the owner's key and replayed in tests, CI and the demo (`serve --recorded`), so they need no key and cost nothing.

## Checks (Round 1, 2026-11-11)

Before every commit: `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings` and `cargo nextest run --all-features --locked`; for `web/`, its lint, typecheck, tests and build. CI also runs the browser tests against a real HAPI FHIR server and builds the evidence pack.

## The public demo (2026-11-28)

- **A module, `demo`, and its addresses under `/api/demo/`,** routed only when `DEMO_MODE=1`; outside demo mode they are "not found" like any unknown address (K1).
- **A reset is a new demo clinic, never a deletion** (K6). The log and the outbox are append-only, and a fresh tenant needs no change to them. `demo_clinics` lists each reset's clinic as soon as it exists, and its two people's shared sessions once they are made; the demo accounts log in to the newest finished one. A reset that fails partway leaves a listed clinic without sessions, which nothing enters or sweeps. One reset runs at a time; another is refused at once rather than waiting. It is read before any clinic is known, like a login: the one lookup there not scoped to a clinic. Older demo clinics stay as they were, and the hourly fetch and the drafting sweep skip them, so they never fetch or spend the live drafts again.
- **Demo accounts** (2026-11-29): the two people have fixed addresses (`carla.reyes@demo.example.test`, `admin@demo.example.test`) that name a person, not a clinic's member, and share one password (`DEMO_PASSWORD`, by default `made-up-data`), all shown on the login page: a way in to made-up data that the page gives anyone. `POST /api/demo/login` checks the pair in constant time before anything is read from the database, so a wrong guess costs nothing, then hands the visitor that person's shared session (K2, K11).
- **The demo clinic's data** is the generator's, made for the clinic's day at the reset. With `DEMO_FHIR_URL` (a FHIR server on this computer), the reset first loads the made-up patients into it, made for that day, and sets it as the clinic's server, so the administrator can fetch; if that fails, the generator's records are saved directly.
- **The daily limit on live drafts** is one count per clinic day (in `DEMO_TIME_ZONE`), taken in one statement before each live call, so parallel drafts can't pass it together. Past it, `write_draft` replays Claude's recorded answer (`evalset/recorded`), else uses the template, with a warning that says so; nothing is added to the cost log, since nothing was paid.
- **Never a real email:** the demo's send-time check refuses any address outside the domains reserved for tests (RFC 2606), before the sending rules.
- **The patient's email** is read from the outbox in demo mode only, for a sent reminder of the visitor's clinic; "reply as the patient" passes through the same `receive` as the signed webhook.

## Build order (Round 1, 2026-11-11)

| Milestone | What | Criteria | Status |
|---|---|---|---|
| M1 | Data and fetching: the generator, FHIR reading, HAPI FHIR, fetching, clinic scoping, the first evidence pack | A1, A3, A4, H2, H3, J1 | done (2026-11-11) |
| M2 | Rules and follow-ups | B1–B5 | done (2026-11-11) |
| M3 | Drafts and checks: the model request, fill-ins, every check, recorded answers, the 40 bad drafts, the drafting job | A2, C1–C7, E6, I1 | done (2026-11-11) |
| M4 | Logins, review and the activity log, with the staff pages | D1–D6, G1–G3, H1 | done (2026-11-11) |
| M5 | Sending and stops: the outbox, caps, sending hours, no-email patients, the opt-out page, replies, bookings | E1–E5, E7, F1–F4 | done (2026-11-11) |
| M6 | Measurement: Claude's recorded drafts, Sonnet against Haiku against the template | I2, I3 | done (2026-11-11) |
| M7 | Showcase: README, screenshots, walkthrough video, portfolio page | none | done (2026-11-11) |
| M8 | Public demo: demo mode, demo accounts, the patient's email, the daily limit on live drafts, resets | K1–K11 | done (2026-11-28; K2 amended and K11 added 2026-11-29) |

Each milestone ends with a code review and an evidence page.
