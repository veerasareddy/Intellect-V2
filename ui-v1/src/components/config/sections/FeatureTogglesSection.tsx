/**
 * Feature Toggles Section
 */

import { useEffect, useState } from 'react'
import { useFeatureToggles, useSaveFeatureToggles } from '../../../hooks/useConfig'
import type { ConfigSectionProps } from './types'
import { LegacySaveArea } from './shared'

export function FeatureTogglesSection({ env, onConfigChanged, showToast }: ConfigSectionProps) {
  const { data, isLoading } = useFeatureToggles(env)
  const saveMutation = useSaveFeatureToggles(env)
  const [drafts, setDrafts] = useState<Record<string, boolean>>({})

  // Convert array to record for easier access
  const togglesArray = data?.data?.values || []
  const values: Record<string, boolean> = togglesArray.reduce((acc, item) => {
    acc[item.key] = item.enabled
    return acc
  }, {} as Record<string, boolean>)

  useEffect(() => {
    setDrafts({})
  }, [env])

  const updateDraft = (key: string, value: boolean) => {
    setDrafts(d => ({ ...d, [key]: value }))
  }

  const getValue = (key: string) => {
    return drafts[key] !== undefined ? drafts[key] : values[key]
  }

  const save = async () => {
    try {
      const merged = { ...values, ...drafts }
      await saveMutation.mutateAsync(merged)
      setDrafts({})
      onConfigChanged()
      showToast('ok', 'Feature toggles saved')
    } catch (e: unknown) { showToast('err', (e as Error).message || 'Save failed') }
  }

  const isDirty = Object.keys(drafts).length > 0

  if (isLoading) return <div className="scanner-loading">Loading feature toggles...</div>

  return (
    <div className="feature-toggles-section">
      <div className="config-toggle-grid">
        {Object.entries(values).map(([key, val]) => (
          <div key={key} className="config-toggle-card">
            <div className="config-domain-copy">
              <div className="config-domain-title">{key.replace(/_/g, ' ')}</div>
            </div>
            <label className="toggle">
              <input type="checkbox" checked={getValue(key) as boolean} onChange={e => updateDraft(key, e.target.checked)} />
              <span className="slider" />
            </label>
          </div>
        ))}
      </div>

      <LegacySaveArea isDirty={isDirty} onSave={save} disabled={saveMutation.isPending} pending={saveMutation.isPending} />
    </div>
  )
}
