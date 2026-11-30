use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_card_played: Some(|combat, p, owner, k| {
        // powers/monster.py:1676-1691; C# WitheringPresencePower.AfterCardPlayed: only a
        // card of this instance's Target player counts; the Wither goes to that player.
        let player = combat.cards[k as usize].owner;
        if combat.powers[p as usize].target != Some(player) {
            return;
        }
        let mut left = combat.powers[p as usize].vars[0];
        if left <= 0 {
            left = 6;
        }
        left -= 1;
        if left <= 0 {
            if let Some(g) = combat.new_card(player, CardId::Wither, false) {
                combat.add_generated_card(g, PileKind::Hand, PilePos::None, false);
            }
            left = 6;
        }
        combat.powers[p as usize].vars[0] = left;
    }),
    ..DEFAULT
};
