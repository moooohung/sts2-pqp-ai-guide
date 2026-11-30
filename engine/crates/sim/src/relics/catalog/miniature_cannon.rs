use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    damage_additive: |combat, owner, dealer, props, card| {
        // MiniatureCannon.ModifyDamageAdditive requires an upgraded source
        // and (dealer == Owner.Creature OR cardSource.Owner == Owner).
        // IsPoweredAttack is the sole type constraint; card type is not.
        let Some(k) = card else { return 0; };
        let c = &combat.cards[k as usize];
        if (dealer == Some(owner) || c.owner == owner)
            && c.upgraded
            && props.is_powered_attack()
        { 3 } else { 0 }
    },
    ..DEFAULT
};
