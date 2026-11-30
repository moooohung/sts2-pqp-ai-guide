use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeHandDraw if combat.players[owner].turn_number == 1 => {
            // BlessedAntler.cs:45-55: create the whole batch before adding
            // each generated card to Owner's Draw at a random position.
            // Frozen r7 relics/shop_event.py:1106 BlessedAntler instead uses
            // round_number == 1; C# does not repeat on a round-one extra turn.
            let mut cards = Vec::new();
            for _ in 0..3 {
                if let Some(k) = combat.new_card(owner, CardId::Dazed, false) { cards.push(k); }
            }
            for k in cards {
                combat.add_generated_card_by(k, PileKind::Draw, PilePos::Random, Some(owner));
            }
        },
        _ => {},
    },
    // Models/Relics/SpikedGauntlets.cs:18: owner-only energy.
    max_energy: |_, _, _, energy| energy + 1,
    ..DEFAULT
};
