import type { Ref } from 'react'
import { Icon } from '@/shared/Icon'
import { Field } from './Field'

interface PasswordFieldProps {
  readonly id: string
  readonly label: string
  readonly placeholder: string
  readonly value: string
  readonly shown: boolean
  readonly disabled: boolean
  readonly onChange: (value: string) => void
  /** Absent where another field's button shows both. */
  readonly onToggle?: () => void
  readonly toggleDisabled?: boolean
  readonly autoComplete: 'off' | 'current-password'
  readonly inputRef?: Ref<HTMLInputElement>
  readonly autoFocus?: boolean
}

export function PasswordField(props: PasswordFieldProps) {
  const { id, label, placeholder, value, shown, disabled, onChange, onToggle, toggleDisabled, autoComplete, inputRef, autoFocus } = props
  return (
    <Field id={id} label={label} icon="lock" filled={value !== ''}>
      <input id={id} ref={inputRef} autoFocus={autoFocus} type={shown ? 'text' : 'password'} value={value}
        placeholder={placeholder} autoComplete={autoComplete} spellCheck={false} disabled={disabled}
        onChange={(e) => { onChange(e.target.value) }} />
      {onToggle && (
        <button type="button" aria-pressed={shown} disabled={toggleDisabled}
          aria-label={shown ? 'Hide password' : 'Show password'} onClick={onToggle}>
          <Icon name={shown ? 'eye-off' : 'eye'} size={13} strokeWidth={2} />
        </button>
      )}
    </Field>
  )
}
