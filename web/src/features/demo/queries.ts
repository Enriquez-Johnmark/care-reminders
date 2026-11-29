import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { api, ApiError } from "@/api/client"
import type { DemoInfo } from "@/api/generated/DemoInfo"
import type { DemoLoginRequest } from "@/api/generated/DemoLoginRequest"
import type { PatientEmail } from "@/api/generated/PatientEmail"
import type { ReplyRequest } from "@/api/generated/ReplyRequest"
import { demoKeys, reminderKeys, replyKeys } from "@/app/query-keys"

/** The public demo's accounts, or null outside demo mode, where the API has
 *  no demo addresses at all (404). */
export function useDemo() {
  return useQuery({
    queryKey: demoKeys.info(),
    queryFn: async () => {
      try {
        return await api<DemoInfo>("GET", "/api/demo")
      } catch (error) {
        if (error instanceof ApiError && error.status === 404) return null
        throw error
      }
    },
    staleTime: Infinity,
  })
}

/** Logs in to the demo with a demo account's email and the demo password,
 *  then opens the app afresh as them. The API refuses any other pair. */
export function useDemoLogin() {
  return useMutation({
    mutationFn: (account: DemoLoginRequest) => api("POST", "/api/demo/login", account),
    onSuccess: () => location.assign("/"),
  })
}

/** A fresh demo for everyone; the visitor then chooses who to log in as.
 *  The API refuses within the cooldown, saying when the next is possible. */
export function useResetDemo() {
  return useMutation({
    mutationFn: () => api("POST", "/api/demo/reset"),
    onSuccess: () => location.assign("/login?fresh"),
  })
}

/** A sent reminder's email as the patient received it, which outside the
 *  demo only the patient's inbox shows. */
export function usePatientEmail(reminder: string, enabled: boolean) {
  return useQuery({
    queryKey: demoKeys.email(reminder),
    queryFn: () => api<PatientEmail>("GET", `/api/demo/reminders/${reminder}/email`),
    enabled,
  })
}

/** The patient's reply to a sent reminder, taken in as a real reply would
 *  be: it stops the follow-up and appears on Replies. */
export function useReplyAsPatient(reminder: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (body: ReplyRequest) => api("POST", `/api/demo/reminders/${reminder}/reply`, body),
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: reminderKeys.all() }),
        queryClient.invalidateQueries({ queryKey: replyKeys.list() }),
      ]),
  })
}
