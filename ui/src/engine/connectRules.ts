// What it takes to connect each broker, and how the mock broker answers (REQ-G-003, REQ-REL-005, REQ-SEC-003). Each broker needs only what it
// really needs, and nothing it can find out for itself. The answers here stand in for the brokers; the secrets entered are checked and
// then belong in the OS keychain, never in a file, the journal or a log.
export type BrokerKey = 'ibkr' | 'tastytrade' | 'tradier' | 'schwab'
export const BROKER_KEYS: readonly BrokerKey[] = ['ibkr', 'tastytrade', 'tradier', 'schwab']
export type Environment = 'paper' | 'live'
export interface FieldSpec { readonly key: string; readonly label: string; readonly kind: 'text' | 'secret' | 'choice'; readonly help: string; readonly placeholder?: string; readonly options?: readonly { readonly value: string; readonly label: string }[]; readonly required: boolean }
export interface BrokerSpec { readonly id: BrokerKey; readonly label: string; readonly tagline: string; readonly steps: readonly string[]; readonly fields: readonly FieldSpec[]; readonly signIn: boolean }
export const BROKER_SPECS: Readonly<Record<BrokerKey, BrokerSpec>> = {
  ibkr: {
    id: 'ibkr', label: 'Interactive Brokers', tagline: 'Runs through TWS or IB Gateway on this computer. No password is typed here.', signIn: false,
    steps: ['Open TWS or IB Gateway and sign in.', 'In its settings, turn on “Enable ActiveX and Socket Clients”.', 'Press Connect. Intellect finds it by itself.'],
    fields: [{ key: 'port', label: 'Where it runs', kind: 'choice', required: true, help: 'Leave this on Find it for me unless you changed TWS’s port.', options: [{ value: 'auto', label: 'Find it for me' }, { value: '7497', label: 'TWS · paper (7497)' }, { value: '7496', label: 'TWS · live (7496)' }, { value: '4002', label: 'Gateway · paper (4002)' }, { value: '4001', label: 'Gateway · live (4001)' }] }],
  },
  tastytrade: {
    id: 'tastytrade', label: 'Tastytrade', tagline: 'Sign in with your Tastytrade user name and password.', signIn: false,
    steps: ['Type the user name and password you use at tastytrade.com.', 'Press Connect. They are kept in your computer’s keychain, never in a file.'],
    fields: [{ key: 'username', label: 'User name', kind: 'text', required: true, help: 'The one you use to sign in at tastytrade.com.' }, { key: 'password', label: 'Password', kind: 'secret', required: true, help: 'Kept in your computer’s keychain.' }],
  },
  tradier: {
    id: 'tradier', label: 'Tradier', tagline: 'Paste the access token from your Tradier account.', signIn: false,
    steps: ['In Tradier, open Settings, then API Access, and copy your access token.', 'Paste it here and press Connect. It is kept in your computer’s keychain.'],
    fields: [{ key: 'token', label: 'Access token', kind: 'secret', required: true, help: 'From Tradier › Settings › API Access.' }],
  },
  schwab: {
    id: 'schwab', label: 'Charles Schwab', tagline: 'Sign in on Schwab’s own page. Intellect never sees your password.', signIn: true,
    steps: ['Press “Sign in with Schwab”. Your browser opens Schwab’s page.', 'Approve Intellect there. You come straight back.'],
    fields: [],
  },
}
export type ConnectResult =
  | { readonly ok: true; readonly account: string; readonly port: number | null }
  | { readonly ok: false; readonly code: string; readonly message: string; readonly field?: string }
const TWS_PORTS: Readonly<Record<string, Environment>> = { '7497': 'paper', '7496': 'live', '4002': 'paper', '4001': 'live' }
const fail = (code: string, message: string, field?: string): ConnectResult => ({ ok: false, code, message, ...(field === undefined ? {} : { field }) })
function connectIbkr(environment: Environment, fields: Readonly<Record<string, string>>): ConnectResult {
  const asked = fields.port ?? 'auto'
  const port = asked === 'auto' ? (environment === 'paper' ? '7497' : '7496') : asked
  const kind = TWS_PORTS[port]
  if (kind === undefined) return fail('NOT_REACHABLE', 'Could not find TWS or IB Gateway. Open it, sign in, and turn on “Enable ActiveX and Socket Clients”.', 'port')
  if (kind !== environment) return fail('PORT_MISMATCH', `Port ${port} is for a ${kind} account, but you chose ${environment}. Choose the matching account type, or Find it for me.`, 'port')
  return { ok: true, account: environment === 'paper' ? 'DU1234567' : 'U1234567', port: Number(port) }
}
function connectTastytrade(fields: Readonly<Record<string, string>>): ConnectResult {
  if ((fields.username ?? '').trim() === '') return fail('MISSING_FIELD', 'Type your Tastytrade user name.', 'username')
  return (fields.password ?? '').length < 6 || fields.password === 'wrong' ? fail('AUTH_FAILED', 'Tastytrade did not accept that user name and password.', 'password') : { ok: true, account: '5WT20481', port: null }
}
/** The mock broker's answer to a sign-in. It refuses an empty, too-short or obviously wrong secret, as a real broker would refuse a bad one. */
export function tryConnect(id: BrokerKey, environment: Environment, fields: Readonly<Record<string, string>>, authorized: boolean): ConnectResult {
  switch (id) {
    case 'ibkr': return connectIbkr(environment, fields)
    case 'tastytrade': return connectTastytrade(fields)
    case 'tradier': return (fields.token ?? '').trim().length < 10 ? fail('AUTH_FAILED', 'Tradier did not accept that token. Copy it again from Settings › API Access.', 'token') : { ok: true, account: '6YA12345', port: null }
    case 'schwab': return authorized ? { ok: true, account: 'SW9021', port: null } : fail('NOT_AUTHORIZED', 'Schwab has not approved Intellect yet. Press “Sign in with Schwab” and approve it there.')
  }
}
