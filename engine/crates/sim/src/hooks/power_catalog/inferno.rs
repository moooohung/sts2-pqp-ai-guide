use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_damage_received: Some(|combat, p, owner, target, _, damage, _, _| {
        if target == owner && damage > 0 && combat.side == combat.cr(owner).side {
            let amount = combat.powers[p as usize].amount;
            let enemies = combat.hittable_enemies();
            for enemy in enemies {
                combat.deal_damage(Some(owner), enemy, amount, Props::UNPOWERED);
            }
        }
    }),
    after_player_turn_start: Some(|combat, p, owner, _| {
        let damage = combat.power_self_damage(p);
        if damage > 0 {
            combat.deal_damage(
                Some(owner),
                owner,
                damage,
                Props::UNBLOCKABLE.or(Props::UNPOWERED),
            );
        }
    }),
    ..DEFAULT
};
