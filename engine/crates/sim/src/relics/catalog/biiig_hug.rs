use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    shuffle: Some(|combat, _, owner| {
        let _ = combat.create_card_in_pile_by_player(owner, CardId::Soot, false, PileKind::Draw, PilePos::Random);
    }),
    ..DEFAULT
};
