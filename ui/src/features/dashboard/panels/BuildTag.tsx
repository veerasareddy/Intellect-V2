import { useEffect, useState } from 'react'
import { fetchBuildInfo, type BuildInfo } from '@/data/auth'
import styles from './BuildTag.module.css'

function tooltip(build: BuildInfo): string {
  const sha = build.git_sha && build.git_sha !== 'unknown' ? build.git_sha.slice(0, 7) : null
  return [
    `Release ${build.version}`,
    sha ? `Commit ${sha}` : null,
    build.in_docker ? 'Running in Docker' : 'Running locally (dev)',
    build.boot_id ? `Boot ${build.boot_id}` : null,
  ].filter(Boolean).join('\n')
}

/** The backend's version, quietly. Shows nothing until it is known, and nothing if it cannot be read. */
export function BuildTag() {
  const [build, setBuild] = useState<BuildInfo | null>(null)
  useEffect(() => {
    let alive = true
    void fetchBuildInfo().then((info) => { if (alive) setBuild(info) })
    return () => { alive = false }
  }, [])
  if (!build) return null
  return <span className={styles.tag} title={tooltip(build)}><i>▸</i>{build.version}</span>
}
