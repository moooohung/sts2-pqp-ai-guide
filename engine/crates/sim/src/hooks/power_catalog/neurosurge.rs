use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // NeurosurgePower.AfterSideTurnStart: participating owner receives Doom
    // attributed to that owner (including Shroud/DeathsDoor interactions).
    after_side_turn_start: Some(|combat, p, owner, side| {
        let amount = combat.pw_amount(p);
        let own_side = side == combat.cr(owner).side;
        if own_side && combat.can_receive_power(owner) {
            combat.creature_apply_power(owner, PowerId::Doom, amount, Some(owner), None, false, false);
        }
    }),
    ..DEFAULT
};
