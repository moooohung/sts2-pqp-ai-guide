use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // Models/Powers/CountdownPower.cs AfterSideTurnStart: owner participant,
    // random hittable enemy on CombatTargets, no draw when the list is empty.
    after_side_turn_start: Some(|combat, p, owner, side| {
        let amount = combat.pw_amount(p);
        let own_side = side == combat.cr(owner).side;
        if own_side {
            let enemies = combat.hittable_enemies();
            if !enemies.is_empty() {
                let target = enemies[combat.run.rngs.combat_targets.choice_index(enemies.len())];
                combat.apply_power_from(target, PowerId::Doom, amount, Some(owner), None);
            }
        }
    }),
    ..DEFAULT
};
