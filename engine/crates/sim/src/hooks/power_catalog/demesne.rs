use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# TyrannyPower.ModifyHandDraw: +Amount.
    // DemesnePower also adds the owner's amount.
    character_modify_hand_draw: Some(|combat, p, draw| Some(draw + combat.pw_amount(p))),
    // Models/Powers/DemesnePower.ModifyMaxEnergy.
    max_energy: Some(|combat, p, energy| energy + combat.powers[p as usize].amount),
    ..DEFAULT
};
