use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // DoomPower.BeforeSideTurnEnd: enemy Doom triggers BEFORE other side-end effects.
    before_turn_end: Some(|combat, _, owner, side| {
        if side == Side::Enemy {
            combat.doom_side_end(owner, side);
        }
    }),
    // DoomPower.AfterSideTurnEnd: player Doom triggers AFTER side-end effects.
    character_after_turn_end: Some(|combat, _, owner, side| {
        if side == Side::Player {
            combat.doom_side_end(owner, side);
        }
    }),
    ..DEFAULT
};

impl Combat {
    /// Resolve the same-side snapshot only once, from its first doomed owner in creature order.
    pub(crate) fn doom_side_end(&mut self, owner: CId, side: Side) {
        if self.is_over_or_ending() || self.cr(owner).side != side || !self.cr(owner).is_alive() {
            return;
        }
        let doomed: Vec<_> = self.all_creatures().into_iter().filter(|&c|
            self.cr(c).side == side && self.cr(c).is_alive()
                && self.has_power(c, PowerId::Doom)
                && self.cr(c).hp <= self.power_amount(c, PowerId::Doom)).collect();
        if doomed.first().copied() != Some(owner) {
            return;
        }
        self.doom_kill(&doomed);
    }

    /// Models/Powers/DoomPower.DoomKill: consume the full captured list in order.
    /// No IsEnding check between creatures; CreatureCmd.Kill handles death rules.
    pub(crate) fn doom_kill(&mut self, doomed: &[CId]) {
        // DoomPower.cs:46: skip creatures already dead or detached from combat.
        for &c in doomed {
            if !self.cr(c).is_dead() && self.cr(c).in_combat { self.kill_creature(c); }
        }
        // DoomPower.DoomKill awaits AfterDiedToDoom after the entire captured
        // list, including death-removal/fatal veto changes made by Kill.
        self.relics_after_died_to_doom(doomed);
    }
}
