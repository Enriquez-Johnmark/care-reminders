// The recall window of one follow-up, laid out in whole weeks: from the day
// a rule chose the patient to the date to book by, with what happened on the
// way. Everything comes from the follow-up's timeline and its date to book
// by; nothing is computed about today (docs/frontend.md: dates are shown, not
// computed), so the window shows what happened, not what will.

import type { EntryView } from "@/api/generated/EntryView"

/** Something the patient saw or did, shown as a mark on the window. */
export type MarkKind = "sent" | "skipped" | "not-emailed" | "withdrawn" | StopKind

/** What stopped the follow-up. */
export type StopKind = "replied" | "booked" | "opted-out"

export type Mark = { day: number; kind: MarkKind; at: string }

export type RecallWindow = {
  /** The first day shown, a Monday, in days since 1 January 1970. */
  start: number
  /** How many days are shown: whole weeks. */
  days: number
  /** The Monday of each week shown. */
  weeks: number[]
  /** The day a rule chose the patient, if the timeline says. */
  chosen: number | null
  /** The date to book by. */
  due: number
  /** The rule chose the patient after the date to book by had passed. */
  overdue: boolean
  /** The first stop, if any. */
  stop: { day: number; kind: StopKind } | null
  marks: Mark[]
}

const DAY = 86_400_000

const markOf: Record<string, MarkKind> = {
  "reminder.sent": "sent",
  "reminder.skipped": "skipped",
  "reminder.not_emailed": "not-emailed",
  "reminder.withdrawn": "withdrawn",
  "follow_up.replied": "replied",
  "follow_up.booked": "booked",
  "follow_up.opted_out": "opted-out",
}

const stops = new Set<MarkKind>(["replied", "booked", "opted-out"])

/** A calendar date, "2026-12-10", as a day number. */
export function dayOfDate(date: string) {
  return Math.floor(Date.parse(`${date}T00:00:00Z`) / DAY)
}

/** A moment as the day number of its date where the viewer is, as the
 *  timeline's times are shown. */
export function dayOfMoment(moment: string) {
  const at = new Date(moment)
  return Math.floor(Date.UTC(at.getFullYear(), at.getMonth(), at.getDate()) / DAY)
}

/** A day number as the date it stands for, for formatting. */
export function dateOfDay(day: number) {
  return new Date(day * DAY).toISOString().slice(0, 10)
}

/** Days since the Monday of its week: 0 on a Monday, 6 on a Sunday. */
function weekday(day: number) {
  return (new Date(day * DAY).getUTCDay() + 6) % 7
}

const MIN_WEEKS = 4

export function recallWindow(timeline: EntryView[], dueBy: string): RecallWindow {
  const due = dayOfDate(dueBy)
  const selected = timeline.find((entry) => entry.action === "follow_up.selected")
  const chosen = selected ? dayOfMoment(selected.at) : null
  const marks = timeline
    .filter((entry) => entry.action in markOf)
    .map((entry) => ({ day: dayOfMoment(entry.at), kind: markOf[entry.action], at: entry.at }))
    .sort((a, b) => a.day - b.day || a.at.localeCompare(b.at))
  const firstStop = marks.find((mark) => stops.has(mark.kind))

  const days = [due, ...(chosen === null ? [] : [chosen]), ...marks.map((mark) => mark.day)]
  const low = Math.min(...days)
  // One day past the last, so the date to book by never sits on the edge.
  const high = Math.max(...days) + 1
  const start = low - weekday(low)
  const weekCount = Math.max(MIN_WEEKS, Math.ceil((high - start + 1) / 7))
  return {
    start,
    days: weekCount * 7,
    weeks: Array.from({ length: weekCount }, (_, index) => start + index * 7),
    chosen,
    due,
    overdue: chosen !== null && chosen > due,
    stop: firstStop ? { day: firstStop.day, kind: firstStop.kind as StopKind } : null,
    marks,
  }
}
