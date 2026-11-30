use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_player_turn_start: Some(|combat, p, owner, _| {
        if !combat.cr(owner).is_player {
            return;
        }
        let damage = combat.power_self_damage(p);
        if damage > 0 {
            combat.deal_damage(
                Some(owner),
                owner,
                damage,
                Props::UNBLOCKABLE.or(Props::UNPOWERED),
            );
        }
        let amount = combat.powers[p as usize].amount;
        combat.power_gain_unpowered_block(owner, amount);
    }),
    ..DEFAULT
};
