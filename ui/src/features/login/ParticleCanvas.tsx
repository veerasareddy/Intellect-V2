import { useEffect, useRef } from 'react'
import { advance, createParticles, drawFrame } from './particles'
import styles from './Backdrop.module.css'

const COUNT = 72

/** Drifting dots behind the login card. Draws one still frame when the user prefers reduced motion. */
export function ParticleCanvas() {
  const ref = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    const canvas = ref.current
    const ctx = canvas?.getContext('2d')
    if (!canvas || !ctx) return
    const resize = () => { canvas.width = window.innerWidth; canvas.height = window.innerHeight }
    resize()
    const particles = createParticles(COUNT, canvas.width, canvas.height, Math.random)
    const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches
    let frame = 0
    const loop = () => {
      particles.forEach((p) => { advance(p, canvas.width, canvas.height) })
      drawFrame(ctx, particles, canvas.width, canvas.height)
      frame = requestAnimationFrame(loop)
    }
    if (reduceMotion) drawFrame(ctx, particles, canvas.width, canvas.height)
    else loop()
    window.addEventListener('resize', resize)
    return () => { cancelAnimationFrame(frame); window.removeEventListener('resize', resize) }
  }, [])
  return <canvas ref={ref} className={styles.particles} aria-hidden="true" />
}
