use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    damage_additive: |combat, owner, dealer, props, card| {
        // FakeStrikeDummy.cs ModifyDamageAdditive: dealer OR card Owner
        // belongs to this relic, Strike tag, powered attacks only.
        let Some(k) = card else { return 0; };
        let c = &combat.cards[k as usize];
        if (dealer == Some(owner) || c.owner == owner)
            && c.has_tag(CardTag::Strike)
            && props.is_powered_attack()
        { 1 } else { 0 }
    },
    ..DEFAULT
};
