use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeCombatStart => { combat.summon_wuppy(owner, r); },
        Hook::AfterCurrentHpChanged => {
            // Wuppy.cs:142-150: the relic mirrors its own combat Wuppy's HP.
            if let Ev::HpChanged { creature, .. } = ev && combat.wuppy(owner) == Some(creature) {
                combat.run.relics[r].counter = combat.cr(creature).hp;
                combat.run.relics[r].flag2 = true;
            }
        },
        _ => {},
    },
    ..DEFAULT
};

pub(crate) fn initialize_wuppy(relic: &mut crate::relic::Relic) {
    if relic.counter2 == 0 { relic.counter2 = 60; }
    if !relic.flag2 { relic.counter = relic.counter2; relic.flag2 = true; }
}
