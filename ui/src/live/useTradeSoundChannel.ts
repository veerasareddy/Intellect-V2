/**
 * Global trade sound hook — plays audio notifications for trade events
 * across ALL brokers (IBKR, Tradier, Tastytrade).
 *
 * Mounted ONCE at the app root (App.tsx) so sounds fire regardless of
 * which page the user is viewing.
 *
 * Two data sources:
 *   1. /ws/trade-center — lifecycle stage transitions (buy_submitted,
 *      buy_filled, sell_filled, buy_rejected, sell_rejected, exited_active)
 *   2. /ws/orders — raw IBKR order status events for ALL orders (including
 *      those placed directly in TWS that bypass the lifecycle system).
 *      This ensures sounds fire even for untracked manual orders.
 *
 * Sound on/off is controlled per-category via Config → Notifications → Sounds
 * (stored in localStorage; the tradeSounds functions check prefs internally).
 *
 * De-duplication: each (trade_id/order_id, sound) pair fires at most once.
 */

import { useEffect, useRef } from 'react'
import { wsManager } from './wsManager'
import { tradeSounds } from '../utils/tradeSounds'
import type { TradeCenterBatchMessage, OrdersMessage } from '../types/ws'

const CHANNEL_NAME = 'trade-sounds'
const ORDERS_CHANNEL = 'trade-sounds-orders'

// Stage strings from backend TradeStage enum (trade_enums.py)
const STAGE_BUY_SUBMITTED = 'buy_submitted'
const STAGE_BUY_FILLED = 'buy_filled'
const STAGE_SELL_FILLED = 'sell_filled'
const STAGE_BUY_REJECTED = 'buy_rejected'
const STAGE_SELL_REJECTED = 'sell_rejected'

export function useTradeSoundChannel() {
  // Track which (trade_id → sound) pairs have already fired.
  const playedSubmit = useRef<Set<string>>(new Set())
  const playedBuy = useRef<Set<string>>(new Set())
  const playedSell = useRef<Set<string>>(new Set())
  const playedReject = useRef<Set<string>>(new Set())
  // Skip the very first batch after (re)connect — it's a full snapshot of
  // existing trades, not new events. Prevents a burst of sounds on page load.
  const primed = useRef(false)

  // Track event_sequence from /ws/orders to detect only NEW events
  const lastEventSeq = useRef<number>(-1)
  // Track order_ids that already fired sounds via /ws/orders path
  // (keyed by "order_id:sound_type" to prevent duplicates)
  const orderSoundFired = useRef<Set<string>>(new Set())

  useEffect(() => {
    primed.current = false
    lastEventSeq.current = -1

    // Cap dedup sets to prevent unbounded memory growth over long sessions.
    const MAX_DEDUP = 300
    const trimSet = (s: Set<string>) => {
      if (s.size > MAX_DEDUP) {
        const arr = [...s]
        s.clear()
        for (const v of arr.slice(-200)) s.add(v)
      }
    }

    const handleStage = (tradeId: string, stage: string | null | undefined) => {
      if (!tradeId || !stage) return
      const s = stage.toLowerCase()
      if (s === STAGE_BUY_SUBMITTED) {
        if (!playedSubmit.current.has(tradeId)) {
          playedSubmit.current.add(tradeId)
          trimSet(playedSubmit.current)
          tradeSounds.submitted()
        }
      } else if (s === STAGE_BUY_FILLED) {
        if (!playedBuy.current.has(tradeId)) {
          playedBuy.current.add(tradeId)
          trimSet(playedBuy.current)
          tradeSounds.buyFilled()
        }
      } else if (s === STAGE_SELL_FILLED) {
        if (!playedSell.current.has(tradeId)) {
          playedSell.current.add(tradeId)
          trimSet(playedSell.current)
          tradeSounds.sellFilled()
        }
      } else if (s === STAGE_BUY_REJECTED || s === STAGE_SELL_REJECTED) {
        if (!playedReject.current.has(tradeId)) {
          playedReject.current.add(tradeId)
          trimSet(playedReject.current)
          tradeSounds.rejected()
        }
      }
    }

    // ── Channel 1: /ws/trade-center — lifecycle stage transitions ────────

    const disposeTradeCenter = wsManager.open(CHANNEL_NAME, {
      path: '/ws/trade-center',
      onMessage: (data) => {
        const msg = data as TradeCenterBatchMessage
        if (msg.type !== 'trade_center_batch' || !msg.events) return

        // First batch = snapshot of pre-existing trades → prime the sets
        // silently so we don't replay sounds for trades that already existed.
        if (!primed.current) {
          primed.current = true
          for (const evt of msg.events) {
            if (evt.type === 'lifecycle_transition' && evt.action === 'entered_active' && 'data' in evt) {
              const stage = (evt.data?.current_stage || '').toLowerCase()
              // Mark all prior stages as already-played for this trade
              playedSubmit.current.add(evt.trade_id)
              if (stage === STAGE_BUY_FILLED || stage === STAGE_SELL_FILLED) {
                playedBuy.current.add(evt.trade_id)
              }
              if (stage === STAGE_SELL_FILLED) {
                playedSell.current.add(evt.trade_id)
              }
              if (stage === STAGE_BUY_REJECTED || stage === STAGE_SELL_REJECTED) {
                playedReject.current.add(evt.trade_id)
              }
            }
          }
          return
        }

        for (const evt of msg.events) {
          if (evt.type === 'lifecycle_transition') {
            if (evt.action === 'entered_active' && 'data' in evt) {
              handleStage(evt.trade_id, evt.data?.current_stage)
            } else if (evt.action === 'exited_active') {
              // Trade left active stages = CLOSED/CANCELLED/REJECTED.
              // If we saw a buy_filled, this is a sell close → sellFilled sound.
              // If we only saw buy_submitted (never filled), this is a cancel/reject → rejected sound.
              if (playedBuy.current.has(evt.trade_id)) {
                // Was filled → this is a position close
                if (!playedSell.current.has(evt.trade_id)) {
                  playedSell.current.add(evt.trade_id)
                  tradeSounds.sellFilled()
                }
              } else if (playedSubmit.current.has(evt.trade_id)) {
                // Was submitted but never filled → cancelled/rejected
                if (!playedReject.current.has(evt.trade_id)) {
                  playedReject.current.add(evt.trade_id)
                  tradeSounds.rejected()
                }
              }
            }
          } else if (evt.type === 'active_update' && 'data' in evt) {
            handleStage(evt.trade_id, evt.data?.current_stage)
          }
        }
      },
      onStateChange: (state) => {
        // On disconnect, re-prime so the reconnect snapshot doesn't replay
        if (state === 'disconnected' || state === 'error') {
          primed.current = false
        }
      },
    })

    // ── Channel 2: /ws/orders — raw IBKR order events for ALL orders ─────
    // This catches orders placed directly in IBKR TWS that bypass Intellect's
    // lifecycle system. Sounds fire based on broker status: Submitted, Filled,
    // Cancelled. Deduplication via order_id prevents double-firing when the
    // lifecycle channel also detects the same order.

    const disposeOrders = wsManager.open(ORDERS_CHANNEL, {
      path: '/ws/orders',
      onMessage: (data) => {
        const msg = data as OrdersMessage
        if (!msg?.data?.recent_events) return

        const events = msg.data.recent_events
        const currentSeq = msg.data.event_sequence ?? 0

        // First message: seed lastEventSeq without playing sounds.
        // This prevents replaying all historical events on page load.
        if (lastEventSeq.current === -1) {
          lastEventSeq.current = currentSeq
          // Mark all existing event sequences as seen
          for (const evt of events) {
            if (evt.sequence) {
              orderSoundFired.current.add(`${evt.payload?.order_id}:seen`)
            }
          }
          return
        }

        // Process only NEW events (sequence > lastEventSeq)
        for (const evt of events) {
          if (!evt.sequence || evt.sequence <= lastEventSeq.current) continue
          if (evt.event_type !== 'order_status') continue

          const payload = evt.payload
          if (!payload) continue

          const orderId = payload.order_id
          const status = (payload.status || '').toLowerCase()
          if (!orderId) continue

          // Map broker status to sound category
          if (status === 'submitted' || status === 'presubmitted') {
            const key = `${orderId}:submit`
            if (!orderSoundFired.current.has(key)) {
              orderSoundFired.current.add(key)
              tradeSounds.submitted()
            }
          } else if (status === 'filled') {
            const key = `${orderId}:fill`
            if (!orderSoundFired.current.has(key)) {
              orderSoundFired.current.add(key)
              // Determine if this is a buy or sell fill
              const action = (payload.side || payload.action || '').toUpperCase()
              if (action === 'SLD' || action === 'SELL') {
                tradeSounds.sellFilled()
              } else {
                tradeSounds.buyFilled()
              }
            }
          } else if (status === 'cancelled' || status === 'inactive' || status === 'apicancelled') {
            const key = `${orderId}:reject`
            if (!orderSoundFired.current.has(key)) {
              orderSoundFired.current.add(key)
              tradeSounds.rejected()
            }
          }
        }

        lastEventSeq.current = currentSeq

        // Prevent memory leak: cap the dedup set size
        if (orderSoundFired.current.size > 500) {
          const arr = [...orderSoundFired.current]
          orderSoundFired.current = new Set(arr.slice(-200))
        }
      },
      onStateChange: (state) => {
        if (state === 'disconnected' || state === 'error') {
          lastEventSeq.current = -1
        }
      },
    })

    return () => {
      disposeTradeCenter()
      disposeOrders()
    }
  }, [])
}
