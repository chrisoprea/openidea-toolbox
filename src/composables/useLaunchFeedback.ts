import { toast } from 'vue-sonner'
import { Events, useTauriEvent } from '@/lib/events'
import type { ProcessEvent } from '@/types/dto'

/** Reports asynchronous launch results: commands return immediately, the outcome arrives as an event. */
export function useLaunchFeedback() {
  useTauriEvent<ProcessEvent>(Events.processStarted, (e) => {
    if (e.ok) toast.success('Launched', { description: e.message ?? undefined })
    else toast.error('Launch failed', { description: e.message ?? undefined })
  })
}
