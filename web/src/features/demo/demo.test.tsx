import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import type { ReactNode } from "react"
import { MemoryRouter } from "react-router"
import { afterEach, describe, expect, it, vi } from "vitest"

import type { DemoInfo } from "@/api/generated/DemoInfo"

import { LoginPage } from "@/features/login/login-page"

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
  const fieldValues = () => [
    (screen.getByLabelText("Email") as HTMLInputElement).value,
    (screen.getByLabelText("Password") as HTMLInputElement).value,
  ]
  const carla = "Use Carla Reyes's account (care coordinator)"
  const admin = "Use the administrator's account"

  it("k2 lists each demo account with its role, email and the password, and fills the form with one", async () => {
    answer({})
    render(wrap(<DemoLogin info={info} fresh={false} />))
    expect(fieldValues()).toEqual(["", ""])
    const coordinator = screen.getByRole("button", { name: carla })
    expect(coordinator).toHaveTextContent("Care coordinator")
    expect(coordinator).toHaveTextContent("carla.reyes@demo.example.test")
    expect(coordinator).toHaveTextContent("made-up-data")
    expect(coordinator).toHaveAccessibleDescription(
      "carla.reyes@demo.example.test Password made-up-data"
    )
    expect(screen.getByRole("button", { name: admin })).toHaveTextContent("admin@demo.example.test")
    expect(screen.getByText("Made-up clinic")).toBeVisible()

    await userEvent.click(screen.getByRole("button", { name: admin }))
    expect(fieldValues()).toEqual(["admin@demo.example.test", "made-up-data"])
    expect(screen.getByRole("button", { name: admin })).toHaveTextContent("Filled in")
    expect(
      screen.getByText("The administrator's email and password are filled in.")
    ).toBeInTheDocument()
    // Ready to log in, but not logged in: that is the visitor's own step.
    expect(screen.getByRole("button", { name: "Log in" })).toHaveFocus()
    expect(fetch).not.toHaveBeenCalled()
  })

  it("k2 logs in with the pair in the form", async () => {
    answer({ "/api/demo/login": [200, {}] })
    vi.stubGlobal("location", { ...location, assign: vi.fn() })
    render(wrap(<DemoLogin info={info} fresh={false} />))
    await userEvent.click(screen.getByRole("button", { name: carla }))
    await userEvent.click(screen.getByRole("button", { name: "Log in" }))
    await vi.waitFor(() => expect(location.assign).toHaveBeenCalledWith("/"))
    const [path, init] = vi.mocked(fetch).mock.calls[0] as [string, RequestInit]
    expect(path).toBe("/api/demo/login")
    expect(JSON.parse(init.body as string)).toEqual({
      email: "carla.reyes@demo.example.test",
      password: "made-up-data",
    })
  })

  it("k11 says when the email and password don't match a demo account", async () => {
    const refused = "That email and password don't match a demo account."
    answer({ "/api/demo/login": [401, { message: refused, problems: [] }] })
    render(wrap(<DemoLogin info={info} fresh={false} />))
    await userEvent.type(screen.getByLabelText("Email"), "carla.reyes@demo.example.test")
    await userEvent.type(screen.getByLabelText("Password"), "guess")
    await userEvent.click(screen.getByRole("button", { name: "Log in" }))
    expect(await screen.findByRole("alert")).toHaveTextContent(refused)
  })

  it("asks for both fields before asking the API", async () => {
    answer({})
    render(wrap(<DemoLogin info={info} fresh={false} />))
    await userEvent.click(screen.getByRole("button", { name: "Log in" }))
    expect(await screen.findByText("Enter the demo account's email.")).toBeVisible()
    expect(screen.getByText("Enter the password.")).toBeVisible()
    expect(fetch).not.toHaveBeenCalled()
  })

  it("says the patient needs no login, and where their side is", () => {
    answer({})
    render(wrap(<DemoLogin info={info} fresh={false} />))
    expect(screen.getByText(/The patient needs no login/)).toBeVisible()
    expect(screen.getByText(/the email the patient received/)).toBeVisible()
  })
})

describe("LoginPage in demo mode", () => {
  it("leaves the demo banner to the pages after logging in", async () => {
    answer({ "/api/demo": [200, info] })
    render(wrap(<LoginPage />))
    expect(await screen.findByRole("heading", { name: "Log in" })).toBeVisible()
    expect(screen.queryByText("Demo: made-up patients, made-up clinic.")).toBeNull()
    expect(screen.queryByRole("button", { name: "Reset demo" })).toBeNull()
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
