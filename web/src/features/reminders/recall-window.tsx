import {
  BellOffIcon,
  CalendarCheckIcon,
  MailIcon,
  MessageSquareReplyIcon,
  PhoneIcon,
  SkipForwardIcon,
  Undo2Icon,
  type LucideIcon,
} from "lucide-react"
import type { CSSProperties } from "react"

import type { EntryView } from "@/api/generated/EntryView"
import { Skeleton } from "@/components/ui/skeleton"
import { formatDate, formatShortDate } from "@/lib/dates"
import { cn } from "@/lib/utils"
import {
  dateOfDay,
  recallWindow,
  type Mark,
  type MarkKind,
  type RecallWindow as Window,
} from "@/features/reminders/recall-window-model"

const markStyle: Record<MarkKind, { icon: LucideIcon; label: string; className: string }> = {
  sent: { icon: MailIcon, label: "Reminder sent", className: "bg-primary text-primary-foreground" },
  replied: {
    icon: MessageSquareReplyIcon,
    label: "Replied",
    className: "border-2 border-primary bg-card text-primary",
  },
  booked: {
    icon: CalendarCheckIcon,
    label: "Booked",
    className: "bg-success text-primary-foreground",
  },
  "opted-out": {
    icon: BellOffIcon,
    label: "Opted out",
    className: "bg-stopped text-primary-foreground",
  },
  skipped: {
    icon: SkipForwardIcon,
    label: "Reminder skipped",
    className: "border-2 border-stopped bg-card text-muted-foreground",
  },
  "not-emailed": {
    icon: PhoneIcon,
    label: "Asked not to be emailed",
    className: "border-2 border-stopped bg-card text-muted-foreground",
  },
  withdrawn: {
    icon: Undo2Icon,
    label: "Reminder withdrawn",
    className: "border-2 border-stopped bg-card text-muted-foreground",
  },
}

const stopWords = {
  replied: "the patient replied",
  booked: "the patient booked",
  "opted-out": "the patient opted out",
} as const

/** The signature of the reminder page: the follow-up's recall window drawn
 *  as a band across the weeks, from the day a rule chose the patient to the
 *  date to book by, with each send, reply, booking and opt-out marked on it.
 *  The sentence beneath says the same in words, and the timeline below lists
 *  every step. */
export function RecallWindow({
  timeline,
  dueBy,
}: {
  timeline: EntryView[] | undefined
  dueBy: string
}) {
  return (
    <section
      aria-labelledby="recall-window"
      className="flex flex-col gap-4 rounded-xl border bg-card px-4 pt-4 pb-3"
    >
      <h2 id="recall-window" className="text-base font-semibold">
        Recall window
      </h2>
      {timeline ? (
        <Band window={recallWindow(timeline, dueBy)} />
      ) : (
        <Skeleton className="h-24 w-full" />
      )}
    </section>
  )
}

function Band({ window }: { window: Window }) {
  const left = (day: number) => ((day - window.start) / window.days) * 100
  const middle = (day: number) => ((day - window.start + 0.5) / window.days) * 100
  const span = (from: number, to: number): CSSProperties => ({
    left: `${left(from)}%`,
    width: `${left(to + 1) - left(from)}%`,
  })
  const { chosen, due, stop, overdue } = window
  const lastDay = window.start + window.days - 1
  const dueAt = middle(due)
  // Every other week's label when the weeks get narrow.
  const labelEvery = window.weeks.length > 8 ? 2 : 1

  return (
    <figure className="m-0 flex flex-col gap-3">
      <div aria-hidden className="flex flex-col">
        {/* The date to book by, above its pin. */}
        <div className="relative h-5">
          <span
            className={cn(
              "absolute top-0 text-xs font-semibold whitespace-nowrap tabular-nums",
              overdue ? "text-destructive" : "text-due-foreground"
            )}
            style={
              dueAt > 70
                ? { right: `${100 - dueAt}%`, transform: "translateX(0.5rem)" }
                : { left: `${dueAt}%`, transform: "translateX(-0.5rem)" }
            }
          >
            Book by {formatShortDate(dateOfDay(due))}
          </span>
        </div>
        <div className="relative h-10">
          {window.weeks.map((monday) => (
            <span
              key={monday}
              className="absolute inset-y-0 w-px bg-border"
              style={{ left: `${left(monday)}%` }}
            />
          ))}
          <span className="absolute inset-x-0 top-1/2 h-px bg-border" />
          {chosen !== null && overdue ? (
            <>
              <Segment
                className="bg-destructive/15 ring-1 ring-destructive/40"
                style={span(due, chosen - 1)}
              />
              <Segment
                className="bg-due ring-1 ring-due-foreground/25"
                style={span(chosen, stop?.day ?? lastDay)}
              />
            </>
          ) : null}
          {chosen !== null && !overdue ? (
            <Segment
              className="bg-due ring-1 ring-due-foreground/25"
              style={span(chosen, Math.min(stop?.day ?? due, due))}
            />
          ) : null}
          {stop && stop.day < (overdue ? lastDay : due) ? (
            <Segment
              className="bg-stopped-soft ring-1 ring-stopped/40"
              style={span(stop.day + 1, overdue ? lastDay : due)}
            />
          ) : null}
          <span
            className={cn(
              "absolute inset-y-0 w-0.5 -translate-x-1/2 rounded-full",
              overdue ? "bg-destructive" : "bg-due-foreground"
            )}
            style={{ left: `${dueAt}%` }}
          />
          <Marks window={window} middle={middle} />
        </div>
        <div className="relative mt-1.5 h-4">
          {window.weeks.map((monday, index) =>
            index % labelEvery === 0 ? (
              <span
                key={monday}
                className="absolute top-0 pl-1 text-xs whitespace-nowrap text-muted-foreground tabular-nums"
                style={{ left: `${left(monday)}%` }}
              >
                {formatShortDate(dateOfDay(monday))}
              </span>
            ) : null
          )}
        </div>
      </div>
      <figcaption className="flex flex-col gap-2 border-t pt-3 text-sm">
        <p>{sentence(window)}</p>
        <Legend window={window} />
      </figcaption>
    </figure>
  )
}

function Segment({ className, style }: { className: string; style: CSSProperties }) {
  return (
    <span
      className={cn("absolute top-1/2 h-3 -translate-y-1/2 rounded-full", className)}
      style={style}
    />
  )
}

/** The marks, side by side where several fall on one day. */
function Marks({ window, middle }: { window: Window; middle: (day: number) => number }) {
  const byDay = new Map<number, Mark[]>()
  for (const mark of window.marks) byDay.set(mark.day, [...(byDay.get(mark.day) ?? []), mark])
  return [...byDay].flatMap(([day, marks]) =>
    marks.map((mark, index) => {
      const { icon: Icon, label, className } = markStyle[mark.kind]
      const offset = (index - (marks.length - 1) / 2) * 1.625
      return (
        <span
          key={`${mark.at}-${mark.kind}`}
          title={`${label}, ${formatDate(dateOfDay(day))}`}
          className={cn(
            "absolute top-1/2 grid size-6 place-items-center rounded-full shadow-[0_1px_2px_oklch(0.24_0.02_35/0.25)]",
            className
          )}
          style={{
            left: `${middle(day)}%`,
            transform: `translate(calc(-50% + ${offset}rem), -50%)`,
          }}
        >
          <Icon className="size-3.5" strokeWidth={2.25} />
        </span>
      )
    })
  )
}

/** A key to the marks on this window, and only those. */
function Legend({ window }: { window: Window }) {
  const kinds = [...new Set(window.marks.map((mark) => mark.kind))]
  return (
    <ul aria-hidden className="flex flex-wrap gap-x-4 gap-y-1.5 text-xs text-muted-foreground">
      <li className="flex items-center gap-1.5">
        <span className="h-2.5 w-5 rounded-full bg-due ring-1 ring-due-foreground/25" />
        Due
      </li>
      {window.overdue ? (
        <li className="flex items-center gap-1.5">
          <span className="h-2.5 w-5 rounded-full bg-destructive/15 ring-1 ring-destructive/40" />
          Past the date
        </li>
      ) : null}
      {window.stop ? (
        <li className="flex items-center gap-1.5">
          <span className="h-2.5 w-5 rounded-full bg-stopped-soft ring-1 ring-stopped/40" />
          Stopped
        </li>
      ) : null}
      {kinds.map((kind) => {
        const { icon: Icon, label, className } = markStyle[kind]
        return (
          <li key={kind} className="flex items-center gap-1.5">
            <span className={cn("grid size-4 place-items-center rounded-full", className)}>
              <Icon className="size-2.5" strokeWidth={2.5} />
            </span>
            {label}
          </li>
        )
      })}
    </ul>
  )
}

/** The window in words, for everyone, screen readers included. */
function sentence(window: Window) {
  const date = (day: number) => formatDate(dateOfDay(day))
  const parts: string[] = []
  if (window.chosen === null) parts.push(`To book by ${date(window.due)}.`)
  else if (window.overdue)
    parts.push(
      `Chosen on ${date(window.chosen)}, after the date to book by, ${date(window.due)}: as soon as they can.`
    )
  else parts.push(`Chosen on ${date(window.chosen)}, to book by ${date(window.due)}.`)
  const sent = window.marks.filter((mark) => mark.kind === "sent").length
  parts.push(
    sent === 0 ? "No reminder sent yet." : `${sent} ${sent === 1 ? "reminder" : "reminders"} sent.`
  )
  if (window.stop)
    parts.push(`Stopped on ${date(window.stop.day)}: ${stopWords[window.stop.kind]}.`)
  return parts.join(" ")
}
