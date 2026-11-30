use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, _, hook, ev| match hook {
        Hook::BeforeTurnEnd => {
            if ev.is_player_side() { before_side_turn_end(combat, r, &combat.fool_participants(Side::Player)); }
        },
        _ => {},
    },
    ..DEFAULT
};

fn before_side_turn_end(c: &mut Combat, index: usize, participants: &[CId]) {
    let relic = &c.run.relics[index];
    let owner = relic.owner;
    if !participants.contains(&owner) { return; }
    let count = c.players[owner].hand.len() as i32;
    if count == 0 { return; }
    let targets = c.hittable_enemies();
    if targets.is_empty() { return; }
    let target = targets[c.run.rngs.combat_targets.choice_index(targets.len())];
    c.deal_damage(Some(owner), target, count, Props::UNPOWERED);
}
