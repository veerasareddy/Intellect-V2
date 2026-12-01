import { ICONS, type IconName } from './icons'

interface IconProps {
  readonly name: IconName
  readonly size?: number
  readonly strokeWidth?: number
  readonly className?: string | undefined
}

export function Icon({ name, size = 22, strokeWidth = 1.6, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor"
      strokeWidth={strokeWidth} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
      <path d={ICONS[name]} />
    </svg>
  )
}
