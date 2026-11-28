import { describe, expect, it } from "vitest"

import { formatDateTimeIn } from "@/lib/dates"

describe("formatDateTimeIn", () => {
  it("gives the moment in the clinic's own time zone, named", () => {
    expect(formatDateTimeIn("2026-11-10T13:00:00Z", "America/New_York")).toBe(
      "Tue, Nov 10, 2026, 8:00 AM EST"
    )
  })
})
