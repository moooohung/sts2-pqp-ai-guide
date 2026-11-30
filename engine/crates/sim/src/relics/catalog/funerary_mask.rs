use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // FuneraryMask.cs creates Souls in BeforeHandDraw, not r7's side-start hook.
    mask: Mask::replace(&[Hook::AfterSideTurnStart], &[Hook::BeforeHandDraw]),
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeHandDraw if combat.players[owner].turn_number == 1 => {
            // Models/Relics/FuneraryMask.cs BeforeHandDraw: three Soul cards
            // at random Draw positions BEFORE the first owner's hand draw.
            for _ in 0..3 {
                combat.create_card_in_pile_by_player(owner, CardId::Soul, false, PileKind::Draw, PilePos::Random);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
