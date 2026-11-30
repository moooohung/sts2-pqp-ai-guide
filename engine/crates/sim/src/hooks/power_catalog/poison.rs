use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/turn_effects.py:572-575
    after_side_turn_start: Some(|combat, _, owner, side| {
        let own_side = side == combat.cr(owner).side;
        if own_side {
            combat.poison_trigger(owner);
        }
    }),
    ..DEFAULT
};

impl Combat {
    /// PoisonPower.trigger (powers/turn_effects.py:577-602); OUTBREAK calls it directly.
    pub(crate) fn poison_trigger(&mut self, owner: CId) {
        let Some(p) = self.find_power(owner, PowerId::Poison) else { return };
        if !self.cr(owner).is_alive() || self.pw_amount(p) <= 0 {
            return;
        }
        let side = self.cr(owner).side;
        let accelerant: i32 = self
            .all_creatures()
            .into_iter()
            .filter(|&c| self.cr(c).side != side && self.cr(c).is_alive())
            .map(|c| self.power_amount(c, PowerId::Accelerant))
            .sum();
        let count = self.pw_amount(p).min(1 + accelerant);
        for _ in 0..count.max(0) {
            if !self.cr(owner).is_alive() || self.pw_amount(p) <= 0 {
                break;
            }
            let current = self.pw_amount(p);
            self.record_public_power(p,"trigger",Some(current),true,false);
            self.deal_sourceless_damage(owner, current, Props::UNBLOCKABLE.or(Props::UNPOWERED));
            if self.cr(owner).is_alive() {
                self.powers[p as usize].amount -= 1;
                self.record_public_power(p,"change",Some(current),true,false);
                self.after_power_amount_changed(owner, PowerId::Poison, -1, None, None);
                if self.pw_amount(p) <= 0 && self.find_power(owner, PowerId::Poison) == Some(p) {
                    self.remove_power(owner, p);
                }
            }
        }
    }
}
