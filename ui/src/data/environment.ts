export type Environment = 'paper' | 'live'

export const ENVIRONMENTS: readonly Environment[] = ['paper', 'live']

export const isEnvironment = (value: unknown): value is Environment => value === 'paper' || value === 'live'
