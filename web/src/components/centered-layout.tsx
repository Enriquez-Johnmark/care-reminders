import type { ReactNode } from "react"

import { Logo } from "@/components/logo"
import { cn } from "@/lib/utils"

/** A centred column on the brick shell, under the logo: the login pages.
 *  The demo banner stays off them; it belongs to the pages after logging
 *  in. A `wide` column holds the demo's form and its accounts. */
export function CenteredLayout({
  children,
  width = "narrow",
}: {
  children: ReactNode
  width?: "narrow" | "wide"
}) {
  return (
    <div className="flex min-h-svh flex-col items-center justify-center gap-8 bg-shell px-4 py-10">
      <Logo className="text-lg" />
      <main className={cn("w-full", width === "wide" ? "max-w-[27rem]" : "max-w-sm")}>
        {children}
      </main>
    </div>
  )
}
