use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    clear_block: Some(|owner, target| owner != target),
    on_removed: Some(|combat, _, owner| combat.cr_mut(owner).block = 0),
    ..DEFAULT
};

impl Combat {
    /// C# BurrowedPower.AfterBlockBroken only stuns a Tunneler, not another creature
    /// granted this power (e.g. via an enemy buff). StillDizzyMove is animation-only.
    pub(crate) fn power_after_block_broken(&mut self, owner: CId) {
        let Some(p) = self.find_power(owner, PowerId::Burrowed) else {
            return;
        };
        if !self.cr(owner).ai.as_ref().is_some_and(|ai| ai.kind == MonsterKind::Tunneler) {
            return;
        }
        // C# Creature.StunInternal is a no-op on a dead monster; power removal still runs.
        if self.cr(owner).is_alive() && !self.power_stun_enemy_with_follow_up(owner, "BITE_MOVE", crate::monster::StunMove::Nothing) {
            self.unported("burrowed block-broken stun");
        }
        self.remove_power(owner, p);
    }
}
