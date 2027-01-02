// The builder of the Studio on the engine's recording `studio-builder`, as a person uses it: for its
// browser test and for the check of its page in `a11y`.
import { expect, type Locator, type Page } from '@playwright/test'
import { studio } from './studioRecorded'
export const builderOf = (open: Locator) => open.getByRole('region', { name: 'Builder' })
/** A blank definition made in the dialog, opened in the builder. */
export async function make(page: Page, kind: 'scanner' | 'strategy', name: string): Promise<Locator> {
  await studio(page).getByRole('button', { name: `+ New ${kind}` }).click()
  const dialog = page.getByRole('dialog', { name: `New ${kind}` })
  await dialog.getByLabel('Name').fill(name)
  await dialog.getByRole('button', { name: 'Create draft' }).click()
  const open = studio(page).getByRole('article', { name })
  await open.getByRole('button', { name: 'Edit the rules' }).click()
  return open
}
/** The scanner of the recording: calls on SPX when EMA 9 crosses above EMA 21 on two minutes. */
export async function buildTheScanner(open: Locator): Promise<Locator> {
  const builder = builderOf(open)
  await builder.getByLabel('Trades').selectOption('SPX')
  await builder.getByLabel('Looks for').selectOption('CALL')
  await builder.getByLabel('Add a condition').selectOption('ema_cross')
  const condition = builder.getByRole('listitem', { name: 'EMA crosses EMA' })
  await condition.getByLabel('Time frame').selectOption('2m')
  await condition.getByLabel('Fast EMA').fill('9')
  return condition
}
/** Save, check and preview, each at the engine's word. Gives the result of the preview. */
export async function upToThePreview(open: Locator, warmup: string): Promise<Locator> {
  const builder = builderOf(open)
  const press = (name: string) => builder.getByRole('button', { name, exact: true }).click()
  await expect(builder.getByRole('button', { name: 'Check' })).toBeDisabled()
  await expect(builder.getByRole('button', { name: 'Check' })).toHaveAttribute('title', 'Save your changes first.')
  await press('Save draft')
  await expect(open.getByRole('status').filter({ hasText: 'Saved as a draft. Nothing of it runs yet.' })).toBeVisible()
  await expect(builder.getByRole('button', { name: 'Apply' })).toHaveAttribute('title', 'Preview this draft first.')
  await press('Check')
  await expect(open.getByRole('status').filter({ hasText: 'Checked. Intellect found nothing wrong.' })).toBeVisible()
  await expect(builder).toContainText(`so many completed bars before it can judge: ${warmup}.`)
  await press('Preview')
  const result = builder.getByRole('region', { name: 'Preview result' })
  await expect(result).toContainText('SIMULATED · replayed over SYNTHETIC sessions')
  return result
}
