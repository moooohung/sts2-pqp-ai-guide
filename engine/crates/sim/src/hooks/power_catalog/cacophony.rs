use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // CacophonyPower.AfterCardDrawn counts ALL draws, including teammates.
    // vars[0] is elapsed draws (33 - C# Cards.BaseValue), per instance.
    on_card_drawn: Some(|combat, p, owner, _| {
        let amount = combat.pw_amount(p);
        combat.powers[p as usize].vars[0] += 1;
        if combat.powers[p as usize].vars[0] >= 33 {
            combat.powers[p as usize].vars[0] = 0;
            let enemies = combat.hittable_enemies();
            // Rng.NextItem returns null without drawing on an empty list.
            if !enemies.is_empty() {
                let e = enemies[combat.run.rngs.combat_targets.choice_index(enemies.len())];
                let damage = combat.modify_damage(amount, Some(owner), e, Props::UNPOWERED, None);
                combat.apply_damage(e, damage, Props::UNPOWERED, Some(owner));
            }
        }
    }),
    ..DEFAULT
};
