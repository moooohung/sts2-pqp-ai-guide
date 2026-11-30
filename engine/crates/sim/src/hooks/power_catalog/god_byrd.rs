use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // GodByrdPower.cs:21-35: AmountOnTurnStart gate, current Amount damage, then remove.
    after_player_turn_start: Some(|combat, p, owner, turn_owner| {
        let power = &combat.powers[p as usize];
        let (snapshot, amount) = (power.vars[0], power.amount);
        if god_byrd_turn_start(combat, owner, turn_owner, snapshot, amount)
            && combat.cr(owner).powers.contains(&p) {
            combat.remove_power(owner, p);
        }
    }),
    ..DEFAULT
};

fn god_byrd_turn_start(c: &mut Combat, owner: CId, player: CId,
    amount_on_turn_start: i32, current_amount: i32) -> bool {
    if player != owner || amount_on_turn_start == 0 { return false; }
    for enemy in c.hittable_enemies() {
        c.deal_damage(Some(owner), enemy, current_amount, Props::UNPOWERED);
    }
    true
}
