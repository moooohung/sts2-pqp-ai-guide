use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, _| match hook {
        Hook::BeforeCombatStart if combat.run.relics[r].counter < 1 => {
            combat.run.relics[r].counter += 1;
            // Models/Relics/TeaOfDiscourtesy.cs:56 BeforeCombatStart: Owner's Draw pile.
            for _ in 0..2 {
                let _ = combat.create_card_in_pile_by_player(owner, CardId::Dazed, false, PileKind::Draw, PilePos::Random);
            }
            combat.run.relics[r].enabled = false;
        },
        _ => {},
    },
    ..DEFAULT
};
