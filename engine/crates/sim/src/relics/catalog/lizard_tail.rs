use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    prevent_death: Combat::trigger_lizard_tail,
    ..DEFAULT
};

impl Combat {
    fn trigger_lizard_tail(&mut self, r: usize, owner: CId) -> bool {
        if self.run.relics[r].flag1 { return false; }
        // LizardTail.cs AfterPreventingDeath: once per run, heal the dying
        // Owner by max(1, MaxHp * .5); Creature.SetCurrentHpInternal truncates.
        self.run.relics[r].flag1 = true;
        let public_before = crate::between::PublicState::of(self.cr(owner));
        let before = self.cr(owner).hp;
        let hp = (self.cr(owner).max_hp / 2).max(1);
        self.cr_mut(owner).hp = hp.min(self.cr(owner).max_hp);
        let healed = self.cr(owner).hp - before;
        self.record_public_heal(owner, "heal", public_before, hp);
        if healed > 0 && !self.is_over { self.after_hp_changed(owner, healed); }
        true
    }
}
