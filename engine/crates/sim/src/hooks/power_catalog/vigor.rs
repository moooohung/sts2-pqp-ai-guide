use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_attack: Some(|combat, _, owner, attacker, _, props, _| {
        if attacker != Some(owner) || !props.is_powered_attack() {
            return;
        }
        let tracked_depth = combat.power_private_int(owner, PowerId::Vigor, 1);
        if tracked_depth == 0 || tracked_depth != combat.completed_attack_id {
            return;
        }
        if combat.is_over_or_ending() {
            return;
        }
        // VigorPower.cs:80-86 subtracts amountWhenAttackStarted and never clears
        // commandToModify: a surviving instance stays bound to that finished command
        // (BeforeAttack, :41, never rebinds; ModifyDamageAdditive, :69, still compares
        // its ModelSource). Only a new instance after removal starts unbound.
        let amount_when_started = combat.power_private_int(owner, PowerId::Vigor, 2);
        if amount_when_started != 0 {
            combat.creature_apply_power(
                owner,
                PowerId::Vigor,
                -amount_when_started,
                Some(owner),
                None,
                false,
                false,
            );
        }
    }),
    before_attack: Some(|combat, p, owner, attacker, props, card| {
        if attacker != Some(owner)
            || !props.is_powered_attack()
            || combat.power_private_int(owner, PowerId::Vigor, 1) != 0
        {
            return;
        }
        // r7 tracks the AttackCommand object. The command id is that identity:
        // nested or other actions' attacks cannot consume this Vigor instance.
        combat.set_power_private_int(
            owner,
            PowerId::Vigor,
            1,
            combat.attack_stack.last().unwrap().id,
        );
        combat.set_power_private_int(
            owner,
            PowerId::Vigor,
            2,
            combat.powers[p as usize].amount,
        );
        // commandToModify.ModelSource, which ModifyDamageAdditive compares.
        combat.set_power_private_int(owner, PowerId::Vigor, 3, card.map_or(0, |k| k as i32 + 1));
    }),
    damage_additive: Some(|combat, p, owner, dealer, _, props, source_card, _, _| {
        let tracked_depth = combat.power_private_int(owner, PowerId::Vigor, 1);
        let bound_source = combat.power_private_int(owner, PowerId::Vigor, 3);
        if dealer == Some(owner)
            && props.is_powered_attack()
            // C# VigorPower.ModifyDamageAdditive: with no bound command, or for damage
            // without a card source or from the bound command's ModelSource card,
            // whether that command is running, parked or only previewed.
            && (tracked_depth == 0 || source_card.is_none_or(|k| k as i32 + 1 == bound_source))
        {
            combat.powers[p as usize].amount
        } else {
            0
        }
    }),
    untargeted_add: Some(query_untargeted_add),
    ..DEFAULT
};
