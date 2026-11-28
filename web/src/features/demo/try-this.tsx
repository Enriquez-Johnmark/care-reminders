import { LightbulbIcon } from "lucide-react"

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { useDemo } from "@/features/demo/queries"

/** On the first page in demo mode: what to try first, for who is in.
 *  Nothing outside demo mode. */
export function TryThis({ role }: { role: string | undefined }) {
  const demo = useDemo()
  if (!demo.data || !role) return null
  return (
    <Alert className="border-0 bg-due-soft *:[svg]:text-due-foreground">
      <LightbulbIcon />
      <AlertTitle>Try this</AlertTitle>
      <AlertDescription>
        {role === "coordinator" ? (
          <p>
            Open a reminder that is ready to review. Read the draft beside the clinic's template and
            what the checks found, then approve it, or edit it and see a clinical word or a date
            blocked. Once it's sent, its page shows the email the patient received.
          </p>
        ) : (
          <p>
            Open Activity to see every step logged, from choosing who is due to each draft, check
            and approval. Only the care coordinator can approve: reset or log out, then enter as the
            coordinator to try it.
          </p>
        )}
        <p>
          Reminders go out 8 am to 6 pm on weekdays, clinic time; one approved outside those hours
          waits, and its page says when it will go.
        </p>
      </AlertDescription>
    </Alert>
  )
}
