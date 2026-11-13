// Phase 2: the live client talks to the Rust engine at http://127.0.0.1:8710 (REST commands)
// and ws://127.0.0.1:8710/v1/live. It is intentionally not implemented in Phase 1: the
// prototype makes no network requests (REQ-MOCK-001). Selecting VITE_DATA_SOURCE=live fails
// loudly instead of silently falling back to mock data.
export function createLiveClient(): never {
  throw new Error('VITE_DATA_SOURCE=live is not available in Phase 1. The Rust engine is built in Phase 2 (27-phase-2-slices).')
}
