// M1-83: the builder of the Studio inside the app, on the engine's recording `studio-builder`
// (12 §9.2, §9.5, §9.12; A18 without the live approval of M3). T-UI-047: the computer's zone is
// another one, and every time stays ET; a trading window names its own zone.
import { expect, type Locator } from '@playwright/test'
import { test } from './replay/engine'
import { builderOf, buildTheScanner, make, upToThePreview } from './studioBuilderPage'
import { signInToStudio, studio } from './studioRecorded'
test.use({ timezoneId: 'Asia/Tokyo' })
/** From a saved draft to one that runs, with what the engine said of each step. */
async function toActive(open: Locator, warmup: string): Promise<Locator> {
  const result = await upToThePreview(open, warmup)
  // The replayed day is 2027-03-10 in New York; the computer is in Tokyo.
  await expect(result).toContainText('Replayed over 1 session, Mar 10, 09:29 ET to Mar 10, 16:00 ET. Nothing was placed or sent.')
  await expect(result.getByRole('note')).toHaveText('SYNTHETIC')
  await expect(result).toContainText('1 of them was made, not recorded.')
  await builderOf(open).getByRole('button', { name: 'Apply', exact: true }).click()
  await expect(builderOf(open).getByRole('status').filter({ hasText: 'Version 3 is in force, with configuration version 1.' })).toBeVisible()
  // The state is told in words, not by a colour alone.
  await expect(open.getByText('Active', { exact: true })).toBeVisible()
  return result
}
test('builds a scanner from nothing, previews it and makes it active, and then a strategy that listens to it', async ({ page, engine }) => {
  await engine.play('studio-builder')
  await signInToStudio(page)
  await expect(studio(page)).toContainText('No scanners yet.')
  const scanner = await make(page, 'scanner', 'My scanner')
  const builder = builderOf(scanner)
  await expect(builder).toContainText('rule catalogue, version 2')
  const condition = await buildTheScanner(scanner)
  // Its form is the catalogue's: what it looks at, its time frames, and each value with its bounds.
  await expect(condition.getByLabel('Looks at')).toHaveValue('SPX')
  await expect(condition.getByLabel('Time frame').locator('option')).toHaveText(['1m', '2m', '5m', '10m', '15m', '30m', '1h', '1d'])
  await expect(condition.getByLabel('Direction')).toHaveValue('above')
  await expect(condition.getByLabel('Slow EMA')).toHaveValue('21')
  await condition.getByLabel('Fast EMA').fill('101')
  await expect(condition.getByRole('alert')).toHaveText('Fast EMA: A whole number from 2 to 100.')
  await expect(builder.getByRole('button', { name: 'Save draft' })).toBeDisabled()
  await condition.getByLabel('Fast EMA').fill('9')
  await expect(condition.getByRole('alert')).toHaveCount(0)
  await toActive(scanner, 'sc_4ngb76ey 22')
  await scanner.getByRole('button', { name: '← All scanners' }).click()
  await studio(page).getByRole('tab', { name: /Strategies/ }).click()
  const strategy = await make(page, 'strategy', 'My strategy')
  const plan = builderOf(strategy)
  await plan.getByRole('checkbox', { name: /My scanner/ }).check()
  await expect(plan.getByLabel('Buys')).toHaveValue('')
  await plan.getByLabel('Buys').selectOption('signal')
  // A trading window is read in the strategy's own zone, which it names.
  await expect(plan.getByLabel(/Enters only in, America\/New_York time/)).toHaveValue('09:35-15:30')
  await expect(plan.getByLabel('Confirm')).toHaveValue('STANDARD')
  const preview = await toActive(strategy, 'sc_4ngb76ey 22')
  await expect(preview.getByRole('term').first()).toHaveText('Signals heard')
  await expect(strategy).toContainText('Runs with simulated orders only. Live use needs your approval of this version.')
})
