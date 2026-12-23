# ADR-0025 — The engine runs inside the desktop app

**Status:** Accepted — owner decision D-40, 2026-12-23 (change register row CR-03, option a).
**Supersedes:** ADR-0007 (Tauri shell beside an OS service), the HTTP and WebSocket transport of
19, the earlier REQ-SEC-002 and REQ-REL-004 wording.

## Context
The frozen design ran the engine as an OS service (launchd, systemd, Windows Service) with a local
HTTP API and one WebSocket, and Tauri as a thin window. Three service installers are the heaviest
part of a first milestone. A Windows service running as the system account cannot read the owner's
Credential Manager, and a headless Linux user unit may find the keyring locked, yet secrets must
live only in the OS keychain. The UI as built calls 54 V1-shaped `/api` paths and polls, which is a
third contract beside the specified `/v1` one and the Tauri events the final scope asks for.

## Decision
1. **One process.** The Tauri 2 app hosts the engine: `desktop` links the `runtime` crate as a
   library and starts it. There is no service and no installer step beyond the app itself.
2. **One contract, one transport.** Commands, queries and events are defined once in the `api`
   crate and generated to TypeScript (ADR-0005). `desktop` maps them to Tauri commands and events
   and holds no business logic (REQ-API-008, REQ-API-010).
3. **No network surface.** The engine opens no listening socket. There is no HTTP port, cookie or
   CSRF token. The bridge is limited by an allowlist to the app's own window and the operations
   of 19 (REQ-SEC-002).
4. **Window and quit.** Closing the window hides it; the engine keeps running. Quitting with a
   position or working order needs a confirmation that names what rests at the broker and what
   stops with the engine (REQ-REL-004). One instance per data directory (REQ-REL-016).
5. **Headless binary.** `runtime` also builds a command-line binary that serves the same contract
   for replay, backtest, projection rebuild, Doctor and CI smoke tests. It is not a trading
   service.
6. **Owner login stays** (REQ-SEC-001): it locks the app and backs re-authentication for Go Live,
   Resume and risk-limit changes.

## Consequences
- The engine cannot be reached from a browser. UI development runs inside the Tauri dev window;
  browser tests run on recorded contract fixtures (ADR-0028).
- When the app is not running, engine-side stops and shields do not run; protective sells already
  resting at the broker stay. This was equally true of a stopped service. REQ-REL-013 still makes
  the UI say which protection is engine-side.
- 19 becomes a list of operations (commands, queries, event topics), each with one owner and one
  contract test. Test ids keep their numbers.

## Alternative not taken
Option (b), the OS service with local HTTP and WebSocket, as frozen. It keeps browser access and
survives a UI crash, at the cost of three service installers and the keychain problem above.
