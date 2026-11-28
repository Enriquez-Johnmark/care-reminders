import { cn } from "@/lib/utils"

type Tone = "default" | "success" | "warning" | "destructive" | "secondary"

// Marigold means due: a reminder ready to review is the due list's own state.
const dot: Record<Tone, string> = {
  default: "bg-due ring-1 ring-due-foreground/35",
  success: "bg-success",
  warning: "bg-warning",
  destructive: "bg-destructive",
  secondary: "bg-stopped",
}

/** A status in words with a small dot of its colour: the words carry the
 *  meaning, so the colour is never the only signal, and no colour is spent
 *  as a solid pill on every row. */
export function Status({ tone, children }: { tone: Tone; children: string }) {
  return (
    <span
      className={cn(
        "inline-flex items-center gap-2 text-sm whitespace-nowrap",
        tone === "destructive" ? "font-medium text-destructive" : "text-foreground"
      )}
    >
      <span aria-hidden className={cn("size-2.5 shrink-0 rounded-full", dot[tone])} />
      {children}
    </span>
  )
}
