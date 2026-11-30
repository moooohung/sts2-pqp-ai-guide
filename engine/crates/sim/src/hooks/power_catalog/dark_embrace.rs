use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_card_exhausted: Some(|combat, p, owner, k, exhausted_by_ethereal| {
        if combat.cards[k as usize].owner != owner {
            return;
        }
        if exhausted_by_ethereal {
            let count = combat.power_private_int(owner, PowerId::DarkEmbrace, 0) + 1;
            combat.set_power_private_int(owner, PowerId::DarkEmbrace, 0, count);
        } else {
            let amount = combat.powers[p as usize].amount;
            combat.draw_cards(owner, amount, false);
        }
    }),
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == Side::Player {
            let exhausted = combat.power_private_int(owner, PowerId::DarkEmbrace, 0);
            if exhausted > 0 {
                let draw = combat.powers[p as usize].amount * exhausted;
                combat.set_power_private_int(owner, PowerId::DarkEmbrace, 0, 0);
                combat.draw_cards(owner, draw, false);
            }
        }
    }),
    on_removed: Some(|combat, _, owner| {
        combat.set_power_private_int(owner, PowerId::DarkEmbrace, 0, 0)
    }),
    ..DEFAULT
};
