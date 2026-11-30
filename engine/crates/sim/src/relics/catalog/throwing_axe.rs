use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, _, hook, _| match hook {
        Hook::BeforeCombatStart | Hook::AfterCombatEnd => {
            combat.run.relics[r].flag1 = false;
        },
        _ => {},
    },
    play_count: |c, r, owner, k, count| if ready(c, r, owner, k) { count + 1 } else { count },
    after_play_count: |c, r, owner, k| { if ready(c, r, owner, k) { c.run.relics[r].flag1 = true; } },
    ..DEFAULT
};

fn ready(c: &Combat, r: usize, owner: CId, k: KRef) -> bool {
    c.cards[k as usize].owner == owner && !c.run.relics[r].flag1
}
