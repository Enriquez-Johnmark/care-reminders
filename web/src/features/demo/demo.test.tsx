import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import type { ReactNode } from "react"
import { MemoryRouter } from "react-router"
import { afterEach, describe, expect, it, vi } from "vitest"

import type { DemoInfo } from "@/api/generated/DemoInfo"

import { DemoBanner } from "./demo-banner"
import { DemoLogin } from "./demo-login"
import { PatientEmail } from "./patient-email"

function wrap(children: ReactNode) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return (
    <QueryClientProvider client={client}>
      <MemoryRouter>{children}</MemoryRouter>
    </QueryClientProvider>
  )
}

/** Answers each API path with a status and a JSON body. */
function answer(byPath: Record<string, [number, unknown]>) {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (path: string) => {
      const [status, body] = byPath[path] ?? [404, { message: "Not found.", problems: [] }]
      return new Response(JSON.stringify(body), { status })
    })
  )
}

const info: DemoInfo = {
  people: [
    {
      person: "coordinator",
      role: "Care coordinator",
      name: "Carla Reyes",
      email: "carla.reyes@demo.example.test",
      does: "Approves each reminder.",
    },
    {
      person: "administrator",
      role: "Administrator",
      name: null,
      email: "admin@demo.example.test",
      does: "Reads the activity log.",
    },
  ],
  password: "made-up-data",
}

afterEach(() => vi.unstubAllGlobals())

describe("DemoBanner", () => {
  it("is not there outside demo mode, where the API has no demo", async () => {
    answer({})
    const { container } = render(wrap(<DemoBanner />))
    await new Promise((resolve) => setTimeout(resolve, 20))
    expect(container).toBeEmptyDOMElement()
  })

  it("says the data is made up, and why a reset was refused", async () => {
    const waitMessage =
      "The demo was reset less than 10 minutes ago. The next reset is possible in 6 minutes."
    answer({
      "/api/demo": [200, info],
      "/api/demo/reset": [429, { message: waitMessage, problems: [] }],
    })
    render(wrap(<DemoBanner />))
    expect(await screen.findByText("Demo: made-up patients, made-up clinic.")).toBeVisible()
    await userEvent.click(screen.getByRole("button", { name: "Reset demo" }))
    expect(await screen.findByRole("alert")).toHaveTextContent(waitMessage)
  })
})

describe("DemoLogin", () => {
  it("offers each person with one click, and says where the patient's side is", () => {
    render(wrap(<DemoLogin people={info.people} fresh={false} />))
    expect(screen.getByRole("button", { name: "Enter as Carla Reyes" })).toBeVisible()
    expect(screen.getByRole("button", { name: "Enter as the administrator" })).toBeVisible()
    expect(screen.getByText(/the email the patient received/)).toBeVisible()
  })
})

describe("PatientEmail", () => {
  const email = {
    to: "ana.reyes@example.test",
    subject: "A message from Example Family Practice",
    body: "Hello Ana. To stop these messages, go here: http://127.0.0.1:3000/o/abc",
    sent_at: "2026-11-10T15:00:00Z",
    opt_out_url: "http://127.0.0.1:3000/o/abc",
  }

  it("shows the sent email, its opt-out link and a reply as the patient", async () => {
    answer({ "/api/demo": [200, info], "/api/demo/reminders/r1/email": [200, email] })
    render(wrap(<PatientEmail reminder="r1" sent />))
    expect(await screen.findByText(/Hello Ana/)).toBeVisible()
    expect(
      screen.getByRole("link", { name: "Open the opt-out link, as the patient" })
    ).toHaveAttribute("href", "http://127.0.0.1:3000/o/abc")
    expect(screen.getByLabelText("Reply as the patient")).toBeVisible()
  })

  it("is not there before the reminder is sent", async () => {
    answer({ "/api/demo": [200, info] })
    const { container } = render(wrap(<PatientEmail reminder="r1" sent={false} />))
    await new Promise((resolve) => setTimeout(resolve, 20))
    expect(container).toBeEmptyDOMElement()
  })
})
