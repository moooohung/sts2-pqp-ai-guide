//! A monster that dies during its own move, and Plow breaking under temporary Strength.
use super::*;
use super::engine_tests::combat;
use crate::rng::Rng;

#[test]
fn monster_killed_by_thorns_mid_move_keeps_its_strength_for_the_rest_of_the_attack() {
    // Original DLL, 2 seats, seed 30475042614834: Fogmog (1 HP, Strength 3) attacks both
    // players; seat 0's Thorns kills it on the first hit. CreatureCmd.KillWithoutCheckingWinCondition
    // keeps a monster that IsPerformingMove in CombatState, and EyeWithTeeth's IllusionPower
    // keeps the non-debuff Strength, so seat 1 still takes the Strength-boosted hit.
    let mut c = combat();
    c.setup_encounter("CORPSE_SLUGS_NORMAL", &mut Rng::new(1));
    assert!(c.enemies.len() >= 2);
    let (attacker, illusion) = (c.enemies[0], c.enemies[1]);
    c.apply_power_to(attacker, PowerId::Strength, 3, Some(attacker));
    c.apply_power_to(illusion, PowerId::Illusion, 1, Some(illusion));
    c.cr_mut(attacker).hp = 1;
    c.apply_power_to(0, PowerId::Thorns, 3, Some(0));
    let hp: Vec<i32> = (0..c.players.len() as CId).map(|p| c.cr(p).hp).collect();
    c.cr_mut(attacker).ai.as_mut().unwrap().performing_move = true;
    c.monster_attack_players(attacker, 10, 1);
    assert!(c.cr(attacker).is_dead());
    for p in 0..c.players.len() as CId {
        assert_eq!(c.cr(p).hp, hp[p as usize] - 13, "seat {p}");
    }
    c.flush_pending_attack();
    assert!(c.enemies.contains(&attacker), "removed only when the move ends");
    c.end_enemy_move(attacker);
    assert!(!c.enemies.contains(&attacker));
    assert!(c.fault.is_none(), "{:?}", c.fault);
}

#[test]
fn attacker_killed_mid_attack_keeps_its_powers_until_the_attack_command_ends() {
    // AttackCommand.Execute (0.114.0) sets IsAttacking, so KillWithoutCheckingWinCondition
    // keeps the dead attacker's powers (no Illusion needed) and in CombatState; the
    // command's tail removes it after AfterAttack, where Painful Stabs still adds Wounds.
    let mut c = combat();
    c.setup_encounter("CORPSE_SLUGS_NORMAL", &mut Rng::new(1));
    let attacker = c.enemies[0];
    c.apply_power_to(attacker, PowerId::Strength, 3, Some(attacker));
    c.apply_power_to(attacker, PowerId::PainfulStabs, 1, Some(attacker));
    c.cr_mut(attacker).hp = 1;
    c.apply_power_to(0, PowerId::Thorns, 3, Some(0));
    let seats = c.players.len() as CId;
    assert!(seats >= 2);
    let hp: Vec<i32> = (0..seats).map(|p| c.cr(p).hp).collect();
    let discard: Vec<usize> = (0..seats).map(|p| c.players[p].discard.len()).collect();
    c.monster_attack_players(attacker, 10, 1);
    c.flush_pending_attack();
    assert!(c.cr(attacker).is_dead());
    for p in 0..seats {
        assert_eq!(c.cr(p).hp, hp[p as usize] - 13, "seat {p}");
        assert_eq!(c.players[p].discard.len(), discard[p as usize] + 1, "seat {p} Wound");
    }
    assert!(!c.enemies.contains(&attacker), "removed when the attack command ends");
    assert!(c.cr(attacker).power_list().is_empty());
    assert!(c.fault.is_none(), "{:?}", c.fault);
}

#[test]
fn attacker_killed_in_its_nested_attack_loses_its_powers_when_the_inner_command_ends() {
    // AttackCommand.Execute (0.114.0) finishes the death of an attacker that died during it
    // (not dead at its start, not performing a move) without checking IsAttacking, so the
    // inner command's tail removes the attacker while the outer command is still running.
    let mut c = combat();
    c.setup_encounter("CORPSE_SLUGS_NORMAL", &mut Rng::new(1));
    let attacker = c.enemies[0];
    c.apply_power_to(attacker, PowerId::Strength, 3, Some(attacker));
    c.cr_mut(attacker).hp = 1;
    c.apply_power_to(0, PowerId::Thorns, 3, Some(0));
    c.begin_attack(Some(attacker), None, Props::MOVE, None);
    c.in_attack_scope(|c| {
        c.monster_attack_players(attacker, 10, 1);
        assert!(c.cr(attacker).is_dead());
        assert!(!c.cr(attacker).power_list().is_empty(), "kept while the inner command runs");
        c.flush_pending_attack();
    });
    assert_eq!(c.attack_stack.len(), 1, "the outer command is still running");
    assert!(c.cr(attacker).power_list().is_empty(), "removed at the inner command's tail");
    assert!(!c.enemies.contains(&attacker));
    c.flush_pending_attack();
    assert!(c.attack_stack.is_empty());
    assert!(c.fault.is_none(), "{:?}", c.fault);
}

#[test]
fn outer_attack_command_removes_powers_that_survived_the_inner_ones_cleanup() {
    // AttackCommand.Execute's tail runs RemoveAllPowersAfterDeath again for the outer
    // command, though the inner one already took the attacker out of CombatState.
    let mut c = combat();
    c.setup_encounter("CORPSE_SLUGS_NORMAL", &mut Rng::new(1));
    let (attacker, illusion) = (c.enemies[0], c.enemies[1]);
    c.apply_power_to(attacker, PowerId::Strength, 3, Some(attacker));
    c.apply_power_to(illusion, PowerId::Illusion, 1, Some(illusion));
    c.cr_mut(attacker).hp = 1;
    c.apply_power_to(0, PowerId::Thorns, 3, Some(0));
    c.begin_attack(Some(attacker), None, Props::MOVE, None);
    c.in_attack_scope(|c| {
        c.monster_attack_players(attacker, 10, 1);
        c.flush_pending_attack();
    });
    assert!(!c.enemies.contains(&attacker));
    assert!(c.has_power(attacker, PowerId::Strength), "Illusion keeps it at the inner tail");
    let p = c.find_power(illusion, PowerId::Illusion).unwrap();
    c.remove_power(illusion, p);
    c.flush_pending_attack();
    assert!(!c.has_power(attacker, PowerId::Strength), "removed at the outer tail");
    assert!(c.fault.is_none(), "{:?}", c.fault);
}

#[test]
fn attack_command_tail_cleans_up_an_attacker_at_zero_hp_without_a_kill() {
    // AttackCommand.Execute checks only `attacker.IsDead` (no completed Kill required).
    let mut c = combat();
    c.setup_encounter("CORPSE_SLUGS_NORMAL", &mut Rng::new(1));
    let attacker = c.enemies[0];
    c.apply_power_to(attacker, PowerId::Strength, 3, Some(attacker));
    c.begin_attack(Some(attacker), None, Props::MOVE, None);
    c.cr_mut(attacker).hp = 0;
    c.flush_pending_attack();
    assert!(c.cr(attacker).power_list().is_empty());
    assert!(!c.enemies.contains(&attacker));
    assert!(c.fault.is_none(), "{:?}", c.fault);
}

#[test]
fn plow_break_removes_temporary_strength_with_strength() {
    // Original DLL, 2 seats, seed 37441353888823: Kingly Kick takes Ceremonial Beast under
    // its Plow while Crush Under is on it. PlowPower.AfterDamageReceived removes every
    // TemporaryStrengthPower instance, then Strength, then stuns, then removes Plow.
    let mut c = combat();
    c.setup_encounter("CEREMONIAL_BEAST_BOSS", &mut Rng::new(1));
    let beast = c.enemies[0];
    c.cr_mut(beast).hp = 100;
    c.apply_power_to(beast, PowerId::Plow, 95, Some(beast));
    c.apply_power_to(beast, PowerId::Strength, 4, Some(beast));
    c.apply_power_to(beast, PowerId::CrushUnder, 2, Some(0));
    assert_eq!(c.power_amount(beast, PowerId::Strength), 2);
    c.deal_damage(Some(0), beast, 10, Props::MOVE);
    for id in [PowerId::CrushUnder, PowerId::Strength, PowerId::Plow] {
        assert!(!c.has_power(beast, id), "{id:?}");
    }
    assert!(c.fault.is_none(), "{:?}", c.fault);
}
