# Intellect V2

A local, installable options trading workstation (macOS, Windows, Linux) with its own
autonomous execution engine. One customer per install. Intellect owns every trading
decision; brokers (IBKR, Tastytrade, Schwab, Tradier) are replaceable adapters.

This repository is in **Phase 1**: the written specification, UI wireframes, and a UI
prototype that runs on mock data only. There is no engine, no broker connection, and no
network call in Phase 1.

## Start here

| What | Where |
|---|---|
| Approved execution plan | [`docs/PLAN.md`](docs/PLAN.md) |
| Specification (for review) | [`docs/spec/00-index.md`](docs/spec/00-index.md) |
| Architecture decisions | [`docs/adr/`](docs/adr/) |
| UI design system and wireframes | [`docs/ui/`](docs/ui/) |
| UI prototype | [`ui/`](ui/) |

## Run the UI prototype

The prototype uses a private Node 22 runtime in `.tools/node` (not committed). Any Node 22
LTS on your PATH works too.

```bash
cd ui
export PATH="$PWD/../.tools/node/bin:$PATH"   # skip if Node 22 is already installed
npm ci
npm run demo        # opens http://localhost:5273
```

Login on the mock: any username, any password (mock only, nothing is stored).

Other commands (run inside `ui/`):

| Command | Does |
|---|---|
| `npm run test` | Unit tests (Vitest) |
| `npm run test:e2e` | Browser tests (Playwright) |
| `npm run typecheck` | TypeScript strict check |
| `npm run lint` | ESLint |

## Check the specification

```bash
node scripts/check-spec.mjs
```

It fails if a requirement ID is duplicated or undefined, if a placeholder word is left in
the spec, if a state transition or endpoint has no test ID, if a V1 lesson or gold item is
not mapped to a requirement and a test, or if a signal-to-fill latency claim does not name
its venue class.

## V1 isolation (non-negotiable)

V1 (`/Users/veera/Intellect-FinLab-Dev`) is a production system and stays untouched.

- Nothing in this repository writes to the V1 folder, and no git command runs there.
- No V1 database, `.encryption_key`, `intellect.env`, or any secret is copied here.
- V2 uses its own ports: UI dev server **5273**, future engine **8710**. V1 uses 5173 and 8000.
- V2 uses its own data directory and service labels (`com.intellect.v2.*`).
- In Phase 2, V2 uses a distinct IBKR clientId range and refuses to trade a broker account
  that V1 is actively trading unless the owner explicitly enables it.

See [`docs/spec/23-isolation.md`](docs/spec/23-isolation.md).
