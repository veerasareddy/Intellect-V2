// Drifting particles for the login backdrop. Pure functions; the canvas component only calls them.
const COLORS = ['#c9a84c', '#22c55e', '#ef4444', '#94a3b8'] as const
const LINK_DISTANCE = 110

interface Particle {
  x: number
  y: number
  readonly vx: number
  readonly vy: number
  readonly radius: number
  readonly alpha: number
  readonly color: string
}

export function createParticles(count: number, width: number, height: number, random: () => number): Particle[] {
  return Array.from({ length: count }, () => ({
    x: random() * width,
    y: random() * height,
    vx: (random() - 0.5) * 0.25,
    vy: (random() - 0.5) * 0.25,
    radius: random() * 1.4 + 0.3,
    alpha: random() * 0.35 + 0.05,
    color: COLORS[Math.floor(random() * COLORS.length)] ?? '#94a3b8',
  }))
}

const wrap = (value: number, max: number): number => (value < 0 ? max : value > max ? 0 : value)

export function advance(particle: Particle, width: number, height: number): void {
  particle.x = wrap(particle.x + particle.vx, width)
  particle.y = wrap(particle.y + particle.vy, height)
}

function drawLinks(ctx: CanvasRenderingContext2D, particles: readonly Particle[]): void {
  ctx.lineWidth = 0.5
  particles.forEach((a, i) => {
    for (const b of particles.slice(i + 1)) {
      const distance = Math.hypot(a.x - b.x, a.y - b.y)
      if (distance >= LINK_DISTANCE) continue
      ctx.beginPath()
      ctx.moveTo(a.x, a.y)
      ctx.lineTo(b.x, b.y)
      ctx.strokeStyle = `rgba(201,168,76,${String(0.025 * (1 - distance / LINK_DISTANCE))})`
      ctx.stroke()
    }
  })
}

function drawDots(ctx: CanvasRenderingContext2D, particles: readonly Particle[]): void {
  for (const p of particles) {
    ctx.beginPath()
    ctx.arc(p.x, p.y, p.radius, 0, Math.PI * 2)
    ctx.fillStyle = p.color + Math.floor(p.alpha * 255).toString(16).padStart(2, '0')
    ctx.fill()
  }
}

export function drawFrame(ctx: CanvasRenderingContext2D, particles: readonly Particle[], width: number, height: number): void {
  ctx.clearRect(0, 0, width, height)
  drawLinks(ctx, particles)
  drawDots(ctx, particles)
}
