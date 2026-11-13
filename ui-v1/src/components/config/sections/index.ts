/**
 * Config Section Components
 * 
 * This module exports all config section components. Some are extracted
 * into separate files for maintainability, while others remain in ConfigPage.tsx
 * and are re-exported here for a unified interface.
 * 
 * Each section is a self-contained component that handles its own:
 * - Data fetching via hooks
 * - Form state management
 * - Save/update mutations
 * - UI rendering
 */

// Extracted sections (in separate files)
export { ScannerSection } from './ScannerSection'
export { SignalCoolingSection } from './SignalCoolingSection'
export { SignalPoolSection } from './SignalPoolSection'
export { SignalsSection } from './SignalsSection'
export { UiThemesSection } from './UiThemesSection'
export { FeatureTogglesSection } from './FeatureTogglesSection'
export { SystemModeSection } from './SystemModeSection'
export { SystemTuningSection } from './SystemTuningSection'
export { RapidScalperSection } from './RapidScalperSection'
export { BrokerConnectionsSection } from './BrokerConnectionsSection'

// Shared utilities and components
export * from './shared'

// Shared types
export type { ConfigSectionProps, ToastTone, SectionKey, SectionSpec } from './types'
