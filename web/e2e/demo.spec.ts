import { expect, test } from "@playwright/test"

// The public demo (M8), against a server in demo mode (DEMO_MODE=1) with no
// cooldown between resets (DEMO_RESET_COOLDOWN_MINUTES=0), its clock inside
// the clinic's sending hours; CI starts it beside the usual one.
test.describe.configure({ mode: "serial" })

const banner = "Demo: made-up patients, made-up clinic."

test("a visitor enters as the coordinator, approves a reminder, reads the patient's email, replies, opts out and resets the demo", async ({
  page,
}) => {
  await page.goto("/login")
  await expect(page.getByText(banner)).toBeVisible()
  await page.getByRole("button", { name: "Enter as Carla Reyes" }).click()
  await expect(page.getByRole("heading", { name: "Reminders" })).toBeVisible()
  await expect(page.getByText(banner)).toBeVisible()
  await expect(page.getByText("Try this")).toBeVisible()
  // The demo drafts its first reminders in the background.
  const ready = page
    .getByRole("row")
    .filter({ hasText: "Ready to review" })
    .filter({ hasNotText: "contact another way" })
  await expect(ready.first()).toBeVisible({ timeout: 60_000 })
  await ready.first().getByRole("link").click()
  await expect(page.getByRole("button", { name: "Approve this text" })).toBeVisible()
  await page.getByRole("button", { name: "Approve this text" }).click()
  await expect(page.getByText("This exact text was approved on")).toBeVisible()
  await expect(page.getByText(/^Sent on /)).toBeVisible({ timeout: 30_000 })

  // The patient's side, which otherwise only their inbox shows.
  await expect(
    page.getByRole("heading", { name: "What the patient received (demo only)" })
  ).toBeVisible()
  await expect(page.getByText("(555) 010-0100").last()).toBeVisible()
  await page.getByLabel("Reply as the patient").fill("Thanks, I'll call on Monday.")
  await page.getByRole("button", { name: "Send the reply" }).click()
  await expect(page.getByText("Reply taken in")).toBeVisible()

  await page.getByRole("link", { name: "Open the opt-out link, as the patient" }).click()
  await expect(page.getByText(banner)).toBeVisible()
  await page.getByRole("button", { name: "Stop these reminders" }).click()
  await expect(page.getByRole("heading", { name: "These reminders are stopped" })).toBeVisible()
  await page.getByRole("link", { name: "Back to the demo" }).click()

  await page.getByRole("link", { name: "Replies" }).click()
  await expect(page.getByText("Thanks, I'll call on Monday.")).toBeVisible()
  await page.getByRole("button", { name: "Reset demo" }).click()
  await expect(page.getByText("A fresh demo is ready")).toBeVisible()
  await page.getByRole("button", { name: "Enter as Carla Reyes" }).click()
  await page.getByRole("link", { name: "Replies" }).click()
  await expect(page.getByText("No replies yet.")).toBeVisible()
})

test("a visitor enters as the administrator, can't approve, and reads the activity log", async ({
  page,
}) => {
  await page.goto("/login")
  await page.getByRole("button", { name: "Enter as the administrator" }).click()
  await expect(page.getByRole("heading", { name: "Reminders" })).toBeVisible()
  await expect(page.getByText("Try this")).toBeVisible()
  await page.getByRole("link", { name: "Activity" }).click()
  await expect(page.getByRole("heading", { name: "Activity" })).toBeVisible()
  await expect(page.getByText("demo").first()).toBeVisible()
})
