import { cn } from "@/lib/utils"

/** The app's name beside a mark: a recall card with its book-by tick. It
 *  sits on the brick shell, so it is drawn in the shell's light colours. */
export function Logo({ className }: { className?: string }) {
  return (
    <span
      className={cn(
        "flex items-center gap-2.5 font-semibold tracking-tight text-shell-foreground",
        className
      )}
    >
      <svg viewBox="0 0 32 32" aria-hidden="true" className="size-7">
        <rect x="1" y="1" width="30" height="30" rx="8" fill="var(--shell-foreground)" />
        <rect x="1" y="1" width="30" height="9" rx="8" fill="var(--due)" />
        <rect x="1" y="6" width="30" height="4" fill="var(--due)" />
        <path
          d="M10.5 19.5l3.5 3.5 7.5-7.5"
          fill="none"
          strokeWidth="2.8"
          strokeLinecap="round"
          strokeLinejoin="round"
          stroke="var(--shell)"
        />
      </svg>
      Care Reminders
    </span>
  )
}
