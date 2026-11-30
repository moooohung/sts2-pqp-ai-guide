use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // Models/Powers/DevourLifePower.AfterCardPlayed: Soul only, owned by this player.
    // HauntPower.AfterCardPlayed: one CombatTargets draw per owned Soul,
    // anonymous unpowered/unblockable HP loss (not an attack).
    after_card_played: Some(|combat, p, owner, k| {
        let id = combat.powers[p as usize].id;
        if combat.cards[k as usize].id == CardId::Soul && combat.cards[k as usize].owner == owner {
            let enemies = combat.hittable_enemies();
            if !enemies.is_empty() {
                let e = enemies[combat.run.rngs.combat_targets.choice_index(enemies.len())];
                let props = Props::UNBLOCKABLE.or(Props::UNPOWERED);
                let damage = combat.modify_damage(combat.pw_amount(p), None, e, props, None);
                combat.apply_damage(e, damage, props, None);
            }
        }
    }),
    ..DEFAULT
};
