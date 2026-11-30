use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Models/Relics/UndyingSigil.cs:22: incoming powered attack from
    // another creature whose current HP is at most its Doom amount.
    damage_multiplicative: |combat, _, owner, dealer, target, props, _| if target == Some(owner) && props.is_powered_attack() && dealer.is_some_and(|d| d != owner && combat.cr(d).hp <= combat.power_amount(d, PowerId::Doom)) { 0.5 } else { 1.0 },
    ..DEFAULT
};
