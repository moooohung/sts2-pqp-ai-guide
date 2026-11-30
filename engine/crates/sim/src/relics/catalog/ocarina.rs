use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, _, hook, ev| match (hook, ev) {
        (Hook::BeforeHandDraw, Ev::Creature(player)) => before_hand_draw(combat, r, player),
        _ => combat.unported("Fool relic hook"),
    },
    ..DEFAULT
};

fn before_hand_draw(c: &mut Combat, index: usize, player: CId) {
    let relic = &c.run.relics[index];
    let owner = relic.owner;
    if player != owner || c.players[owner].turn_number > 1 { return; }
    let pool = crate::fool::potions::melody_pool(c, owner, None);
    let cards = c.generate_pool_cards(owner, &pool, 1, true);
    c.add_generated_card_batch_by(&cards, PileKind::Hand, crate::combat::PilePos::Bottom, Some(owner));
}
