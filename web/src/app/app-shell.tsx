import { useMutation } from "@tanstack/react-query"
import { Navigate, NavLink, Outlet, useLocation } from "react-router"

import { api, ApiError } from "@/api/client"
import { useMe } from "@/app/queries"
import { Logo } from "@/components/logo"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { cn } from "@/lib/utils"
import { DemoBanner } from "@/features/demo/demo-banner"

type NavItem = { to: string; label: string }

const reminders: NavItem = { to: "/", label: "Reminders" }
const replies: NavItem = { to: "/replies", label: "Replies" }
const activity: NavItem = { to: "/activity", label: "Activity" }

/** The logged-in frame: the brick shell across the top (the product, then
 *  the clinic and who is logged in), with the places as tabs that open onto
 *  the white page below. */
export function AppShell() {
  const me = useMe()
  // Only an ended session means logging in again; anything else (a deploy, a
  // dropped connection) is retried while the person stays where they are.
  if (me.error instanceof ApiError && me.error.isNotLoggedIn)
    return <Navigate to="/login" replace />
  const items =
    me.data?.role === "administrator" ? [reminders, replies, activity] : [reminders, replies]
  return (
    <div className="flex min-h-svh flex-col">
      <DemoBanner />
      <header className="bg-shell text-shell-foreground">
        <div className="mx-auto flex w-full max-w-6xl flex-wrap items-center justify-between gap-x-6 gap-y-3 px-4 pt-4 md:px-8">
          <Logo />
          <Account
            clinicName={me.data?.clinic_name}
            who={me.data ? (me.data.name ?? me.data.email) : undefined}
          />
        </div>
        <nav aria-label="Places" className="mx-auto mt-3 w-full max-w-6xl px-2 md:px-6">
          <ul className="flex gap-1 overflow-x-auto">
            {items.map((item) => (
              <NavItemLink key={item.to} item={item} />
            ))}
          </ul>
        </nav>
      </header>
      <main className="mx-auto flex w-full max-w-6xl flex-1 flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
        <Outlet />
      </main>
    </div>
  )
}

function NavItemLink({ item }: { item: NavItem }) {
  const { pathname } = useLocation()
  // A reminder belongs to the queue it was opened from.
  const isActive =
    item.to === "/"
      ? pathname === "/" || pathname.startsWith("/reminders")
      : pathname.startsWith(item.to)
  return (
    <li>
      <NavLink
        to={item.to}
        aria-current={isActive ? "page" : undefined}
        className={cn(
          "block rounded-t-lg px-3 py-2.5 text-sm font-medium whitespace-nowrap transition-colors duration-150 outline-none focus-visible:ring-3 focus-visible:ring-due focus-visible:ring-inset",
          isActive
            ? "bg-background text-foreground"
            : "text-shell-muted hover:bg-shell-foreground/10 hover:text-shell-foreground"
        )}
      >
        {item.label}
      </NavLink>
    </li>
  )
}

function Account({ clinicName, who }: { clinicName?: string; who?: string }) {
  const logOut = useMutation({
    mutationFn: () => api("POST", "/api/logout"),
    onSettled: () => location.assign("/login"),
  })
  return (
    <div className="flex w-full items-center justify-between gap-4 sm:w-auto">
      <div className="flex flex-col gap-0.5 text-sm leading-tight sm:items-end">
        {clinicName ? (
          <span className="font-semibold">{clinicName}</span>
        ) : (
          <Skeleton className="h-4 w-32 bg-shell-foreground/15" />
        )}
        {who ? <span className="text-xs text-shell-muted">{who}</span> : null}
      </div>
      <Button
        variant="outline"
        size="sm"
        className="border-shell-foreground/30 bg-transparent text-shell-foreground hover:bg-shell-foreground/10 hover:text-shell-foreground focus-visible:border-due focus-visible:ring-due/60"
        onClick={() => logOut.mutate()}
        disabled={logOut.isPending}
      >
        Log out
      </Button>
    </div>
  )
}
