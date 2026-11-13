import { PropsWithChildren, ReactNode } from 'react'

export function Panel({ title, className = '', headerRight, children }: PropsWithChildren<{ title: string; className?: string; headerRight?: ReactNode }>) {
  return (
    <section className={`panel ${className}`}>
      <div className="panel-header">
        <h3>{title}</h3>
        {headerRight}
      </div>
      {children}
    </section>
  )
}
