use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeCardPlayed => {
            // PenNib.cs BeforeCardPlayed / NotifyAttackPlayed: saved modulo
            // counter and the exact AttackToDouble instance.
            if let Ev::Card(k) = ev
                && combat.cards[k as usize].owner == owner
                && combat.cards[k as usize].card_type == CardType::Attack
            {
                combat.run.relics[r].counter = (combat.run.relics[r].counter + 1) % 10;
                if combat.run.relics[r].counter == 0 { combat.run.relics[r].card = Some(k); }
            }
        },
        Hook::AfterCardPlayed => {
            if let Ev::Card(k) = ev && combat.run.relics[r].card == Some(k) {
                combat.run.relics[r].card = None;
            }
        },
        _ => {},
    },
    damage_multiplicative: |combat, r, owner, dealer, _, props, card| {
        // PenNib.cs ModifyDamageMultiplicative: Owner.Creature or
        // Owner.Osty; preview the tenth attack only outside the Play pile.
        let Some(k) = card else { return 1.0; };
        let owned_dealer = dealer.is_some_and(|d| d == owner ||
            (combat.cr(d).monster_id == "OSTY" && combat.cr(d).pet_owner == Some(owner)));
        if !owned_dealer || !props.is_powered_attack() { return 1.0; }
        let doubled = match combat.run.relics[r].card {
            Some(trigger) => trigger == k,
            None => combat.run.relics[r].counter == 9 && combat.card_pile(k) != PileKind::Play,
        };
        if doubled { 2.0 } else { 1.0 }
    },
    ..DEFAULT
};
