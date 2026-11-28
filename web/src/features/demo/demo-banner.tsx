import { RotateCcwIcon } from "lucide-react"

import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { useDemo, useResetDemo } from "@/features/demo/queries"

/** Across the top of every page in demo mode: the data is made up, and
 *  anyone may start the demo afresh. Nothing outside demo mode. */
export function DemoBanner() {
  const demo = useDemo()
  if (!demo.data) return null
  return <Banner />
}

function Banner() {
  const reset = useResetDemo()
  return (
    <div role="region" aria-label="Demo" className="border-b bg-muted text-sm text-foreground">
      <div className="mx-auto flex w-full max-w-6xl flex-wrap items-center justify-between gap-x-4 gap-y-1 px-4 py-1.5 md:px-8">
        <p className="font-semibold">Demo: made-up patients, made-up clinic.</p>
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
          {reset.isError ? (
            <p role="alert" className="text-sm text-muted-foreground">
              {reset.error.message}
            </p>
          ) : null}
          <Button
            variant="link"
            size="sm"
            className="h-auto px-0"
            onClick={() => reset.mutate()}
            disabled={reset.isPending}
          >
            {reset.isPending ? <Spinner /> : <RotateCcwIcon aria-hidden />}
            Reset demo
          </Button>
        </div>
      </div>
    </div>
  )
}
