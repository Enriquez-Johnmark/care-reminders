import type { ReactNode } from "react"

import { Logo } from "@/components/logo"
import { DemoBanner } from "@/features/demo/demo-banner"

/** A centred column on the brick shell, under the logo: the login pages,
 *  under the demo banner in demo mode. */
export function CenteredLayout({ children }: { children: ReactNode }) {
  return (
    <div className="flex min-h-svh flex-col bg-shell">
      <DemoBanner />
      <div className="flex flex-1 flex-col items-center justify-center gap-8 p-4">
        <Logo className="text-lg" />
        <div className="w-full max-w-sm">{children}</div>
      </div>
    </div>
  )
}
