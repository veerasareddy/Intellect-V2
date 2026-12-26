import { useState } from 'react'
import { studioEngine } from '@/data/studioEngine'
import { EngineStudio } from './list/EngineStudio'
import { StudioWorkspace } from './StudioWorkspace'

/**
 * The one place that decides which Studio is shown. Inside the app it is the engine's. In a plain
 * browser there is no engine, and the approved screens stand with their examples (the page says
 * that its data is simulated).
 */
export function Studio() {
  const [engine] = useState(() => studioEngine())
  return engine === null ? <StudioWorkspace /> : <EngineStudio engine={engine} />
}
