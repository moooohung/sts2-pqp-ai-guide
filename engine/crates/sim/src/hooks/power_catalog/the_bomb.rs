use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    before_turn_end: Some(|combat, p, owner, side| {
        // fire: powers/turn_effects.py:661-674
        if side != combat.cr(owner).side {
            return;
        }
        if combat.powers[p as usize].amount > 1 {
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
            return;
        }
        let damage = combat.powers[p as usize].payload;
        let enemies = combat.hittable_enemies();
        for enemy in enemies {
            combat.deal_damage(Some(owner), enemy, damage, Props::UNPOWERED);
        }
        if combat.cr(owner).powers.contains(&p) || combat.cr(owner).extra.contains(&p) {
            combat.remove_power(owner, p);
        }
    }),
    ..DEFAULT
};
