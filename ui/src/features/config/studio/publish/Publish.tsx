import type { Catalogue, Check, DefinitionDetail } from '@/data/studio'
import { EditorBar } from '../builder/EditorBar'
import type { SaveState } from '../builder/useDraft'
import type { Result } from '../lifecycle'
import { PreviewPanel } from './PreviewPanel'
import { usePublish } from './usePublish'
interface Props {
  readonly def: DefinitionDetail
  readonly catalogue: Catalogue
  readonly check: Check | null
  readonly state: SaveState
  readonly edited: boolean
  readonly onDone: () => void
  readonly discard: () => Promise<Result>
  readonly onDiscarded: (result: Result) => void
  readonly onApplied: (result: Result) => void
}
/** The end of an editor: what a preview of the draft showed, and the bar with Preview, Apply, Done and Discard. */
export function Publish({ def, catalogue, check, state, edited, onDone, discard, onDiscarded, onApplied }: Props) {
  const publish = usePublish({ def, check, state, edited, onApplied })
  return (
    <>
      {publish.preview === null ? null : <PreviewPanel preview={publish.preview} catalogue={catalogue} current={publish.current} />}
      <EditorBar running={def.versions.length > 0} edited={edited} state={state} onDone={onDone} discard={discard} onDiscarded={onDiscarded} publish={publish} />
    </>
  )
}
