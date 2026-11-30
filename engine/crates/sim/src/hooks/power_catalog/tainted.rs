use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_turn_end: Some(|combat, p, owner, side| {
        // powers/tainted.py: after the enemy side ends, Tainted expires.
        if side == Side::Enemy && combat.cr(owner).powers.contains(&p) {
            combat.remove_power(owner, p);
        }
    }),
    damage_additive: Some(|combat, p, owner, _, target, props, _, _, _| {
        let pw = &combat.powers[p as usize];
        // powers/tainted.py TaintedPower.modify_damage_additive.
        if target == Some(owner) && props.is_powered_attack() {
            pw.amount
        } else {
            0
        }
    }),
    untargeted_add: Some(|_, _, _, _, _| 0),
    ..DEFAULT
};
