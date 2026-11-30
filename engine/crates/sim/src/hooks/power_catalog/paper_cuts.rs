use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_damage_given: Some(|combat, p, owner, target, dealer, damage, _, props| {
        if dealer == Some(owner)
            && combat.cr(target).is_player
            && props.is_powered_attack()
            && damage > 0
        {
            let amount = combat.powers[p as usize].amount.max(0);
            let old_hp = combat.cr(target).hp;
            let new_max = (combat.cr(target).max_hp - amount).max(1);
            let new_hp = combat.cr(target).hp.min(new_max);
            combat.cr_mut(target).max_hp = new_max;
            combat.cr_mut(target).hp = new_hp;
            if target == PLAYER {
                combat.run.max_hp = new_max;
                combat.run.hp = combat.run.hp.min(new_max);
            }
            if new_hp != old_hp && !combat.is_over {
                // r7 core/creature.py:350-357 lose_max_hp.
                combat.fire(Hook::AfterCurrentHpChanged, Ev::HpChanged { creature: target, delta: new_hp - old_hp }, None);
            }
        }
    }),
    ..DEFAULT
};
