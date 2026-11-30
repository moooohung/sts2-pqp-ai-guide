use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::AfterCardPlayed => {
            // IronClub.CardsPlayed is saved across combats, including a
            // terminal card; the draw alone requires IsInProgress.
            if let Ev::Card(k) = ev && combat.cards[k as usize].owner == owner {
                combat.run.relics[r].counter += 1;
                if !combat.is_over && combat.run.relics[r].counter % 4 == 0 {
                    // IronClub.cs:82-94 ends with awaited Draw; the hook
                    // cursor and PendingPlay keep later listeners/result parked.
                    combat.draw_cards_for_branch(owner, 1);
                }
            }
        },
        _ => {},
    },
    ..DEFAULT
};
