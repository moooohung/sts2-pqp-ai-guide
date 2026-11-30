use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeHandDraw if combat.players[owner].turn_number <= 1 => {
            // Models/Relics/NinjaScroll.cs:23 -> Cards/Shiv.cs:88:
            // create the whole batch first; creator defaults to Owner.
            let cards: Vec<_> = (0..3).filter_map(|_| combat.new_card(owner, CardId::Shiv, false)).collect();
            for k in cards { combat.add_generated_card(k, PileKind::Hand, PilePos::Bottom, true); }
        },
        _ => {},
    },
    ..DEFAULT
};
