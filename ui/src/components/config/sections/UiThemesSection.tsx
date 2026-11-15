/**
 * UI Themes Section
 */

import { useEffect, useRef, useState } from 'react'
import { useUiPreferences, useSaveUiPreferences } from '../../../hooks/useConfig'
import type { ConfigSectionProps } from './types'
import { LegacySaveArea } from './shared'

export function UiThemesSection({ env, onConfigChanged, showToast, registerSave }: ConfigSectionProps) {
  const { data, isLoading } = useUiPreferences(env)
  const saveMutation = useSaveUiPreferences(env)
  const [drafts, setDrafts] = useState<Record<string, unknown>>({})

  const values: Record<string, unknown> = (data?.data?.values as Record<string, unknown>) || {}

  useEffect(() => {
    setDrafts({})
  }, [env])

  const updateDraft = (key: string, value: unknown) => {
    setDrafts(d => ({ ...d, [key]: value }))
  }

  const getValue = (key: string) => {
    return drafts[key] !== undefined ? drafts[key] : values[key]
  }

  useEffect(() => {
    const themeVariant = String(getValue('theme_variant') || 'default')
    if (themeVariant === 'default') {
      document.documentElement.removeAttribute('data-theme')
    } else {
      document.documentElement.setAttribute('data-theme', themeVariant)
    }
  }, [drafts, values])

  const save = async () => {
    try {
      const merged = { ...values, ...drafts }
      await saveMutation.mutateAsync(merged)
      setDrafts({})
      localStorage.setItem('intellect_theme', String(merged.theme_variant || 'default'))
      onConfigChanged()
      showToast('ok', 'UI preferences saved')
    } catch (e: unknown) { showToast('err', (e as Error).message || 'Save failed') }
  }

  const isDirty = Object.keys(drafts).length > 0

  // Register save for "Save & Apply"
  const saveRef = useRef(save)
  useEffect(() => { saveRef.current = save })
  useEffect(() => {
    if (!registerSave) return
    registerSave('ui_preferences', isDirty ? () => saveRef.current() : null)
    return () => { registerSave('ui_preferences', null) }
  }, [isDirty, registerSave])

  if (isLoading) return <div className="scanner-loading">Loading UI settings...</div>

  return (
    <div className="ui-themes-section">
      <div className="config-domain-form">
        <div className="config-domain-row">
          <div className="config-domain-copy">
            <div className="config-domain-title">Theme</div>
            <div className="config-domain-help">Dashboard color theme</div>
          </div>
          <div className="config-domain-control">
            <select className="config-domain-input" value={String(getValue('theme_variant') || 'default')} onChange={e => updateDraft('theme_variant', e.target.value)}>
              <option value="default">Intellect Default</option>
              <option value="thinkorswim">thinkorswim</option>
              <option value="obsidian-rose">Obsidian Rose</option>
              <option value="robinhood">Robinhood</option>
              <option value="bloomberg">Daylight</option>
              <option value="midnight-pro">Midnight Pro</option>
              <option value="arctic">Arctic</option>
            </select>
          </div>
        </div>

        <div className="config-domain-row">
          <div className="config-domain-copy">
            <div className="config-domain-title">Compact Panels</div>
            <div className="config-domain-help">Reduce spacing for more data density</div>
          </div>
          <div className="config-domain-control">
            <label className="toggle">
              <input type="checkbox" checked={Boolean(getValue('compact_panels'))} onChange={e => updateDraft('compact_panels', e.target.checked)} />
              <span className="slider" />
            </label>
          </div>
        </div>

        <div className="config-domain-row">
          <div className="config-domain-copy">
            <div className="config-domain-title">Sidebar Collapsed</div>
            <div className="config-domain-help">Start the dashboard with the nav rail collapsed</div>
          </div>
          <div className="config-domain-control">
            <label className="toggle">
              <input type="checkbox" checked={Boolean(getValue('sidebar_collapsed'))} onChange={e => updateDraft('sidebar_collapsed', e.target.checked)} />
              <span className="slider" />
            </label>
          </div>
        </div>

        <div className="config-domain-row">
          <div className="config-domain-copy">
            <div className="config-domain-title">Default Page</div>
            <div className="config-domain-help">Landing view when the React dashboard opens</div>
          </div>
          <div className="config-domain-control">
            <select className="config-domain-input" value={String(getValue('default_page') || 'health')} onChange={e => updateDraft('default_page', e.target.value)}>
              <option value="health">health</option>
              <option value="portfolio">portfolio</option>
              <option value="positions">positions</option>
              <option value="watchdog">watchdog</option>
              <option value="rejected">rejected</option>
              <option value="alerts">alerts</option>
              <option value="analytics">analytics</option>
              <option value="wealth">wealth</option>
              <option value="config">config</option>
            </select>
          </div>
        </div>

        <div className="config-domain-row">
          <div className="config-domain-copy">
            <div className="config-domain-title">Show Heatmap</div>
            <div className="config-domain-help">Keep sector and Mag7 heatmap panels visible by default</div>
          </div>
          <div className="config-domain-control">
            <label className="toggle">
              <input type="checkbox" checked={Boolean(getValue('show_heatmap'))} onChange={e => updateDraft('show_heatmap', e.target.checked)} />
              <span className="slider" />
            </label>
          </div>
        </div>

        <LegacySaveArea isDirty={isDirty} onSave={save} disabled={saveMutation.isPending} pending={saveMutation.isPending} />
      </div>
    </div>
  )
}
