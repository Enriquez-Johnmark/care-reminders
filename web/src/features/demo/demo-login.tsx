import { CircleCheckIcon } from "lucide-react"

import type { DemoPersonView } from "@/api/generated/DemoPersonView"
import { SaveError } from "@/components/save-error"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Spinner } from "@/components/ui/spinner"
import { useEnterDemo } from "@/features/demo/queries"

/** K2: the login page in demo mode: the demo's people, each entered with
 *  one click and no email, and where the patient's side is. */
export function DemoLogin({ people, fresh }: { people: DemoPersonView[]; fresh: boolean }) {
  const enter = useEnterDemo()
  return (
    <Card className="shadow-[0_18px_40px_-20px_oklch(0.15_0.05_30/0.7)] ring-0 [--card-spacing:--spacing(6)]">
      <CardHeader>
        <CardTitle className="text-xl font-bold tracking-tight">Try the demo</CardTitle>
        <CardDescription>
          A made-up clinic with made-up patients. Enter as either person; no email needed.
        </CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-5">
        {fresh ? (
          <Alert>
            <CircleCheckIcon />
            <AlertTitle>A fresh demo is ready</AlertTitle>
            <AlertDescription>Its first reminders are being drafted now.</AlertDescription>
          </Alert>
        ) : null}
        <ul className="flex flex-col divide-y">
          {people.map((person) => (
            <li key={person.person} className="flex flex-col gap-2 py-3 first:pt-0">
              <span className="font-semibold">{person.name ?? "The administrator"}</span>
              <span className="text-sm text-muted-foreground">{person.does}</span>
              <Button
                className="w-fit"
                onClick={() => enter.mutate(person.person)}
                disabled={enter.isPending}
              >
                {enter.isPending && enter.variables === person.person ? (
                  <Spinner data-icon="inline-start" />
                ) : null}
                Enter as {person.person === "coordinator" ? person.name : "the administrator"}
              </Button>
            </li>
          ))}
          <li className="flex flex-col gap-1 py-3 pb-0">
            <span className="font-semibold">The patient</span>
            <span className="text-sm text-muted-foreground">
              No login: patients get an email. Once a reminder is approved and sent, its page shows
              the email the patient received, its opt-out link and a way to reply as the patient.
            </span>
          </li>
        </ul>
        {enter.isError ? <SaveError error={enter.error} /> : null}
      </CardContent>
    </Card>
  )
}
