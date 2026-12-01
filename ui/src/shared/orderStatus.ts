// An order is SENT until the venue acknowledges it, WORKING after, and FILLED only on evidence (REQ-UI-048).
type StatusTone = 'info' | 'good' | 'warn' | 'bad' | 'muted'
interface OrderStatus { readonly label: string; readonly tone: StatusTone; readonly detail: string }
export function orderStatus(state: string, filled: number, qty: number): OrderStatus {
  switch (state) {
    case 'CREATED': case 'SUBMITTING': return { label: 'SENT', tone: 'info', detail: 'Sent. The venue has not acknowledged it yet.' }
    case 'ACKED': return { label: 'WORKING', tone: 'good', detail: 'The venue has it and it is resting.' }
    case 'PARTIAL': return { label: `PARTIAL ${String(filled)}/${String(qty)}`, tone: 'good', detail: `${String(filled)} of ${String(qty)} contracts have filled.` }
    case 'REPLACE_PENDING': return { label: 'CHANGING', tone: 'warn', detail: 'A change is waiting for the venue.' }
    case 'CANCEL_PENDING': return { label: 'CANCELLING', tone: 'warn', detail: 'A cancel is waiting for the venue.' }
    case 'UNKNOWN': return { label: 'UNKNOWN', tone: 'bad', detail: 'The venue has not said what happened to this order.' }
    case 'FILLED': return { label: 'FILLED', tone: 'good', detail: 'The venue reported the execution.' }
    default: return { label: state.replace(/_/g, ' '), tone: 'muted', detail: '' }
  }
}
