use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        // Vambrace.cs BeforeCombatStart/AfterCombatEnd clear both fields.
        Hook::BeforeCombatStart | Hook::AfterCombatEnd => {
            combat.run.relics[r].flag1 = false;
            combat.run.relics[r].card = None;
        },
        Hook::AfterCardPlayed => {
            if let Ev::Card(k) = ev
                && combat.cards[k as usize].owner == owner
                && combat.run.relics[r].card == Some(k)
            {
                combat.run.relics[r].flag1 = true;
            }
        },
        _ => {},
    },
    after_modifying_block: |combat, r, card| combat.run.relics[r].card = card,
    block_multiplicative: |combat, r, owner, props, card| {
        // Vambrace.cs ModifyBlockMultiplicative checks cardSource.Owner,
        // not the block recipient (ally-targeted cards qualify too).
        if combat.run.relics[r].card.is_some() && combat.run.relics[r].card != card {
            return 1.0;
        }
        if card.is_some_and(|k| combat.cards[k as usize].owner == owner)
            && !combat.run.relics[r].flag1
            && card.is_some()
            && props.is_card_or_monster_move()
        {
            2.0
        } else {
            1.0
        }
    },
    ..DEFAULT
};
