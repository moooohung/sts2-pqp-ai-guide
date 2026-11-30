use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_block_gained: Some(|combat, p, owner, creature, amount| {
        if creature != owner
            || amount <= 0
            || combat.cr(owner).is_dead()
            || combat.is_over_or_ending()
        {
            return;
        }
        let enemies = combat.hittable_enemies();
        if enemies.is_empty() {
            return;
        }
        let index = combat.run.rngs.combat_targets.choice_index(enemies.len());
        let target = enemies[index];
        let amount = combat.powers[p as usize].amount;
        combat.plain_damage(Some(owner), target, amount, Props::UNPOWERED, None);
    }),
    ..DEFAULT
};
