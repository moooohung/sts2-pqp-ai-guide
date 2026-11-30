use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# VoidFormPower.BeforeSideTurnStart: reset the cards-played counter.
    before_side_turn_start: Some(|combat, p, owner, side| {
        if side == combat.cr(owner).side {
            combat.powers[p as usize].vars[0] = 0;
        }
    }),
    // C# VoidFormPower.TryModifyEnergyCostInCombatLate
    card_cost: Some(|combat, p, owner, k, _, late| if late && combat.void_form_covers(p, owner, k) { Some(0) } else { None }),
    ..DEFAULT
};
