//! The table of 16 §7: what each safety state permits. It is here once, for every caller.

use super::state::{State, halted_by};
use super::text;
use intellect_core::contract::ContractId;
use intellect_core::enums::SafetyState;
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};

/// A row of the table. What a row asks for besides the state, such as a confirmation or a flat
/// account, its own rule checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    AutomatedEntry,
    ManualEntry,
    /// A change of a working entry that adds exposure.
    AddToEntry,
    /// A change of a working entry that reduces exposure.
    ReduceEntry,
    CancelEntry,
    RiskReducingExit,
    Protection,
    ProtectiveExit,
    CancelEngineSell,
    CancelSellAboveLong,
    Flatten,
    CancelClosingBuy,
    /// The owner takes a position over, USER_MANAGED (13 §6).
    TakeOver,
    /// Every other policy of a position, a hand-back included, an assignment, and the owner's word
    /// on an unclear order.
    OtherPolicy,
    ConfigApply,
    /// The exception in the row of `ConfigApply`.
    TurnDryRunOn,
    /// A Studio apply or resume.
    StudioStart,
    /// Every other Studio command but the live approval.
    StudioOther,
    EngageKillSwitch,
    ReleaseKillSwitch,
    PlannedStop,
    SignIn,
    AcknowledgeAlert,
    LoadSession,
    ApproveStrategy,
    WealthCommand,
    GoLive,
    InstallUpdate,
    Resume,
}

/// In which states a row says "Refused".
enum Refused {
    Never,
    InHalted,
    InDegradedAndHalted,
}

pub(super) fn judge(action: Action, state: &State) -> Result<(), Reason> {
    judge_on(action, None, state)
}

/// The same for an action on this contract. An entry meets the blocks of the platform and those
/// of its own scope, Go Live and an update every block (16 §7, "in scope").
pub(super) fn judge_on(
    action: Action,
    on: Option<&ContractId>,
    state: &State,
) -> Result<(), Reason> {
    let refused = match action {
        Action::AutomatedEntry
        | Action::ManualEntry
        | Action::AddToEntry
        | Action::GoLive
        | Action::InstallUpdate => Refused::InDegradedAndHalted,
        Action::ConfigApply
        | Action::StudioStart
        | Action::ReleaseKillSwitch
        | Action::LoadSession
        | Action::ApproveStrategy
        | Action::WealthCommand => Refused::InHalted,
        Action::ReduceEntry
        | Action::CancelEntry
        | Action::RiskReducingExit
        | Action::Protection
        | Action::ProtectiveExit
        | Action::CancelEngineSell
        | Action::CancelSellAboveLong
        | Action::Flatten
        | Action::CancelClosingBuy
        | Action::TakeOver
        | Action::OtherPolicy
        | Action::TurnDryRunOn
        | Action::StudioOther
        | Action::EngageKillSwitch
        | Action::PlannedStop
        | Action::SignIn
        | Action::AcknowledgeAlert => Refused::Never,
        Action::Resume => return resume(state),
    };
    let blocks_too = match refused {
        Refused::Never => return Ok(()),
        Refused::InHalted => false,
        Refused::InDegradedAndHalted => true,
    };
    // No Resume leads out of a stop, so the stop is said before a halt.
    if let Some(stopping) = state.stopping().filter(|_| blocks_too) {
        return Err(stopping);
    }
    if state.safety_state() == SafetyState::Halted {
        return Err(state.halted());
    }
    // A block is what makes the platform DEGRADED.
    let scoped = state.scoped_on(action, on);
    let mut blocks = state.blocks().into_iter().chain(scoped);
    blocks.next().filter(|_| blocks_too).map_or(Ok(()), Err)
}

/// The owner's Resume as a whole. `password` is what the check of it said, and `halts` how many the
/// run had when the owner asked: a halt that came since then is one that they have not seen.
pub(super) fn resumes(
    state: &State,
    password: Result<(), Reason>,
    halts: u64,
) -> Result<(), Reason> {
    resume(state)?;
    password?;
    match state.effective().halts.last() {
        Some((newest, _)) if state.halts != halts => Err(halted_by(*newest)),
        _ => Ok(()),
    }
}

/// Resume ends a halt whose every condition is healthy. The password comes after this.
pub(super) fn resume(state: &State) -> Result<(), Reason> {
    if let Some(stopping) = state.stopping() {
        return Err(stopping);
    }
    if state.safety_state() != SafetyState::Halted {
        let evidence = [("kind", text("halt")), ("id", text("HALTED"))];
        return Err(Reason::new(ReasonCode::UnknownId, evidence));
    }
    let unhealthy = state.still_unhealthy();
    if unhealthy.is_empty() {
        return Ok(());
    }
    let conditions = unhealthy.iter().map(ToString::to_string).collect();
    let evidence = [("conditions", EvidenceValue::Texts(conditions))];
    Err(Reason::new(ReasonCode::HaltConditionUnhealthy, evidence))
}
