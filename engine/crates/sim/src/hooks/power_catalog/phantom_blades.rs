use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/card_play_effects.py:488-492
    after_card_played: Some(|combat, _, owner, k| {
        if combat.cards[k as usize].owner == owner && combat.cards[k as usize].has_tag(CardTag::Shiv) {
            combat.set_power_private_int(owner, PowerId::PhantomBlades, 0, 1);
        }
    }),
    // powers/card_play_effects.py:446-465
    after_power_amount_changed: Some(|_, _, _, _, _, _, _, _| {
        // Keywords are queried dynamically, not persisted on card instances.
    }),
    // powers/card_play_effects.py:494-498
    before_side_turn_start: Some(|combat, _, owner, side| {
        if side == combat.cr(owner).side {
            combat.set_power_private_int(owner, PowerId::PhantomBlades, 0, 0);
        }
    }),
    // powers/card_play_effects.py:467-486
    damage_additive: Some(|combat, p, owner, dealer, _, props, source_card, _, _| {
        let amount = combat.pw_amount(p);
        let active_shiv = source_card.is_some_and(|k| combat.cards[k as usize].has_tag(CardTag::Shiv));
        let shiv_done = combat.hist.played_this_turn.iter().any(|&(actor, k)| {
            actor == owner && combat.cards[k as usize].has_tag(CardTag::Shiv)
        });
        if dealer == Some(owner)
            && props.is_powered_attack()
            && combat.power_private_int(owner, PowerId::PhantomBlades, 0) == 0
            && !shiv_done
            && active_shiv
        {
            amount
        } else {
            0
        }
    }),
    untargeted_add: Some(query_untargeted_add),
    ..DEFAULT
};
