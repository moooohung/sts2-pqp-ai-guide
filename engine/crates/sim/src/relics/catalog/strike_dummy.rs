use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    damage_additive: |combat, owner, dealer, props, card| {
        // StrikeDummy.cs ModifyDamageAdditive: Strike tag + powered attack;
        // the source's card type is deliberately not constrained.
        let Some(k) = card else { return 0; };
        let c = &combat.cards[k as usize];
        if (dealer == Some(owner) || c.owner == owner)
            && c.has_tag(CardTag::Strike)
            && props.is_powered_attack()
        {
            3
        } else {
            0
        }
    },
    ..DEFAULT
};
