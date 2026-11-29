# The React app

The care coordinator's and administrator's pages: the due list (Reminders), one reminder's review page, Replies, Activity and the login pages. The patient's one page, the opt-out page, is rendered by the Rust server (`src/web/opt_out.rs`) in the same look.

## Principles

- **The app only shows data and asks the API to act.** Every rule that protects an acceptance criterion (who may approve, what blocks a draft, when an email may go) is the API's.
- **Dates are shown, not computed.** The app formats the dates the API sends, in the viewer's time zone; it never reads today's date to decide anything. The recall window shows what has happened, not what will.
- **Words carry every state.** A colour always comes with its word or sentence, so colour is never the only signal.
- **Colours live in `web/src/styles/globals.css`,** as tokens; components use the tokens (`bg-due`, `text-muted-foreground`), never raw colours.

## The look (2026-11-28)

Each product in the series has its own look, at the owner's request ([decisions](decisions.md)); the method is Impeccable's playbooks for an *Operate* surface: the world lends type, palette, density and one signature move, and the navigation and controls stay the standard shadcn/ui ones.

- **World:** the recall postcard and the appointment card on the fridge: a due window, a date to book by.
- **Type:** Figtree (`@fontsource-variable/figtree`, self-hosted), one family. A fixed scale of about 1.2: 12, 14, 16, 18 and 22 px. Body and the draft are 16 px; tables and metadata 14 px. Dates and counts use tabular figures.
- **Palette** (light only: a clinic's front desk in daylight):

| Role | Token | Value |
|---|---|---|
| Shell (header, login ground) | `--shell` | `oklch(0.38 0.09 30)`, deep brick |
| Ground | `--background` | white |
| Second neutral layer (table heads, toolbars, the action bar) | `--muted` | `oklch(0.968 0.007 50)` |
| Primary action, focus | `--primary`, `--ring` | brick, `oklch(0.45 0.115 32)` |
| Due (ready to review, the recall window, waiting to go) | `--due`, `--due-soft`, `--due-foreground` | marigold, `oklch(0.82 0.14 80)` |
| Booked, approved, sent | `--success`, `--success-soft` | green |
| Stopped (skipped, opted out, after a stop) | `--stopped`, `--stopped-soft` | warm grey |
| Failed a check | `--destructive` | red, `oklch(0.52 0.2 22)`, only for what failed |

  Text selection is a soft marigold, the caret brick. Body text is at least 4.5:1 on its ground.
- **Density:** medium. Controls are 36 px high (32 px small); table rows have 12 px of padding.
- **Corners:** controls 8 px, panels 12 px, dots and marks round.
- **Shell:** a brick header with the product, the clinic and who is logged in; the places are tabs, and the current one is white, opening onto the page below.
- **Signature move: the recall window.** On a reminder's page, the follow-up's window is drawn as a band across the weeks (`features/reminders/recall-window.tsx`): marigold from the day a rule chose the patient to the date to book by, a pin at that date, red before it when the patient was chosen after it had passed, grey after a stop. Each send, reply, booking, opt-out and skip is a mark on its day, and a sentence beneath says the same in words. Its layout is worked out from the timeline in `recall-window-model.ts`, which has its own tests. It is the one place the band appears.
- **The demo's login page** (2026-11-29): one white panel on the brick shell, the email and password form first with a full-width "Log in", and the demo accounts beneath it in the second neutral layer: one bordered list, each account a button showing its role, email and the demo password, with a calendar or clipboard mark. Choosing one fills the form, marks the account "Filled in" (its mark turns brick) and moves focus to "Log in"; it never logs in by itself. The demo banner is left to the pages after logging in.
- **Motion:** state changes only, 150 ms; none under `prefers-reduced-motion`.

## Components

shadcn/ui (Base UI, "nova" style), copied into `src/components/ui` by `scripts/vendor-shadcn.mjs`; read every file it writes before committing it. The copies are adjusted for this look (control heights, the table head, the button's hover and the alert's warning variant).

## Checks

Before a commit that touches `web/`: `pnpm --dir web lint`, `typecheck`, `test` and `build`. `pnpm --dir web e2e` runs the browser tests against a running server.
