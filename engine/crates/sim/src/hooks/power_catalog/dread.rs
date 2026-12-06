use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    before_hand_draw: Some(|c, p, owner, turn_owner| {
        if c.powers[p as usize].id != PowerId::AeonglassDominion || owner != turn_owner {
            return;
        }
        let _ = c.create_card_in_pile(owner, CardId::Wither, false, PileKind::Draw, PilePos::Top);
    }),
    after_player_turn_start: Some(|c, p, owner, turn_owner| {
        if c.powers[p as usize].id != PowerId::YouAreMine
            || owner != turn_owner
            || c.players[owner].turn_number < 2
        {
            return;
        }
        let amount = c.powers[p as usize].amount;
        c.apply_power_to(owner, PowerId::Weak, amount, None);
        c.apply_power_to(owner, PowerId::Vulnerable, amount, None);
        c.apply_power_to(owner, PowerId::Frail, amount, None);
        if c.cr(owner).powers.contains(&p) {
            c.remove_power(owner, p);
        }
    }),
    after_turn_end: Some(|c, p, owner, side| {
        if c.powers[p as usize].id == PowerId::LagavulinMatriarchDominion
            && side == Side::Player
            && c.is_player_taking_turn(owner)
        {
            let amount = c.powers[p as usize].amount;
            c.apply_power_to(owner, PowerId::Strength, -amount, None);
            c.apply_power_to(owner, PowerId::Dexterity, -amount, None);
            if c.cr(owner).powers.contains(&p) {
                c.remove_power(owner, p);
            }
        }
    }),
    after_turn_end_late: Some(|c, p, owner, side| {
        if c.powers[p as usize].id == PowerId::InsatiableDominion
            && side == Side::Player
            && c.is_player_taking_turn(owner)
        {
            let amount = 2 + c.players[owner].turn_number;
            c.deal_damage(None, owner, amount, Props::UNPOWERED);
        }
    }),
    ..DEFAULT
};
