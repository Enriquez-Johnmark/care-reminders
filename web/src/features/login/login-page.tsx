import { zodResolver } from "@hookform/resolvers/zod"
import { useMutation } from "@tanstack/react-query"
import { MailCheckIcon } from "lucide-react"
import { useForm } from "react-hook-form"
import { z } from "zod"

import { api } from "@/api/client"
import type { LoginRequest } from "@/api/generated/LoginRequest"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Field, FieldError, FieldGroup, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Skeleton } from "@/components/ui/skeleton"
import { Spinner } from "@/components/ui/spinner"
import { CenteredLayout } from "@/components/centered-layout"
import { DemoLogin } from "@/features/demo/demo-login"
import { useDemo } from "@/features/demo/queries"

const schema = z.object({
  email: z.email("Enter your email address."),
})

/** The login page: in demo mode the demo's one-click logins (K2),
 *  otherwise an emailed link. */
export function LoginPage() {
  const demo = useDemo()
  if (demo.isPending) {
    return (
      <CenteredLayout>
        <Skeleton className="h-72 w-full" />
      </CenteredLayout>
    )
  }
  if (demo.data) {
    return (
      <CenteredLayout>
        <DemoLogin
          people={demo.data.people}
          fresh={new URLSearchParams(location.search).has("fresh")}
        />
      </CenteredLayout>
    )
  }
  return <EmailLogin />
}

/** H1: asking for a login link. The answer is the same whether or not
 *  the address has an account. */
function EmailLogin() {
  const form = useForm<LoginRequest>({
    resolver: zodResolver(schema),
    defaultValues: { email: "" },
  })
  const request = useMutation({
    mutationFn: (values: LoginRequest) => api("POST", "/api/login", values),
  })

  return (
    <CenteredLayout>
      <Card className="shadow-[0_18px_40px_-20px_oklch(0.15_0.05_30/0.7)] ring-0 [--card-spacing:--spacing(6)]">
        <CardHeader>
          <CardTitle className="text-xl font-bold tracking-tight">Log in</CardTitle>
          <CardDescription>
            We'll email you a link. There's no password to remember.
          </CardDescription>
        </CardHeader>
        <CardContent>
          {request.isSuccess ? (
            <Alert>
              <MailCheckIcon />
              <AlertTitle>Check your email</AlertTitle>
              <AlertDescription>
                If {form.getValues("email")} has an account here, a login link is on its way. It
                works once, for 15 minutes.
              </AlertDescription>
            </Alert>
          ) : (
            <form onSubmit={form.handleSubmit((values) => request.mutate(values))} noValidate>
              <FieldGroup>
                <Field data-invalid={form.formState.errors.email ? true : undefined}>
                  <FieldLabel htmlFor="email">Your email</FieldLabel>
                  <Input
                    id="email"
                    type="email"
                    autoComplete="email"
                    autoFocus
                    aria-invalid={form.formState.errors.email ? true : undefined}
                    {...form.register("email")}
                  />
                  <FieldError errors={[form.formState.errors.email]} />
                </Field>
                {request.isError ? (
                  <Alert variant="destructive">
                    <AlertDescription>{request.error.message}</AlertDescription>
                  </Alert>
                ) : null}
                <Button type="submit" disabled={request.isPending}>
                  {request.isPending ? <Spinner data-icon="inline-start" /> : null}
                  Email me a login link
                </Button>
              </FieldGroup>
            </form>
          )}
        </CardContent>
      </Card>
    </CenteredLayout>
  )
}
