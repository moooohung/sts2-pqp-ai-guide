use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/card_play_effects.py:522-536
    after_card_played: Some(|combat, p, owner, k| {
        let id = combat.powers[p as usize].id;
        let amount = combat.power_card_amount_take(owner, id, k);
        if amount > 0 {
            let enemies = combat.hittable_enemies();
            if enemies.is_empty() {
                return;
            }
            let t = enemies[combat.run.rngs.combat_targets.choice_index(enemies.len())];
            combat.deal_damage(Some(owner), t, amount, Props::UNPOWERED);
        }
    }),
    before_card_played: Some(families::afterimage_before_card_played),
    ..DEFAULT
};
