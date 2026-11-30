use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, _, hook, ev| match hook {
        Hook::AfterDamageGiven => {
            if let Ev::Damage { dealer, total_damage, props, .. } = ev {
                after_damage_given(combat, r, dealer, total_damage, props);
            }
        },
        _ => {},
    },
    ..DEFAULT
};

fn after_damage_given(c: &mut Combat, index: usize, dealer: Option<CId>,
    total_damage: i32, props: Props) {
    let relic = &c.run.relics[index];
    let owner = relic.owner;
    if props.is_powered_attack()
        && dealer.is_some() && (dealer == Some(owner) || dealer == c.osty(owner))
        && total_damage >= 30 {
        c.apply_power_to(owner, PowerId::Strength, 2, None);
    }
}
