use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/monster.py:1180-1211 SurroundedPower.before_card_played.
    before_card_played: Some(|combat, _, owner, k| {
        if combat.cards[k as usize].owner != owner {
            return;
        }
        let target = combat.pending_play.last().and_then(|frame| frame.target);
        combat.power_surrounded_face_target(owner, target);
    }),
    // powers/monster.py:1213-1220 SurroundedPower.before_potion_used. The potion
    // fire site exposes its resolved target through Combat::active_target.
    before_potion_used: Some(|combat, _, owner| combat.power_surrounded_face_target(owner, combat.active_target)),
    // powers/monster.py:1188-1206 SurroundedPower.modify_damage_multiplicative.
    damage_multiplicative: Some(|combat, _, owner, dealer, target, _, _, _| {
        if target != Some(owner) {
            return 1.0;
        }
        let Some(dealer) = dealer else { return 1.0 };
        let facing_left = combat.power_private_int(owner, PowerId::Surrounded, 0) != 0;
        let from_behind = if facing_left {
            combat.has_power(dealer, PowerId::BackAttackRight)
        } else {
            combat.has_power(dealer, PowerId::BackAttackLeft)
        };
        if from_behind { 1.5 } else { 1.0 }
    }),
    untargeted_mul: Untargeted::Neutral,
    ..DEFAULT
};

impl Combat {
    pub(in crate::hooks) fn power_surrounded_face_target(&mut self, owner: CId, target: Option<CId>) {
        let Some(target) = target else { return };
        if self.has_power(target, PowerId::BackAttackLeft) {
            self.set_power_private_int(owner, PowerId::Surrounded, 0, 1);
        } else if self.has_power(target, PowerId::BackAttackRight) {
            self.set_power_private_int(owner, PowerId::Surrounded, 0, 0);
        }
    }
}
