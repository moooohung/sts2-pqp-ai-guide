use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    damage_additive: |combat, owner, _, props, card| {
        let Some(k) = card else { return 0; };
        let c = &combat.cards[k as usize];
        // MysticLighter.ModifyDamageAdditive: only source ownership,
        // enchantment and IsPoweredAttack, regardless of card Type/dealer.
        // Deliberate r7 divergence: sts2_env/relics/shop_event.py:523-540
        // additionally requires CardType.ATTACK and accepts dealer ownership.
        if c.owner == owner
            && !c.enchantments.is_empty()
            && props.is_powered_attack()
        { 9 } else { 0 }
    },
    ..DEFAULT
};
