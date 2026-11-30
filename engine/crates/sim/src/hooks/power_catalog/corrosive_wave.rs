use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    character_after_turn_end: Some(families::corrosive_wave_character_after_turn_end),
    // powers/remaining_a.py:746-758
    on_card_drawn: Some(|combat, p, owner, k| {
        let amount = combat.pw_amount(p);
        if combat.cards[k as usize].owner != owner {
            return;
        }
        for e in combat.hittable_enemies() {
            combat.apply_power_from(e, PowerId::Poison, amount, Some(owner), None);
        }
    }),
    ..DEFAULT
};
