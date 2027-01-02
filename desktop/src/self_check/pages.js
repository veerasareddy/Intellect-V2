// The self-check's side of the page (25 §4). The web view runs this before the page's own scripts,
// in a self-check only, so that no error goes unheard. A browser test runs it as it stands on the
// replayed pages. Each question gives `null` until what it needs is there, and a press is made once.
(() => {
  const errors = []
  window.addEventListener('error', (event) => errors.push(String(event.message)))
  window.addEventListener('unhandledrejection', (event) => errors.push(String(event.reason)))

  // Where each button is and a part of its text.
  const BUTTONS = {
    create: ['button', 'Create Password'],
    written: ['button', 'I have written it down'],
    sign_in: ['button', 'Sign In'],
    dashboard: ['button', 'Go to the Dashboard'],
    config: ['nav[aria-label="Pages"] button', 'Config'],
    section: ['nav[aria-label="Settings sections"] button', 'Updates & Backups'],
    options: ['nav[aria-label="Pages"] button', 'Options'],
    manual: ['nav[aria-label="Pages"] button', 'Manual'],
  }
  const pressed = new Set()
  let password

  window.__selfCheck = {
    errors,
    // A password made for this run: 48 characters, drawn at random.
    draw: () => (password ??= Array.from(crypto.getRandomValues(new Uint8Array(24)), (b) => b.toString(16).padStart(2, '0')).join('')),
    // Types `text` into each of the `fields` password fields of the page, once they are there.
    fill(fields, text) {
      const inputs = [...document.querySelectorAll('input[type="password"]')]
      if (inputs.length !== fields) return null
      const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set
      for (const input of inputs) {
        set.call(input, text)
        input.dispatchEvent(new Event('input', { bubbles: true }))
      }
      return true
    },
    press(key) {
      if (pressed.has(key)) return true
      const [within, text] = BUTTONS[key]
      const button = [...document.querySelectorAll(within)].find((one) => !one.disabled && one.textContent.includes(text))
      if (!button) return null
      pressed.add(key)
      button.click()
      return true
    },
    // The pages that need a session are there.
    signedIn: () => (document.querySelector('nav[aria-label="Pages"]') ? true : null),
    // The heading of the page Config and, in its row, the value that the first step applied.
    configShown: () => ([...document.querySelectorAll('h1')].some((heading) => heading.textContent.includes('Configuration Console'))
      && document.querySelector('input[aria-label="Backups kept"]')?.value === '15' ? true : null),
    // No session is played and no broker is connected here, so the engine has no prices. Each page
    // says so only once the engine has answered it.
    // The heading of the page Options, without an expiry beside it, and the signal.
    optionsShown: () => ([...document.querySelectorAll('h1')].some((heading) => heading.textContent.includes('Options Intelligence')
      && heading.closest('header').textContent.includes('SPX · no expiry today'))
      && document.querySelector('section[aria-label="Today\'s signal"]') ? true : null),
    // The heading of the page Manual, and why it shows no option chain.
    manualShown: () => ([...document.querySelectorAll('h1')].some((heading) => heading.textContent.includes('Manual Orders'))
      && [...document.querySelectorAll('[role="status"]')].some((line) => line.textContent.includes('No SPX options that expire today are loaded, so there is no chain.')) ? true : null),
  }
})()
