import { describe, expect, it } from "vitest"

import type { EntryView } from "@/api/generated/EntryView"
import { dayOfDate, recallWindow } from "@/features/reminders/recall-window-model"

const entry = (action: string, at: string): EntryView => ({
  at,
  actor: "system",
  action,
  subject_type: "follow_up",
  subject_id: "f1",
  details: {},
})

describe("recallWindow", () => {
  it("spans whole weeks from the Monday before the choice to past the date to book by", () => {
    const window = recallWindow([entry("follow_up.selected", "2026-11-10T15:00:00Z")], "2026-12-10")
    // Monday 9 November to Sunday 13 December: five weeks.
    expect(window.start).toBe(dayOfDate("2026-11-09"))
    expect(window.days).toBe(35)
    expect(window.weeks).toHaveLength(5)
    expect(window.chosen).toBe(dayOfDate("2026-11-10"))
    expect(window.due).toBe(dayOfDate("2026-12-10"))
    expect(window.overdue).toBe(false)
    expect(window.stop).toBeNull()
  })

  it("shows at least four weeks for a short window", () => {
    const window = recallWindow([entry("follow_up.selected", "2026-11-10T15:00:00Z")], "2026-11-14")
    expect(window.days).toBe(28)
  })

  it("marks sends, replies, bookings and opt-outs, and stops at the first stop", () => {
    const window = recallWindow(
      [
        entry("follow_up.selected", "2026-11-10T15:00:00Z"),
        entry("reminder.drafted", "2026-11-10T15:00:00Z"),
        entry("reminder.sent", "2026-11-10T15:01:00Z"),
        entry("reminder.sent", "2026-11-17T15:01:00Z"),
        entry("follow_up.replied", "2026-11-18T15:00:00Z"),
        entry("reminder.skipped", "2026-11-12T15:00:00Z"),
      ],
      "2026-12-10"
    )
    expect(window.marks.map((mark) => mark.kind)).toEqual(["sent", "skipped", "sent", "replied"])
    expect(window.stop).toEqual({ day: dayOfDate("2026-11-18"), kind: "replied" })
  })

  it("knows a follow-up chosen after its date to book by is overdue", () => {
    const window = recallWindow([entry("follow_up.selected", "2026-11-10T15:00:00Z")], "2026-10-11")
    expect(window.overdue).toBe(true)
    expect(window.start).toBe(dayOfDate("2026-10-05"))
    expect(window.start + window.days).toBeGreaterThan(dayOfDate("2026-11-10"))
  })
})
