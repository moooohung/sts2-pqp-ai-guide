use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_damage_received: Some(|combat, p, owner, target, dealer, _, _, props| {
        if target == owner && let Some(d) = dealer && props.is_powered_attack() {
            let amount = combat.powers[p as usize].amount;
            combat.deal_damage(Some(owner), d, amount, Props::UNPOWERED);
        }
    }),
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side != combat.cr(owner).side {
            combat.powers[p as usize].amount = 0;
        }
    }),
    ..DEFAULT
};
