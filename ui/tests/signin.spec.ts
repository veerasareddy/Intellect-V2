// The sign-in of the app on the engine, on the engine's own recordings (`tests/fixtures`), and a few
// states that no recording can hold, which are written here as TEST MESSAGES.
import { expect, type Page } from '@playwright/test'
import { CONTRACT_VERSION } from '../src/contract/version'
import { test } from './replay/engine'
import { withPages } from './replay/withPages'

const PASSWORD = 'a password of this test'
const password = (page: Page) => page.getByLabel('Password', { exact: true })
const newPassword = (page: Page) => page.getByLabel('New password', { exact: true })
const again = (page: Page) => page.getByLabel('Type it again', { exact: true })
const pages = (page: Page) => page.getByRole('navigation', { name: 'Pages' })
const signIn = async (page: Page) => {
  await password(page).fill(PASSWORD)
  await page.getByRole('button', { name: 'Sign In' }).click()
}
const openBackups = async (page: Page) => {
  await expect(pages(page)).toBeVisible() // the welcome ends on the Dashboard; only then go on
  await page.goto('/#config')
  await page.getByRole('navigation', { name: 'Settings sections' }).getByRole('button', { name: /^Updates & Backups/ }).click()
}
const backups = (page: Page) => page.getByLabel('Backups kept', { exact: true })
/** Every word the page holds, in the page itself, its address and what the browser keeps. */
const everything = (page: Page) => page.evaluate(() => [document.body.innerText, window.location.href,
  JSON.stringify(window.localStorage), JSON.stringify(window.sessionStorage),
  [...document.querySelectorAll('input')].map((input) => input.value).join()].join('\n'))

test('first start: the rule is said first, a short password is refused in the engine’s words, the code is shown once', async ({ page, engine }) => {
  const logged: string[] = []
  page.on('console', (message) => logged.push(message.text()))
  await engine.play('sign-in-first')
  await page.goto('/')
  await expect(page.getByText('Choose a password for Intellect, type it twice, then press Create Password.')).toBeVisible()
  await expect(page.getByText('A password has 12 to 128 characters. Any characters will do.')).toBeVisible()
  await expect(newPassword(page)).toBeFocused()
  await expect(page.getByRole('radio')).toHaveCount(0)
  await expect(page.getByText(/TWS|DXFeed|Tradier|Username/)).toHaveCount(0)
  const create = page.getByRole('button', { name: 'Create Password' })
  await expect(create).toBeDisabled()
  await newPassword(page).fill('short')
  await expect(create).toBeDisabled()
  await again(page).fill('short')
  await create.click()
  await expect(page.getByRole('alert')).toHaveText('The new password was not accepted: it has fewer than 12 characters. Enter it again')
  await expect(newPassword(page)).toHaveValue('')
  await expect(again(page)).toHaveValue('')

  await newPassword(page).fill(PASSWORD)
  await again(page).fill(PASSWORD)
  await create.click()
  const code = page.getByRole('status', { name: 'Recovery code' })
  await expect(code).toHaveText('not -stor-ed') // the recording holds no code; the page groups what it got
  await expect(page.getByText('If you forget your password, this code is the one way back.')).toBeVisible()
  await expect(pages(page)).toHaveCount(0)
  expect(await everything(page)).not.toContain(PASSWORD)
  await page.getByRole('button', { name: 'I have written it down' }).click()
  await page.getByRole('button', { name: 'Go to the Dashboard' }).click() // the set-up list comes first (25 §2)
  await expect(pages(page)).toBeVisible()
  await expect(code).toHaveCount(0)
  const left = await everything(page)
  for (const secret of [PASSWORD, 'not -stor-ed', 'not stored']) expect(left + logged.join()).not.toContain(secret)
})

test('a wrong password is said in the engine’s words, and the wait is counted down from what the engine says', async ({ page, engine }) => {
  await page.clock.install({ time: new Date('2031-05-05T12:00:00Z') })
  await engine.play('sign-in-wrong-and-wait')
  await page.goto('/')
  await page.clock.runFor(500)
  await expect(page.getByText('Type your password, then press Sign In.')).toBeVisible()
  const refused = page.getByRole('alert')
  for (let entry = 1; entry <= 5; entry += 1) {
    await signIn(page)
    await expect(refused).toContainText('That entry is not right.')
    await expect(password(page)).toHaveValue('')
  }
  await signIn(page)
  await expect(refused).toHaveText('Too many wrong entries. Try again in 30 seconds')
  const button = page.getByRole('button', { name: /Try again in/ })
  await expect(button).toHaveText('Try again in 30 s')
  await password(page).fill(PASSWORD)
  await expect(button).toBeDisabled()
  await expect(refused).toBeVisible() // typing does not put away a wait that still runs
  await page.clock.runFor(1000)
  await expect(button).toHaveText('Try again in 29 s')
  // The computer's clock set back a day changes nothing.
  await page.clock.setSystemTime(new Date('2031-05-04T12:00:00Z'))
  for (let second = 0; second < 29; second += 1) await page.clock.runFor(1000)
  await expect(refused).toHaveCount(0)
  await page.getByRole('button', { name: 'Sign In' }).click()
  await page.clock.runFor(1000)
  await expect(pages(page)).toBeVisible()
})

test('after a sign-out the next sign-in subscribes anew, and a change of a setting still arrives', async ({ page, engine }) => {
  const replay = await engine.play('sign-in-and-out')
  // The replay keeps a channel open after the sign-out, so it is the call that is counted.
  let subscriptions = 0
  let ended = 0
  const call = replay.call.bind(replay)
  replay.call = (command, request) => {
    const { op, topics } = request as { op?: string; topics?: string[] }
    // The banner's own topic is followed all the time the pages are open; Config's is counted here.
    if (op === 'subscribe' && topics?.includes('config') === true) subscriptions += 1
    if (op === 'unsubscribe' && topics?.includes('config') === true) ended += 1
    return call(command, request)
  }
  await page.goto('/')
  await signIn(page)
  await openBackups(page)
  await expect(backups(page)).toHaveValue('14')
  await page.goto('/#dashboard')
  await page.getByRole('button', { name: 'Sign out' }).click()
  await expect(page.getByText('Type your password, then press Sign In.')).toBeVisible()
  await expect(pages(page)).toHaveCount(0)
  await expect(page.getByText('The app is locked.')).toHaveCount(0)
  await signIn(page)
  await openBackups(page)
  await backups(page).fill('15')
  await page.getByRole('button', { name: /^Review & save/ }).click()
  await page.getByRole('dialog', { name: 'Review & save' }).getByRole('button', { name: 'Save and apply' }).click()
  await expect(page.getByRole('region', { name: 'Applied changes' })).toContainText('Saved as version 2')
  await expect(backups(page)).toHaveValue('15')
  expect(subscriptions).toBe(2)
  expect(ended).toBe(1)
})

test('a call that finds the session over brings the sign-in card, with the engine’s words', async ({ page, engine }) => {
  await engine.play('sign-in-session-over')
  await page.goto('/')
  await signIn(page)
  await openBackups(page)
  await backups(page).fill('15')
  await page.getByRole('button', { name: /^Review & save/ }).click()
  await expect(page.getByText('The app is locked. Sign in to go on')).toBeVisible()
  await expect(pages(page)).toHaveCount(0)
  await expect(page.getByText(/[Ss]top|[Ee]xit|[Ww]atch/)).toHaveCount(0) // nothing that sounds like a promise about stops
})

// What no recording can hold.
const version = { line: { op: 'system.version', request: {} }, answer: { build_version: '2.0.0', build_commit: 'c', contract_version: CONTRACT_VERSION }, events: [] }
const status = (answer: unknown) => ({ line: { op: 'system.status', request: {} }, answer, events: [] })
const ready = (state: string, earlier = false) => status({ data_state: 'READY', owner: { state, earlier_install: earlier, setup_due: false } })
const login = (answer: unknown) => ({ line: { op: 'session.login', request: { command_id: 'x', idempotency_key: 'x', body: { password: 'x' } } }, answer, events: [] })

test('the version of the engine stands in the corner', async ({ page, engine }) => {
  await engine.play({ exchanges: [version, ready('PRESENT')] })
  await page.goto('/')
  await expect(page.getByText('v2.0.0')).toBeVisible()
  await expect(page.getByText('mock engine')).toHaveCount(0)
})

test('a computer that had an owner before is told so, and is asked nothing', async ({ page, engine }) => {
  await engine.play({ exchanges: [version, ready('NONE', true)] })
  await page.goto('/')
  await expect(page.getByText('Intellect was set up on this computer before. If your records are missing, quit and put the data folder back. If you moved it away on purpose, go on.')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Create Password' })).toBeVisible()
})

test('a stored sign-in that is gone is said, and the engine’s words say what to do', async ({ page, engine }) => {
  const words = 'The sign-in of this install is no longer stored on this computer'
  await engine.play({ exchanges: [version, ready('SECRET_MISSING'), login({ reason_code: 'OWNER_SECRET_MISSING', message: words, evidence: {} }), ready('SECRET_MISSING')] })
  await page.goto('/')
  await expect(page.getByText('Intellect cannot find its stored sign-in on this computer.')).toBeVisible()
  await signIn(page)
  await expect(page.getByRole('alert')).toHaveText(words)
})

test('a sign-in that gets no answer says what to do and empties the field', async ({ page, engine }) => {
  await engine.play({ exchanges: [version, ready('PRESENT'), login({ unexpected: true }), ready('PRESENT')] })
  await page.goto('/')
  await signIn(page)
  await expect(page.getByRole('alert')).toHaveText('Intellect did not answer. Try again. If this stays, quit Intellect and open it again.')
  await expect(password(page)).toHaveValue('')
})

const envelope = (body: unknown) => ({ command_id: 'x', idempotency_key: 'x', body })
const create = { line: { op: 'owner.create', request: envelope({ password: 'x', password_again: 'x' }) }, answer: { command_id: 'x', recovery_code: 'ABCDEFGHIJ' }, events: [] }
const confirm = (answer: unknown) => ({ line: { op: 'owner.confirm_recovery_code', request: envelope({ recovery_code: 'x' }) }, answer, events: [] })
const logout = (answer: unknown) => ({ line: { op: 'session.logout', request: envelope({}) }, answer, events: [] })
const firstStart = async (page: Page) => {
  await newPassword(page).fill(PASSWORD)
  await again(page).fill(PASSWORD)
  await page.getByRole('button', { name: 'Create Password' }).click()
  await expect(page.getByRole('status', { name: 'Recovery code' })).toHaveText('ABCD-EFGH-IJ')
}
/** Which commands the page sent, in order. */
const listen = (replay: { call: (command: string, request: unknown) => unknown }) => {
  const sent: { command: string; request: unknown }[] = []
  const call = replay.call.bind(replay)
  replay.call = (command, request) => { sent.push({ command, request }); return call(command, request) }
  return sent
}

test('Later closes the code and confirms nothing', async ({ page, engine }) => {
  const sent = listen(await engine.play({ exchanges: withPages([version, ready('NONE'), create, ready('PRESENT')]) }))
  await page.goto('/')
  await firstStart(page)
  await page.getByRole('button', { name: 'Later (you get a new code at the next sign-in)' }).click()
  await expect(pages(page)).toBeVisible()
  expect(sent.map((one) => one.command)).not.toContain('owner_confirm_recovery_code')
})

test('the code that was offered is sent back once, however often the button is pressed, and a refusal keeps it on the screen', async ({ page, engine }) => {
  const words = 'Intellect could not read a part of this request'
  const sent = listen(await engine.play({ exchanges: withPages([version, ready('NONE'), create, ready('PRESENT'), confirm({ reason_code: 'INVALID_SHAPE', message: words, evidence: {} }), ready('PRESENT'), confirm({ command_id: 'x' }), ready('PRESENT')]) }))
  await page.goto('/')
  await firstStart(page)
  await page.evaluate(() => {
    const button = [...document.querySelectorAll('button')].find((one) => one.textContent === 'I have written it down')
    button?.click()
    button?.click()
  })
  await expect(page.getByRole('alert')).toHaveText(words)
  await expect(page.getByText('Write this code on paper, then press the button.')).toBeVisible()
  await expect(page.getByRole('status', { name: 'Recovery code' })).toHaveText('ABCD-EFGH-IJ')
  const confirms = () => sent.filter((one) => one.command === 'owner_confirm_recovery_code')
  expect(confirms()).toHaveLength(1)
  expect(confirms()[0]?.request).toMatchObject({ body: { recovery_code: 'ABCDEFGHIJ' } })
  await expect(page.getByRole('button', { name: /^Later/ })).toBeEnabled()
  await page.getByRole('button', { name: 'I have written it down' }).click()
  await expect(pages(page)).toBeVisible()
  expect(confirms()).toHaveLength(2)
  expect(actionOf(confirms()[1])).not.toBe(actionOf(confirms()[0])) // after a refusal, a new action
})

test('a session that ended while the code was shown takes the code off the screen', async ({ page, engine }) => {
  const locked = { reason_code: 'NOT_LOGGED_IN', message: 'The app is locked. Sign in to go on', evidence: {} }
  await engine.play({ exchanges: [version, ready('NONE'), create, ready('PRESENT'), confirm(locked), ready('PRESENT'), version] })
  await page.goto('/')
  await firstStart(page)
  await page.getByRole('button', { name: 'I have written it down' }).click()
  await expect(page.getByRole('alert')).toHaveText(locked.message)
  await expect(page.getByRole('status', { name: 'Recovery code' })).toHaveCount(0)
  await expect(password(page)).toHaveValue('')
})

const LOCKED = { reason_code: 'NOT_LOGGED_IN', message: 'The app is locked. Sign in to go on', evidence: {} }
const UNCONFIRMED = 'Intellect’s engine has not confirmed the sign-out. This page keeps asking. If this stays, quit Intellect to make sure it is locked.'
/** The id and key of a command that was sent: equal for one action, sent once or again. */
const actionOf = (one: { request: unknown } | undefined) => {
  const { command_id, idempotency_key } = one?.request as { command_id: string; idempotency_key: string }
  return `${command_id} ${idempotency_key}`
}
/** A promise that the test ends when it chooses. */
const gate = () => {
  let open: () => void = () => undefined
  const closed = new Promise<void>((done) => { open = done })
  return { closed, open }
}

test('at the press of Sign out the pages go, before the engine has answered, and no password is asked', async ({ page, engine }) => {
  await page.clock.install()
  const answered = gate()
  await engine.play(
    { exchanges: withPages([version, ready('PRESENT'), login({ command_id: 'x' }), ready('PRESENT'), logout({ command_id: 'x' }), version, ready('PRESENT')]) },
    { before: (command) => (command === 'session_logout' ? answered.closed : undefined) },
  )
  await page.goto('/')
  await page.clock.runFor(500)
  await signIn(page)
  await page.clock.runFor(1000)
  await page.getByRole('button', { name: 'Sign out' }).click()
  await expect(page.getByText('Wait, Intellect is signing you out.')).toBeVisible()
  await expect(pages(page)).toHaveCount(0)
  await expect(password(page)).toHaveCount(0)
  expect(new URL(page.url()).pathname + new URL(page.url()).hash).toBe('/login')
  await expect(page.getByText(UNCONFIRMED)).toHaveCount(0)
  await page.clock.runFor(10_000) // the time limit
  await expect(page.getByRole('alert')).toHaveText(UNCONFIRMED)
  await expect(password(page)).toHaveCount(0)
})

test('a sign-out keeps asking until the engine says itself that it is locked, whatever else it refuses', async ({ page, engine }) => {
  await page.clock.install()
  const other = { reason_code: 'PLATFORM_NOT_READY', message: 'Intellect is not ready yet', evidence: {} }
  const sent = listen(await engine.play({ exchanges: withPages([version, ready('PRESENT'), login({ command_id: 'x' }), ready('PRESENT'), logout({ unexpected: true }), version, ready('PRESENT'), logout(other), ready('PRESENT'), logout(LOCKED), version, ready('PRESENT')]) }))
  const logouts = () => sent.filter((one) => one.command === 'session_logout').length
  await page.goto('/')
  await page.clock.runFor(500)
  await signIn(page)
  await page.clock.runFor(1000)
  await page.getByRole('button', { name: 'Sign out' }).click()
  await expect(page.getByRole('alert')).toHaveText(UNCONFIRMED)
  await expect(password(page)).toHaveCount(0)
  await page.clock.runFor(5000)
  await expect.poll(logouts).toBe(2)
  await expect(page.getByRole('alert')).toHaveText(UNCONFIRMED)
  await expect(password(page)).toHaveCount(0)
  await page.clock.runFor(5000)
  await expect(page.getByText('Type your password, then press Sign In.')).toBeVisible()
  await expect(password(page)).toBeVisible()
  await expect(page.getByText(UNCONFIRMED)).toHaveCount(0)
  await expect(page.getByText('The app is locked.')).toHaveCount(0)
  await page.clock.runFor(20_000)
  expect(logouts()).toBe(3)
})

const MAY_COUNT = 'Intellect has not answered yet. Keep this code: it may count already. If it does not, you get a new one at the next sign-in.'
type Play = (recording: object, options: { before: (command: string) => Promise<void> | undefined }) => Promise<Parameters<typeof listen>[0]>
const ACCEPTED = { command_id: 'x' }
/** A first start whose first confirmation gets no answer until the test says so; the time stands still. The engine's answers go out in the order of `answers`. */
const unansweredConfirmation = async (page: Page, play: Play, answers: readonly [unknown, unknown] = [ACCEPTED, ACCEPTED], second?: Promise<void>) => {
  await page.clock.install({ time: new Date('2031-05-05T12:00:00Z') })
  await page.clock.pauseAt(new Date('2031-05-05T12:00:01Z'))
  const first = gate()
  let confirmations = 0
  const sent = listen(await play(
    { exchanges: withPages([version, ready('NONE'), create, ready('PRESENT'), confirm(answers[0]), ready('PRESENT'), confirm(answers[1]), ready('PRESENT')]) },
    { before: (command) => (command !== 'owner_confirm_recovery_code' ? undefined : ++confirmations === 1 ? first.closed : second) },
  ))
  await page.goto('/')
  await page.clock.runFor(500)
  await firstStart(page)
  const written = page.getByRole('button', { name: 'I have written it down' })
  const later = page.getByRole('button', { name: 'Later (you get a new code at the next sign-in)' })
  const goOn = page.getByRole('button', { name: 'Go on (keep this code)' })
  await written.click()
  await expect(later).toBeDisabled() // not while the code is being saved
  await expect(page.getByRole('alert')).toHaveCount(0)
  await page.clock.runFor(10_000)
  await expect(page.getByRole('alert')).toHaveText(MAY_COUNT)
  await expect(goOn).toBeEnabled()
  await expect(later).toHaveCount(0)
  await expect(written).toBeEnabled()
  const confirms = () => sent.filter((one) => one.command === 'owner_confirm_recovery_code')
  return { answerLate: first.open, written, later, goOn, confirms }
}

test('a confirmation with no answer is sent again as the same action, and the card says that the code may count', async ({ page, engine }) => {
  const { written, confirms } = await unansweredConfirmation(page, engine.play)
  await written.click()
  await expect(page.getByRole('button', { name: /Welcome/ })).toBeVisible()
  expect(confirms()).toHaveLength(2)
  expect(actionOf(confirms()[1])).toBe(actionOf(confirms()[0]))
  await page.clock.runFor(1000)
  await expect(pages(page)).toBeVisible()
})

test('an acceptance that comes after the limit opens the pages', async ({ page, engine }) => {
  const { answerLate } = await unansweredConfirmation(page, engine.play)
  answerLate()
  await expect(page.getByRole('button', { name: /Welcome/ })).toBeVisible()
  await expect(page.getByRole('alert')).toHaveCount(0)
  await page.clock.runFor(1000)
  await expect(pages(page)).toBeVisible()
})

const NOT_READ = { reason_code: 'INVALID_SHAPE', message: 'Intellect could not read a part of this request', evidence: {} }

test('the words stay while the same action is sent again, and a refusal then takes their place', async ({ page, engine }) => {
  const second = gate()
  const { written, later, goOn } = await unansweredConfirmation(page, engine.play, [NOT_READ, NOT_READ], second.closed)
  await written.click()
  await expect(goOn).toBeDisabled()
  await expect(page.getByRole('alert')).toHaveText(MAY_COUNT)
  second.open()
  await expect(page.getByRole('alert')).toHaveText(NOT_READ.message)
  await expect(later).toBeEnabled()
  await expect(goOn).toHaveCount(0)
})

test('the first answer counts while the second send is on its way: an acceptance', async ({ page, engine }) => {
  const { answerLate, written, goOn } = await unansweredConfirmation(page, engine.play, [ACCEPTED, ACCEPTED], gate().closed)
  await written.click()
  await expect(goOn).toBeDisabled()
  answerLate()
  await expect(page.getByRole('button', { name: /Welcome/ })).toBeVisible()
  await page.clock.runFor(1000)
  await expect(pages(page)).toBeVisible()
})

test('the first answer counts while the second send is on its way: a refusal, and the second answer changes nothing', async ({ page, engine }) => {
  const second = gate()
  const { answerLate, written, later, goOn } = await unansweredConfirmation(page, engine.play, [NOT_READ, NOT_READ], second.closed)
  await written.click()
  await expect(goOn).toBeDisabled()
  answerLate()
  await expect(page.getByRole('alert')).toHaveText(NOT_READ.message)
  await expect(later).toBeEnabled()
  second.open()
  await page.clock.runFor(100)
  await expect(page.getByRole('alert')).toHaveText(NOT_READ.message)
  await expect(written).toBeEnabled()
})

test('an acceptance that comes after “Go on (keep this code)” changes nothing', async ({ page, engine }) => {
  const { answerLate, goOn } = await unansweredConfirmation(page, engine.play)
  await goOn.click()
  await expect(goOn).toBeDisabled()
  answerLate()
  await page.clock.runFor(100)
  await expect(goOn).toBeDisabled()
  await expect(page.getByRole('alert')).toHaveText(MAY_COUNT)
  await page.clock.runFor(1000)
  await expect(pages(page)).toBeVisible()
})

test('a slow sign-in that is refused loses both waiting lines, and the card stays until the engine has said its state anew', async ({ page, engine }) => {
  await page.clock.install({ time: new Date('2031-05-05T12:00:00Z') })
  const answered = gate()
  const status = gate()
  let slow = false
  await engine.play(
    { exchanges: [version, ready('PRESENT'), login({ reason_code: 'SIGN_IN_REFUSED', message: 'That entry is not right', evidence: {} }), ready('PRESENT')] },
    { before: (command) => {
      if (command === 'session_login') { slow = true; return answered.closed }
      return slow && command === 'system_status' ? status.closed : undefined
    } },
  )
  await page.goto('/')
  await page.clock.runFor(500)
  await signIn(page)
  await page.clock.runFor(61_000)
  await expect(page.getByText(/You can also quit/)).toBeVisible()
  answered.open()
  await expect(page.getByRole('alert')).toHaveText('That entry is not right')
  await expect(page.getByText(/still waiting|You can also quit/)).toHaveCount(0)
  await expect(page.getByText('Intellect’s engine does not answer.')).toHaveCount(0)
  await expect(page.getByText('Quit Intellect and open it again.')).toHaveCount(0)
  await expect(password(page)).toBeFocused()
  status.open()
  await expect(page.getByText('Type your password, then press Sign In.')).toBeVisible()
})

test('an engine that falls silent after a refused sign-in is called silent', async ({ page, engine }) => {
  await page.clock.install({ time: new Date('2031-05-05T12:00:00Z') })
  let refused = false
  await engine.play(
    { exchanges: [version, ready('PRESENT'), login({ reason_code: 'SIGN_IN_REFUSED', message: 'That entry is not right', evidence: {} }), ready('PRESENT')] },
    { before: (command) => {
      if (command === 'session_login') refused = true
      return refused && command === 'system_status' ? new Promise(() => undefined) : undefined
    } },
  )
  await page.goto('/')
  await page.clock.runFor(500)
  await signIn(page)
  await expect(page.getByRole('alert')).toHaveText('That entry is not right')
  await expect(page.getByText('Intellect’s engine does not answer.')).toHaveCount(0)
  await page.clock.runFor(10_000) // the time limit of the question
  await expect(page.getByText('Intellect’s engine does not answer.')).toBeVisible()
  await expect(password(page)).toHaveCount(0)
})

test('a slow sign-in is waited for: no word of a silent engine, one line after ten seconds, another after sixty', async ({ page, engine }) => {
  await page.clock.install()
  const answered = gate()
  let slow = false
  await engine.play(
    { exchanges: withPages([version, ready('PRESENT'), login({ command_id: 'x' }), ready('PRESENT')]) },
    { before: (command) => {
      if (command === 'session_login') { slow = true; return answered.closed }
      return slow && command === 'system_status' ? new Promise(() => undefined) : undefined
    } },
  )
  const waiting = page.getByText('Intellect is still waiting. If your computer asks about Intellect’s stored sign-in, answer that question.')
  const quit = page.getByText('You can also quit Intellect and open it again.')
  await page.goto('/')
  await page.clock.runFor(500)
  await signIn(page)
  await page.clock.runFor(9000)
  await expect(waiting).toHaveCount(0)
  await page.clock.runFor(1000)
  await expect(waiting).toBeVisible()
  await expect(quit).toHaveCount(0)
  // The questions about the state get no answer either, long past their own limit.
  await page.clock.runFor(20_000)
  await expect(page.getByText('Intellect’s engine does not answer.')).toHaveCount(0)
  await expect(page.getByText('Type your password, then press Sign In.')).toBeVisible()
  await page.clock.runFor(29_000)
  await expect(quit).toHaveCount(0)
  await page.clock.runFor(1000)
  await expect(quit).toBeVisible()
  await expect(waiting).toBeVisible()
  answered.open() // the late answer counts
  await expect(page.getByRole('button', { name: /Welcome/ })).toBeVisible()
  await expect(waiting).toHaveCount(0)
  await page.clock.runFor(1000)
  await expect(pages(page)).toBeVisible()
})

for (const press of ['Later (you get a new code at the next sign-in)', 'I have written it down']) {
  test(`“${press}” at once after a first start leaves the card until the pages open`, async ({ page, engine }) => {
    // Time stands still, so that the engine is not asked again and the welcome does not pass.
    await page.clock.install({ time: new Date('2031-05-05T12:00:00Z') })
    await page.clock.pauseAt(new Date('2031-05-05T12:00:01Z'))
    await engine.play({ exchanges: withPages([version, ready('NONE'), create, ready('PRESENT'), confirm({ command_id: 'x' }), ready('PRESENT')]) })
    await page.goto('/')
    await page.clock.runFor(500)
    await firstStart(page)
    await page.getByRole('button', { name: press }).click()
    await expect(page.getByRole('button', { name: /Welcome/ })).toBeDisabled()
    await expect(newPassword(page)).toHaveCount(0)
    await page.clock.runFor(1000)
    await expect(pages(page)).toBeVisible()
  })
}

test('after a refusal the cursor is in the password field again', async ({ page, engine }) => {
  await engine.play(
    { exchanges: [version, ready('PRESENT'), login({ reason_code: 'SIGN_IN_REFUSED', message: 'That entry is not right', evidence: {} }), ready('PRESENT')] },
    { before: (command) => (command === 'session_login' ? new Promise((done) => { setTimeout(done, 600) }) : undefined) },
  )
  await page.goto('/')
  await password(page).fill(PASSWORD)
  await page.getByRole('button', { name: 'Sign In' }).click()
  await expect(password(page)).toBeDisabled()
  await expect(page.getByRole('alert')).toHaveText('That entry is not right')
  await expect(password(page)).toBeFocused()
})

test('in a low window the screen scrolls to the button', async ({ page, engine }) => {
  await page.setViewportSize({ width: 1024, height: 360 })
  await engine.play({ exchanges: [version, ready('PRESENT')] })
  await page.goto('/')
  await expect(password(page)).toBeFocused()
  // By the wheel, as a person scrolls: a script can move even a screen that a person cannot.
  await page.mouse.move(512, 180)
  await page.mouse.wheel(0, -2000)
  await expect(page.getByRole('heading', { name: 'INTELLECT' })).toBeInViewport()
  await page.mouse.wheel(0, 2000)
  await expect(page.getByRole('button', { name: 'Sign In' })).toBeInViewport({ ratio: 1 })
})

test('no password field offers to fill itself in', async ({ page, engine }) => {
  await engine.play({ exchanges: [version, ready('NONE')] })
  await page.goto('/')
  await expect(newPassword(page)).toHaveAttribute('autocomplete', 'off')
  await expect(again(page)).toHaveAttribute('autocomplete', 'off')
})

test('the password field of the sign-in does not offer to fill itself in', async ({ page, engine }) => {
  await engine.play({ exchanges: [version, ready('PRESENT')] })
  await page.goto('/')
  await expect(password(page)).toHaveAttribute('autocomplete', 'off')
})

test('the password can be shown, is hidden and emptied after an answer, and typing puts the refusal away', async ({ page, engine }) => {
  await engine.play({ exchanges: [version, ready('PRESENT'), login({ reason_code: 'SIGN_IN_REFUSED', message: 'That entry is not right', evidence: {} }), ready('PRESENT')] })
  await page.goto('/')
  await password(page).fill(PASSWORD)
  await page.getByRole('button', { name: 'Show password' }).click()
  await expect(password(page)).toHaveAttribute('type', 'text')
  await page.getByRole('button', { name: 'Sign In' }).click()
  await expect(page.getByRole('alert')).toHaveText('That entry is not right')
  await expect(password(page)).toHaveValue('')
  await expect(password(page)).toHaveAttribute('type', 'password')
  await password(page).fill('a')
  await expect(page.getByRole('alert')).toHaveCount(0)
})

test('what was typed is gone when the fields leave the screen', async ({ page, engine }) => {
  await page.clock.install()
  const replay = await engine.play({ exchanges: [version, ready('PRESENT')] })
  let silent = false
  const call = replay.call.bind(replay)
  replay.call = (command, request) => (silent && command === 'system_status' ? { answer: { unexpected: true }, events: [] } : call(command, request))
  await page.goto('/')
  await page.clock.runFor(500)
  await password(page).fill(PASSWORD)
  silent = true
  await page.clock.runFor(5000)
  await expect(password(page)).toHaveCount(0)
  silent = false
  await page.clock.runFor(5000)
  await expect(password(page)).toHaveValue('')
})

/** The token `--text-muted`, and the grey of the approved page. */
const MUTED = 'rgb(142, 160, 184)'
const APPROVED = 'rgb(74, 85, 104)'
const colorOf = (page: Page, text: string) => page.getByText(text, { exact: true }).evaluate((node) => getComputedStyle(node).color)
const muted = (page: Page) => page.evaluate(() => {
  const probe = document.body.appendChild(document.createElement('i'))
  probe.style.color = 'var(--text-muted)'
  return getComputedStyle(probe).color
})

test('the line above the fields and their labels are readable in the app, and as approved in the browser', async ({ page, engine }) => {
  await engine.play({ exchanges: [version, ready('PRESENT')] })
  await page.goto('/')
  await expect(password(page)).toBeVisible()
  expect(await muted(page)).toBe(MUTED)
  expect(await colorOf(page, 'Type your password, then press Sign In.')).toBe(MUTED)
  expect(await page.locator('label[for="password"]').evaluate((node) => getComputedStyle(node).color)).toBe(MUTED)
})

test('the card of the plain browser keeps its grey', async ({ browser }) => {
  const context = await browser.newContext()
  const page = await context.newPage()
  await page.goto('/')
  expect(await colorOf(page, 'Authenticate to access the trading terminal')).toBe(APPROVED)
  expect(await page.locator('label[for="password"]').evaluate((node) => getComputedStyle(node).color)).toBe(APPROVED)
  await context.close()
})

for (const [state, sentence] of [['CHECKING', 'Checking your data'], ['UPDATING', 'Updating your data. Do not close Intellect.']] as const) {
  test(`while the data is ${state} the start screen says so and there is nothing to type`, async ({ page, engine }) => {
    await engine.play({ exchanges: [version, status({ data_state: state })] })
    await page.goto('/')
    await expect(page.getByRole('status')).toHaveText(sentence)
    await expect(page.getByRole('textbox')).toHaveCount(0)
    await expect(password(page)).toHaveCount(0)
  })
}

test('an engine that refuses to say its state is shown in its own words, and is asked again', async ({ page, engine }) => {
  await page.clock.install()
  const replay = await engine.play({ exchanges: [version, status({ reason_code: 'PLATFORM_NOT_READY', message: 'Intellect is not ready yet', evidence: {} })] })
  let asked = 0
  const call = replay.call.bind(replay)
  replay.call = (command, request) => {
    const reply = call(command, request)
    if (command !== 'system_status') return reply
    asked += 1
    // The first question is the start screen's, which lets the card show.
    return asked === 1 ? { answer: { data_state: 'READY', owner: { state: 'PRESENT', earlier_install: false, setup_due: false } }, events: [] } : reply
  }
  await page.goto('/')
  await page.clock.runFor(500)
  await expect(page.getByRole('alert')).toContainText('Intellect is not ready yet')
  await expect(page.getByText('Quit Intellect and open it again.')).toBeVisible()
  const before = asked
  await page.clock.runFor(5000)
  await expect.poll(() => asked).toBeGreaterThan(before)
})

test('an engine that refuses the start’s own question stops at the start screen', async ({ page, engine }) => {
  await engine.play({ exchanges: [version, status({ reason_code: 'PLATFORM_NOT_READY', message: 'Intellect is not ready yet', evidence: {} })] })
  await page.goto('/')
  await expect(page.getByRole('heading')).toHaveText('The app cannot start')
  await expect(page.getByRole('alert')).toContainText('refused to say whether it has started (PLATFORM_NOT_READY)')
  await expect(page.getByRole('alert')).toContainText('Quit Intellect with its icon')
  await expect(password(page)).toHaveCount(0)
})

test('the reason of a failed start stands on the screen with its line breaks, word for word', async ({ page }) => {
  const reason = 'Another Intellect process holds the data.\nEnd it, then open Intellect again.'
  // The replay cannot reject a call, so this test stands in for the shell itself.
  await page.addInitScript((why) => {
    const rejectAs = (value: unknown): never => { throw value }
    Object.assign(window, { isTauri: true, __TAURI_INTERNALS__: { invoke: () => new Promise(() => { rejectAs({ start_failed: why }) }) } })
  }, reason)
  await page.goto('/')
  await expect(page.getByRole('heading')).toHaveText('The app cannot start')
  // `innerText` is what is on screen: a line break that the style drops is a space here.
  expect(await page.getByRole('alert').locator('p').innerText()).toBe(reason)
  await expect(page.getByRole('alert')).not.toContainText('Quit Intellect with its icon')
})
