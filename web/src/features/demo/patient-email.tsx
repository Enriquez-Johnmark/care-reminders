import { CircleCheckIcon, ExternalLinkIcon } from "lucide-react"
import { useState } from "react"
import { Link } from "react-router"

import { SaveError } from "@/components/save-error"
import { Section } from "@/components/section"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { Spinner } from "@/components/ui/spinner"
import { Textarea } from "@/components/ui/textarea"
import { formatDateTime } from "@/lib/dates"
import { useDemo, usePatientEmail, useReplyAsPatient } from "@/features/demo/queries"

/** K3, K10: in demo mode, a sent reminder's email as the patient received
 *  it, which outside the demo only their inbox shows: its opt-out link, and
 *  a reply as the patient. Nothing outside demo mode. */
export function PatientEmail({ reminder, sent }: { reminder: string; sent: boolean }) {
  const demo = useDemo()
  const email = usePatientEmail(reminder, Boolean(demo.data) && sent)
  if (!demo.data || !sent) return null
  return (
    <Section
      title="What the patient received (demo only)"
      description="The emails go to a mail catcher, not to anyone, so the demo shows the patient's side here."
    >
      {email.isPending ? (
        <Skeleton className="h-40 w-full" />
      ) : email.isError ? (
        <SaveError error={email.error} />
      ) : (
        <>
          <div className="overflow-hidden rounded-xl border bg-card">
            <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 border-b bg-muted px-4 py-3 text-sm md:px-5">
              <dt className="text-muted-foreground">To</dt>
              <dd className="break-all">{email.data.to}</dd>
              <dt className="text-muted-foreground">Subject</dt>
              <dd>{email.data.subject}</dd>
              <dt className="text-muted-foreground">Sent</dt>
              <dd className="tabular-nums">{formatDateTime(email.data.sent_at)}</dd>
            </dl>
            <p className="max-w-[65ch] p-4 leading-relaxed break-words whitespace-pre-line md:p-5">
              {email.data.body}
            </p>
          </div>
          {email.data.opt_out_path ? (
            <a
              href={email.data.opt_out_path}
              className="inline-flex w-fit items-center gap-1.5 text-sm font-medium underline underline-offset-4 hover:text-primary"
            >
              <ExternalLinkIcon aria-hidden className="size-4" />
              Open the opt-out link, as the patient
            </a>
          ) : null}
          <Reply reminder={reminder} />
        </>
      )}
    </Section>
  )
}

/** The patient's reply, which stops the follow-up as a real one would. */
function Reply({ reminder }: { reminder: string }) {
  const [text, setText] = useState("")
  const reply = useReplyAsPatient(reminder)
  if (reply.isSuccess) {
    return (
      <Alert className="border-0 bg-success-soft *:[svg]:text-success">
        <CircleCheckIcon />
        <AlertTitle>The patient replied</AlertTitle>
        <AlertDescription>
          Their reply stopped this follow-up's reminders. It's on the{" "}
          <Link to="/replies" className="font-medium underline underline-offset-4">
            Replies
          </Link>{" "}
          page.
        </AlertDescription>
      </Alert>
    )
  }
  return (
    <form
      className="flex flex-col gap-2"
      onSubmit={(event) => {
        event.preventDefault()
        reply.mutate({ text })
      }}
    >
      <label htmlFor="patient-reply" className="text-sm font-medium">
        Reply as the patient
      </label>
      <Textarea
        id="patient-reply"
        rows={3}
        maxLength={2000}
        value={text}
        placeholder="Thanks, I'll call on Monday."
        onChange={(event) => setText(event.target.value)}
      />
      {reply.isError ? <SaveError error={reply.error} /> : null}
      <Button
        type="submit"
        variant="outline"
        className="w-fit"
        disabled={reply.isPending || text.trim() === ""}
      >
        {reply.isPending ? <Spinner data-icon="inline-start" /> : null}
        Send the reply
      </Button>
    </form>
  )
}
