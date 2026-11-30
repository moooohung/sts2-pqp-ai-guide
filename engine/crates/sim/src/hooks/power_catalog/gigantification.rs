use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // GigantificationPower.AfterAttack: only the bound command consumes one,
    // not every hit, nested command, or every point of Amount.
    after_attack: Some(|combat, p, _, _, _, _, _| {
        if combat.powers[p as usize].vars[0] != 0
            && combat.powers[p as usize].vars[0] == combat.completed_attack_id
        {
            combat.powers[p as usize].vars[0] = 0;
            combat.powers[p as usize].vars[1] = 0;
            combat.modify_power_instance(p, -1, None, None);
        }
    }),
    // GigantificationPower.BeforeAttack binds the first qualifying command.
    // The command id identifies it until the matching AfterAttack.
    before_attack: Some(|combat, p, owner, _, props, card| {
        if props.is_powered_attack() && card.is_some_and(|k|
            combat.cards[k as usize].owner == owner && combat.cards[k as usize].card_type == CardType::Attack)
            && combat.powers[p as usize].vars[0] == 0
        {
            combat.powers[p as usize].vars[0] = combat.attack_stack.last().unwrap().id;
            combat.powers[p as usize].vars[1] = card.unwrap() as i32 + 1;
        }
    }),
    // GigantificationPower.ModifyDamageMultiplicative ignores target/dealer:
    // the source card's OWNER determines qualification, including Osty attacks.
    damage_multiplicative: Some(|combat, p, owner, _, _, props, source_card, _| {
        if props.is_powered_attack() && source_card.is_some_and(|k|
            combat.cards[k as usize].owner == owner
                && (combat.powers[p as usize].vars[0] == 0
                    || combat.powers[p as usize].vars[1] == k as i32 + 1))
        { 3.0 } else { 1.0 }
    }),
    untargeted_mul: Untargeted::Query,
    ..DEFAULT
};
