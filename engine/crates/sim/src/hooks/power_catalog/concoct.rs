use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_damage_given: Some(families::envenom_after_damage_given),
    // powers/card_play_effects.py:972-974
    character_after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.pw_amount(p);
        let own_side = side == combat.cr(owner).side;
        if !own_side {
            combat.powers[p as usize].amount = 0;
        }
    }),
    ..DEFAULT
};
