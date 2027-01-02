//! Whether an order has ended, and whether it had at an earlier time. A command whose refusal has no
//! record gives its first answer again after a restart (REQ-A-017).
use super::super::OwnerCommand;
use super::Order;
use intellect_core::event::Event;
use intellect_core::time::TsNs;
impl Order {
    /// Whether no command can reach it any more. It can still bring a late fill then.
    pub(in crate::account) fn has_ended(&self) -> bool {
        self.known.has_ended()
    }
    /// Takes over a record as `Known::apply` does, and notes the time when it begins or stops to
    /// have ended beside its watch.
    pub(super) fn read(&mut self, event: &Event, at: TsNs, command: Option<OwnerCommand>) {
        let was = self.has_ended_beside_its_watch();
        self.known.apply(event, at, command);
        let is = self.has_ended_beside_its_watch();
        if is != was {
            self.ended_beside_its_watch.push((at, is));
        }
    }
    /// Whether it had ended beside its watch at that time: it could still bring a fill, and no
    /// command could reach it any more, so `orders.cancel` refused it.
    pub(in crate::account) fn had_ended_beside_its_watch(&self, at: TsNs) -> bool {
        let mut earlier = self.ended_beside_its_watch.iter().rev();
        let then = earlier.find(|(since, _)| since.0 <= at.0);
        then.is_some_and(|(_, was)| *was)
    }
    fn has_ended_beside_its_watch(&self) -> bool {
        self.known.has_ended() && !self.known.is_over()
    }
}
