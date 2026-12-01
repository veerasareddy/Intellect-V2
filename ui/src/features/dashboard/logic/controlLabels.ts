// Words for the Dry Run / Live controls. While the data is simulated nothing here may suggest a real
// order can be sent (REQ-UI-005): the same controls stay, so the workflow can be reviewed, but they
// say "simulated". With the engine (`simulated = false`) the labels are the real ones.
export interface ControlLabels {
  readonly liveBadge: string
  readonly goLive: string
  readonly goLiveTitle: string
  readonly liveBanner: string
  readonly step1: { title: string; message: string; confirm: string }
  readonly step2: { title: string; message: string; confirm: string }
}

export function controlLabels(simulated: boolean): ControlLabels {
  if (simulated) {
    return {
      liveBadge: '🔴 SIMULATED LIVE — NO REAL ORDERS',
      goLive: 'Simulate Live Mode',
      goLiveTitle: 'Simulate live mode — no real orders are placed',
      liveBanner: 'SIMULATED LIVE MODE — NO REAL ORDERS',
      step1: { title: 'Simulate LIVE mode?', message: 'This is simulated data. No real orders will be placed.', confirm: 'Continue' },
      step2: { title: 'Confirm again', message: 'You are about to simulate live order execution.\n\nNo real order is sent.', confirm: 'Simulate live orders' },
    }
  }
  return {
    liveBadge: '🔴 LIVE — REAL ORDERS',
    goLive: 'Go Live',
    goLiveTitle: 'Disable dry run — real orders will execute',
    liveBanner: 'LIVE MODE — REAL ORDERS ACTIVE',
    step1: { title: 'Switch to LIVE mode?', message: 'Real orders will be placed with real money.', confirm: 'Continue' },
    step2: { title: 'Confirm again', message: 'You are about to enable REAL order execution.\n\nAre you absolutely sure?', confirm: 'Enable real orders' },
  }
}
