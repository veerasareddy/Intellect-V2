import { useState, useEffect, useRef } from 'react'
import { getSystemStatus, systemRestart, systemStop, systemToggleDryRun } from '../../services/api'
import { toast } from '../core/Toast'

export function SystemControls() {
  const [dryRun, setDryRun] = useState<boolean | null>(null)
  const [environment, setEnvironment] = useState<string>('')
  const [isLoading, setIsLoading] = useState(false)
  const [actionInProgress, setActionInProgress] = useState<string | null>(null)
  const [forceUpdate, setForceUpdate] = useState(0)
  const lastDryRunRef = useRef<boolean | null>(null)

  // Fetch system status to get current dry_run state
  useEffect(() => {
    const fetchStatus = async () => {
      try {
        const response = await getSystemStatus()
        const newDryRun = response.data.dry_run ?? false
        const newEnv = response.data.environment ?? ''
        
        // Only log if changed
        if (newDryRun !== lastDryRunRef.current) {
          console.log('[SystemControls] Status changed:', { 
            previous: lastDryRunRef.current,
            current: newDryRun, 
            environment: newEnv
          })
          lastDryRunRef.current = newDryRun
        }
        
        setDryRun(newDryRun)
        setEnvironment(newEnv)
      } catch (err) {
        console.error('[SystemControls] Failed to fetch system status:', err)
      }
    }
    
    // Fetch immediately on mount
    fetchStatus()
    
    // Poll every 3 seconds to keep in sync (faster polling)
    const interval = setInterval(fetchStatus, 3000)
    return () => clearInterval(interval)
  }, [])

  const handleShutdown = async () => {
    if (!confirm('⚠️ Shutdown will stop all services. Continue?')) return
    
    setActionInProgress('shutdown')
    setIsLoading(true)
    try {
      await systemStop()
      toast.success('System shutdown initiated')
      setTimeout(() => {
        toast.info('System stopped. Refresh page to reconnect.')
      }, 2000)
    } catch (err) {
      toast.error(err instanceof Error ? err.message : 'Shutdown failed')
    } finally {
      setIsLoading(false)
      setActionInProgress(null)
    }
  }

  const handleRestart = async () => {
    if (!confirm('🔄 Restart will briefly interrupt services. Continue?')) return
    
    setActionInProgress('restart')
    setIsLoading(true)
    try {
      await systemRestart()
      toast.success('System restart initiated')
      // The HealthPage handles the restart polling and page refresh
      setTimeout(() => {
        window.location.reload()
      }, 3000)
    } catch (err) {
      toast.error(err instanceof Error ? err.message : 'Restart failed')
      setIsLoading(false)
      setActionInProgress(null)
    }
  }

  const handleDryRunToggle = async () => {
    if (dryRun === null) return
    
    const newState = !dryRun
    const action = newState ? 'enable DRY RUN mode' : 'GO LIVE with real orders'
    const emoji = newState ? '🟡' : '🔴'
    
    console.log('[SystemControls] Toggle requested:', { current: dryRun, newState })
    
    if (!confirm(`${emoji} ${action.toUpperCase()}?\n\nThis will ${newState ? 'simulate' : 'execute real'} orders.`)) return
    
    setActionInProgress('dryrun')
    setIsLoading(true)
    
    try {
      // Toggle the dry run mode
      console.log('[SystemControls] Calling API to toggle dry_run to:', newState)
      const response = await systemToggleDryRun(newState)
      console.log('[SystemControls] API response:', response)
      
      // Update state immediately with new value
      console.log('[SystemControls] Updating local state to:', newState)
      setDryRun(newState)
      lastDryRunRef.current = newState
      
      // Force a re-render to ensure UI updates
      setForceUpdate(prev => prev + 1)
      
      // Show success toast immediately
      toast.success(
        newState 
          ? '🟡 DRY RUN mode enabled — orders simulated' 
          : '🔴 LIVE mode enabled — real orders active'
      )
      
      // Fetch fresh status to confirm the change (after a short delay)
      setTimeout(async () => {
        try {
          console.log('[SystemControls] Fetching confirmation from backend...')
          const statusResponse = await getSystemStatus()
          const confirmedState = statusResponse.data.dry_run ?? false
          console.log('[SystemControls] Backend confirmed state:', confirmedState)
          
          // If backend state differs, update it
          if (confirmedState !== newState) {
            console.warn('[SystemControls] Backend state differs from expected!', { expected: newState, actual: confirmedState })
            setDryRun(confirmedState)
            lastDryRunRef.current = confirmedState
            setForceUpdate(prev => prev + 1)
          }
          
          setEnvironment(statusResponse.data.environment ?? '')
        } catch (err) {
          console.error('[SystemControls] Failed to refresh status after toggle:', err)
        }
      }, 300)
      
    } catch (err) {
      console.error('[SystemControls] Toggle failed:', err)
      toast.error(err instanceof Error ? err.message : 'Toggle failed')
      // Revert state on error
      setDryRun(!newState)
      lastDryRunRef.current = !newState
      setForceUpdate(prev => prev + 1)
    } finally {
      setIsLoading(false)
      setActionInProgress(null)
    }
  }

  const isLive = environment?.toLowerCase().startsWith('live')
  const isDryRunMode = dryRun === true

  console.log('[SystemControls] Render:', { dryRun, isDryRunMode, forceUpdate, environment, isLive })

  return (
    <>
      {/* Shutdown Icon */}
      <button
        type="button"
        onClick={handleShutdown}
        disabled={isLoading}
        title="Shutdown System"
        style={{
          width: 32,
          height: 32,
          borderRadius: 8,
          background: actionInProgress === 'shutdown' ? '#ef444422' : 'transparent',
          border: '1px solid #ef444444',
          color: '#ef4444',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          cursor: isLoading ? 'not-allowed' : 'pointer',
          transition: 'all 0.2s ease',
          opacity: isLoading && actionInProgress !== 'shutdown' ? 0.4 : 1,
        }}
        onMouseEnter={(e) => {
          if (!isLoading) {
            e.currentTarget.style.background = '#ef444422'
            e.currentTarget.style.borderColor = '#ef4444'
            e.currentTarget.style.boxShadow = '0 0 12px #ef444433'
          }
        }}
        onMouseLeave={(e) => {
          if (actionInProgress !== 'shutdown') {
            e.currentTarget.style.background = 'transparent'
            e.currentTarget.style.borderColor = '#ef444444'
            e.currentTarget.style.boxShadow = 'none'
          }
        }}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round">
          <path d="M18.36 6.64a9 9 0 1 1-12.73 0" />
          <line x1="12" y1="2" x2="12" y2="12" />
        </svg>
      </button>

      {/* Restart Icon */}
      <button
        type="button"
        onClick={handleRestart}
        disabled={isLoading}
        title="Restart System"
        style={{
          width: 32,
          height: 32,
          borderRadius: 8,
          background: actionInProgress === 'restart' ? '#3b82f622' : 'transparent',
          border: '1px solid #3b82f644',
          color: '#3b82f6',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          cursor: isLoading ? 'not-allowed' : 'pointer',
          transition: 'all 0.2s ease',
          opacity: isLoading && actionInProgress !== 'restart' ? 0.4 : 1,
        }}
        onMouseEnter={(e) => {
          if (!isLoading) {
            e.currentTarget.style.background = '#3b82f622'
            e.currentTarget.style.borderColor = '#3b82f6'
            e.currentTarget.style.boxShadow = '0 0 12px #3b82f633'
          }
        }}
        onMouseLeave={(e) => {
          if (actionInProgress !== 'restart') {
            e.currentTarget.style.background = 'transparent'
            e.currentTarget.style.borderColor = '#3b82f644'
            e.currentTarget.style.boxShadow = 'none'
          }
        }}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round">
          <polyline points="23 4 23 10 17 10" />
          <polyline points="1 20 1 14 7 14" />
          <path d="M3.51 9a9 9 0 0 1 14.85-3.36L23 10M1 14l4.64 4.36A9 9 0 0 0 20.49 15" />
        </svg>
      </button>

      {/* Dry Run / Go Live Toggle */}
      {dryRun !== null && (
        <button
          type="button"
          onClick={handleDryRunToggle}
          disabled={isLoading}
          title={isDryRunMode ? 'DRY RUN Mode (Click to Go Live)' : 'LIVE Mode (Click for Dry Run)'}
          style={{
            width: 32,
            height: 32,
            borderRadius: 8,
            background: actionInProgress === 'dryrun' 
              ? (isDryRunMode ? '#eab30822' : '#22c55e22')
              : 'transparent',
            border: isDryRunMode 
              ? '1px solid #eab30844' 
              : '1px solid #22c55e44',
            color: isDryRunMode ? '#eab308' : '#22c55e',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            cursor: isLoading ? 'not-allowed' : 'pointer',
            transition: 'all 0.2s ease',
            opacity: isLoading && actionInProgress !== 'dryrun' ? 0.4 : 1,
            position: 'relative',
            padding: 0,
          }}
          onMouseEnter={(e) => {
            if (!isLoading) {
              e.currentTarget.style.background = isDryRunMode ? '#eab30822' : '#22c55e22'
              e.currentTarget.style.borderColor = isDryRunMode ? '#eab308' : '#22c55e'
              e.currentTarget.style.boxShadow = isDryRunMode 
                ? '0 0 12px #eab30833' 
                : '0 0 12px #22c55e33'
            }
          }}
          onMouseLeave={(e) => {
            if (actionInProgress !== 'dryrun') {
              e.currentTarget.style.background = 'transparent'
              e.currentTarget.style.borderColor = isDryRunMode ? '#eab30844' : '#22c55e44'
              e.currentTarget.style.boxShadow = 'none'
            }
          }}
        >
          {isDryRunMode ? (
            // Dry Run Icon - Test tube / beaker
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round">
              <path d="M9 2v17.5A2.5 2.5 0 0 0 11.5 22v0A2.5 2.5 0 0 0 14 19.5V2" />
              <path d="M9 2h6" />
              <path d="M9 14h6" />
              <circle cx="11.5" cy="17" r="1" fill="currentColor" />
            </svg>
          ) : (
            // Live Icon - Lightning bolt
            <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2" />
            </svg>
          )}
          {/* Small indicator dot */}
          <span
            style={{
              position: 'absolute',
              top: 2,
              right: 2,
              width: 5,
              height: 5,
              borderRadius: '50%',
              background: isDryRunMode ? '#eab308' : '#22c55e',
              boxShadow: isDryRunMode 
                ? '0 0 6px #eab308' 
                : '0 0 6px #22c55e',
            }}
          />
        </button>
      )}
    </>
  )
}
