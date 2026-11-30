use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    hp_changed: Some(|combat, p, owner, creature, delta| {
        // Models/Powers/NecroMasteryPower.AfterCurrentHpChanged uses actual
        // negative HP delta, including direct kills, not attack damage/overkill.
        if delta < 0 && combat.osty(owner) == Some(creature) {
            let amount = -delta * combat.powers[p as usize].amount;
            let props = Props::UNBLOCKABLE.or(Props::UNPOWERED);
            for e in combat.hittable_enemies() {
                let damage = combat.modify_damage(amount, Some(owner), e, props, None);
                combat.apply_damage(e, damage, props, Some(owner));
            }
        }
    }),
    ..DEFAULT
};
