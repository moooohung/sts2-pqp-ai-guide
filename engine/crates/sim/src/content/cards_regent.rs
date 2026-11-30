//! Every Regent card (r7 `cards/regent.py`) and the Regent tokens (`cards/status.py`: Sovereign
//! Blade, Minion Strike / Sacrifice / Dive Bomb, Debris), on the shared `kit` helpers and the
//! star/forge engine (`crate::regent`). Prism, Kaleidoscope and similar relics put these into
//! Ironclad runs. SOLAR_STRIKE stays in `cards_colorless.rs`.

use super::kit::*;
use crate::card::{CId, KRef};
use crate::choice::{ChoiceSrc, Resolver};
use crate::combat::{Combat, PileKind, PilePos, MAX_HAND_SIZE};
use crate::hooks::Ev;
use crate::tables::*;
use arrayvec::ArrayVec;
use smallvec::SmallVec;

#[cfg(test)]
mod bombardment_tests {
    use super::*;
    use crate::run::{RunManager,RunOptions};
    #[test]
    fn exhausted_bombardment_autoplays_after_every_players_hand_draw() {
        // CombatManager.StartTurn runs every SetupPlayerTurn (hand draw) before any
        // RunAutoPrePlayPhase, where Bombardment.AfterAutoPrePlayPhaseEnteredEarly
        // autoplays it from Exhaust; its lethal hit cannot skip its owner's draw.
        let run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
        let mut c=Combat::new(run,1);
        c.add_player(80,80,3,0,&[]);
        c.setup_encounter("SLUDGE_SPINNER_WEAK",&mut crate::rng::Rng::new(1));
        c.start_combat();
        for seat in 0..2 {
            for _ in 0..5 {
                let k=c.new_card(seat,CardId::StrikeRegent,false).unwrap();
                c.players[seat].draw.push(k);
            }
        }
        let bombardment=c.new_card(1,CardId::Bombardment,false).unwrap();
        c.players[1].exhaust.push(bombardment);
        let enemy=c.enemies[0];
        c.cr_mut(enemy).hp=5;
        let drawn=[c.hist.drawn_by_owner_combat[0],c.hist.drawn_by_owner_combat[1]];
        c.end_player_turn();
        assert!(c.hist.play_start_cards.contains(&bombardment));
        assert!(c.cr(enemy).is_dead());
        assert_eq!(c.hist.drawn_by_owner_combat[0]-drawn[0],5);
        assert_eq!(c.hist.drawn_by_owner_combat[1]-drawn[1],5);
    }

    #[test]
    fn early_autoplay_choice_suspends_the_next_exhausted_bombardment() {
        // Hook.cs:720-726 awaits each AfterAutoPrePlayPhaseEnteredEarly callback.
        // The first Bombardment's Swift draw (Swift.cs:20) reshuffles, and
        // StratagemPower.AfterShuffle (StratagemPower.cs:24) awaits a draw-pile
        // choice; the second Bombardment (Bombardment.cs:44-49) plays only after it.
        for mode in [crate::combat::ChoiceScheduling::Live,crate::combat::ChoiceScheduling::Sequential] {
            let run=RunManager::new(7,RunOptions{choice_scheduling:mode,..RunOptions::default()}).run_ctx().clone();
            let mut c=Combat::new(run,1);
            c.add_player(80,80,3,0,&[]);
            c.setup_encounter("SLUDGE_SPINNER_WEAK",&mut crate::rng::Rng::new(1));
            c.start_combat();
            let enemy=c.enemies[0];
            c.cr_mut(enemy).hp=500;c.cr_mut(enemy).max_hp=500;
            for seat in 0..2 {
                for _ in 0..5 {
                    let k=c.new_card(seat,CardId::StrikeRegent,false).unwrap();
                    c.players[seat].draw.push(k);
                }
            }
            for _ in 0..3 {
                let k=c.new_card(1,CardId::DefendRegent,false).unwrap();
                c.players[1].discard.push(k);
            }
            let first=c.new_card(1,CardId::Bombardment,false).unwrap();
            c.cards[first as usize].enchantments.push((crate::identity::EnchantmentId::Swift,1));
            let second=c.new_card(1,CardId::Bombardment,false).unwrap();
            c.players[1].exhaust.push(first);c.players[1].exhaust.push(second);
            c.apply_power_to(1,PowerId::Stratagem,1,Some(1));
            c.end_player_turn();
            assert!(c.fault.is_none(),"{mode:?} {:?}",c.fault);
            assert!(c.hist.play_start_cards.contains(&first),"{mode:?}");
            assert!(c.activate_choice_for_player(1),"{mode:?}: Stratagem choice open");
            assert!(!c.hist.play_start_cards.contains(&second),"{mode:?}: second Bombardment awaited the choice");
            let selected=c.choice_options[0];
            assert!(c.resolve_pending_choice(Some(0)));
            if c.pending_choice.as_ref().is_some_and(|p|p.player==1) {assert!(c.resolve_pending_choice(None));}
            assert!(c.fault.is_none(),"{mode:?} {:?}",c.fault);
            assert!(c.players[1].hand.contains(&selected));
            let at=|k|c.hist.play_start_cards.iter().position(|&q|q==k);
            assert!(at(first)<at(second)&&at(second).is_some(),"{mode:?}: second Bombardment resumes after the choice");
        }
    }
}

#[cfg(test)]
mod astral_pulse_tests {
    use super::*;
    use crate::run::{RunManager,RunOptions};
    #[test]
    fn original_two_hits_apply_strength_and_block_per_hit_on_every_enemy() {
        for upgraded in [false,true] {
            let run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
            let mut c=Combat::new(run,1);
            c.add_player(80,80,3,0,&[]);
            c.setup_encounter("CORPSE_SLUGS_NORMAL",&mut crate::rng::Rng::new(7));
            let enemies=c.hittable_enemies();
            assert!(!enemies.is_empty());
            for &enemy in &enemies {
                c.cr_mut(enemy).hp=100;
                c.cr_mut(enemy).max_hp=100;
                c.cr_mut(enemy).block=5;
            }
            c.apply_power_to(0,PowerId::Strength,2,None);
            let k=c.new_card(0,CardId::AstralPulse,upgraded).unwrap();
            assert!(play(&mut c,k,None));
            let hit=if upgraded {10}else{8}; // C# 6 (+2 upgraded), plus Strength.
            for enemy in enemies {
                assert_eq!(c.cr(enemy).hp,100-(2*hit-5));
                assert_eq!(c.cr(enemy).block,0);
            }
        }
    }
}

#[cfg(test)]
mod beat_into_shape_tests {
    use super::*;
    use crate::run::{RunManager,RunOptions};
    #[test]
    fn forge_counts_a_nested_hit_on_the_target_during_the_attack() {
        // BeatIntoShape.cs:41-43: after the awaited attack, Forge 5 + 5 x this turn's powered
        // hits by the owner on the target, minus 5 x this command's Results. The hit's
        // FlameBarrierPower recoil costs the player HP, CentennialPuzzle draws, and
        // HellraiserPower auto-plays the drawn Strike at the same target inside the attack:
        // two hits in the history, one of them this command's, so Forge 10.
        let mut run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
        run.relics.clear();
        let mut c=Combat::new(run,1);
        c.setup_encounter("SLUDGE_SPINNER_WEAK",&mut crate::rng::Rng::new(1));
        c.start_combat();
        c.run.relics.push(crate::relic::Relic::new(RelicId::CentennialPuzzle));
        let enemy=c.enemies[0];
        c.cr_mut(enemy).hp=100;c.cr_mut(enemy).max_hp=100;c.cr_mut(enemy).block=0;
        c.apply_power_to(enemy,PowerId::FlameBarrier,4,Some(enemy));
        c.apply_power_to(0,PowerId::Hellraiser,1,Some(0));
        c.players[0].energy=3;
        c.players[0].hand.clear();c.players[0].draw.clear();c.players[0].discard.clear();
        let strike=c.new_card(0,CardId::StrikeRegent,false).unwrap();c.players[0].draw.push(strike);
        for _ in 0..2 {
            let d=c.new_card(0,CardId::DefendRegent,false).unwrap();c.players[0].draw.push(d);
        }
        let blade=c.new_card(0,CardId::SovereignBlade,false).unwrap();c.players[0].hand.push(blade);
        let beat=c.new_card(0,CardId::BeatIntoShape,false).unwrap();c.players[0].hand.push(beat);
        let blade_damage=c.cards[blade as usize].damage.unwrap();
        assert!(c.play_card(0,1,Some(0)));
        assert!(c.fault.is_none(),"{:?}",c.fault);
        assert!(c.players[0].discard.contains(&strike),"Hellraiser auto-played the Strike");
        assert_eq!(c.hist.powered_hits_this_turn(0,enemy),2);
        assert_eq!(c.cards[blade as usize].damage,Some(blade_damage+10));
    }
}

#[cfg(test)]
mod sovereign_blade_parry_tests {
    use super::*;
    use crate::run::{RunManager,RunOptions};
    #[test]
    fn parry_block_is_gained_in_on_play_through_the_powered_block_pipeline() {
        // SovereignBlade.cs:157-160: OnPlay gains CalculatedBlock (0 + 1 x ParryPower,
        // ValueProp.Move) through CreatureCmd.GainBlock, whose Hook.ModifyBlock applies
        // Dexterity; ParryPower.cs declares no hooks, so nothing happens after the play.
        let run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
        let mut c=Combat::new(run,1);
        c.add_player(80,80,3,0,&[]);
        c.setup_encounter("CORPSE_SLUGS_NORMAL",&mut crate::rng::Rng::new(7));
        c.start_combat();
        for enemy in c.hittable_enemies() { c.cr_mut(enemy).hp=100;c.cr_mut(enemy).max_hp=100; }
        c.apply_power_to(0,PowerId::Parry,6,Some(0));
        c.apply_power_to(0,PowerId::Dexterity,2,Some(0));
        c.cr_mut(0).block=0;c.players[0].hand.clear();c.players[0].energy=3;
        let k=c.new_card(0,CardId::SovereignBlade,false).unwrap();c.players[0].hand.push(k);
        assert!(c.play_card(0,0,Some(0)));
        assert!(c.fault.is_none(),"{:?}",c.fault);
        // The whole play (OnPlay through Hook.AfterCardPlayed) gains Parry 6 + Dexterity 2 once.
        assert_eq!(c.cr(0).block,8);
    }

    #[test]
    fn parry_block_follows_the_attacks_after_attack_callbacks() {
        // SovereignBlade.cs:156 awaits the AttackCommand, whose Hook.AfterAttack runs
        // SkittishPower.AfterAttack (SkittishPower.cs:52-62: Amount block after unblocked Move
        // card damage), before :157-160 gains the Parry block. That block triggers
        // JuggernautPower.AfterBlockGained (JuggernautPower.cs:17-27: 5 Unpowered damage to a
        // random hittable enemy), which the Skittish block absorbs.
        let run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
        let mut c=Combat::new(run,1);c.run.relics.clear();
        c.add_player(80,80,3,0,&[]);
        c.setup_encounter("TUNNELER_WEAK",&mut crate::rng::Rng::new(1));
        c.start_combat();
        let target=c.enemies[0];
        c.cr_mut(target).hp=100;c.cr_mut(target).max_hp=100;c.cr_mut(target).block=0;
        c.apply_power_to(target,PowerId::Skittish,7,Some(target));
        // Tunneler starts with its own Skittish; the block gained is the stacked amount.
        let skittish=c.power_amount(target,PowerId::Skittish);
        c.apply_power_to(0,PowerId::Parry,6,Some(0));
        c.apply_power_to(0,PowerId::Juggernaut,5,Some(0));
        c.cr_mut(0).block=0;c.players[0].hand.clear();c.players[0].energy=3;
        let k=c.new_card(0,CardId::SovereignBlade,false).unwrap();c.players[0].hand.push(k);
        let blade=c.cards[k as usize].damage.unwrap();
        assert!(c.play_card(0,0,Some(0)));
        assert!(c.fault.is_none(),"{:?}",c.fault);
        assert_eq!(c.cr(0).block,6);
        assert_eq!(c.cr(target).hp,100-blade,"Juggernaut's 5 damage hit the Skittish block");
        assert_eq!(c.cr(target).block,skittish-5);
    }

    #[test]
    fn seeking_edge_parry_block_waits_for_the_parked_attack() {
        // With Seeking Edge, SovereignBlade.cs:125 targets all opponents, and :156 awaits
        // the whole AttackCommand before :157-160 gains the Parry block. Here the hit's
        // callbacks park that command. FlameBarrierPower.AfterDamageReceived
        // (FlameBarrierPower.cs:18-23) damages the player. CentennialPuzzle.AfterDamageReceived
        // (CentennialPuzzle.cs:40-50) then draws from an empty draw pile, and the reshuffle
        // awaits StratagemPower.AfterShuffle's draw-pile choice (StratagemPower.cs:17-27).
        // Until that choice resolves and the Puzzle's three draws finish, neither
        // Hook.AfterAttack (SkittishPower.AfterAttack, SkittishPower.cs:44-56: Amount block
        // after unblocked damage from a card) nor the Parry block may run.
        let run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
        let mut c=Combat::new(run,1);c.run.relics.clear();
        c.add_player(80,80,3,0,&[]);
        c.setup_encounter("TUNNELER_WEAK",&mut crate::rng::Rng::new(1));
        c.start_combat();
        c.run.relics.push(crate::relic::Relic::new(RelicId::CentennialPuzzle));
        let target=c.enemies[0];
        c.cr_mut(target).hp=100;c.cr_mut(target).max_hp=100;c.cr_mut(target).block=0;
        c.apply_power_to(target,PowerId::FlameBarrier,4,Some(target));
        c.apply_power_to(target,PowerId::Skittish,7,Some(target));
        let skittish=c.power_amount(target,PowerId::Skittish);
        c.apply_power_to(0,PowerId::SeekingEdge,1,Some(0));
        c.apply_power_to(0,PowerId::Parry,6,Some(0));
        c.apply_power_to(0,PowerId::Stratagem,1,Some(0));
        c.cr_mut(0).block=0;c.players[0].energy=3;
        c.players[0].hand.clear();c.players[0].draw.clear();c.players[0].discard.clear();
        for _ in 0..5 {
            let q=c.new_card(0,CardId::StrikeRegent,false).unwrap();c.players[0].discard.push(q);
        }
        let k=c.new_card(0,CardId::SovereignBlade,false).unwrap();c.players[0].hand.push(k);
        let blade=c.cards[k as usize].damage.unwrap();
        let hp=c.cr(0).hp;
        assert!(c.play_card(0,0,None));
        assert!(c.fault.is_none(),"{:?}",c.fault);
        assert!(c.pending_choice.is_some(),"Stratagem's choice parks the attack");
        assert_eq!(c.cr(target).hp,100-blade);
        assert_eq!(c.cr(0).hp,hp-4,"Flame Barrier's 4 Unpowered damage");
        assert_eq!(c.cr(target).block,0,"Hook.AfterAttack waits for the parked callbacks");
        assert_eq!(c.cr(0).block,0,"Parry waits for the whole AttackCommand");
        let selected=c.choice_options[0];
        assert!(c.resolve_pending_choice(Some(0)));
        assert!(c.fault.is_none(),"{:?}",c.fault);
        assert!(c.pending_choice.is_none());
        assert!(c.players[0].hand.contains(&selected));
        assert_eq!(c.players[0].hand.len(),4,"Stratagem's pick, then the Puzzle's three draws");
        assert_eq!(c.cr(target).block,skittish,"Skittish block after the choice");
        assert_eq!(c.cr(0).block,6,"Parry block after the attack");
        assert!(c.hist.finished_plays.iter().any(|&(_,_,q)|q==k));
    }

    #[test]
    fn a_parked_attack_keeps_its_own_command_while_a_teammate_attacks() {
        // VigorPower.cs: BeforeAttack binds the owner's first powered card command and
        // AfterAttack of that same command removes amountWhenAttackStarted. Seat 0's Sovereign
        // Blade is parked by the Stratagem choice (setup as in the test above); seat 1's Strike
        // meanwhile runs its own AttackCommand. Each command gets its own BeforeAttack and
        // AfterAttack: seat 1's Vigor is spent by its Strike at once, seat 0's only when its
        // blade's command finishes after the choice, and only then does the Parry block follow.
        let run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
        let mut c=Combat::new(run,1);c.run.relics.clear();
        c.add_player(80,80,3,0,&[]);
        c.setup_encounter("TUNNELER_WEAK",&mut crate::rng::Rng::new(1));
        c.start_combat();
        c.run.relics.push(crate::relic::Relic::new(RelicId::CentennialPuzzle));
        let target=c.enemies[0];
        c.cr_mut(target).hp=100;c.cr_mut(target).max_hp=100;c.cr_mut(target).block=0;
        c.apply_power_to(target,PowerId::FlameBarrier,4,Some(target));
        c.apply_power_to(0,PowerId::Parry,6,Some(0));
        c.apply_power_to(0,PowerId::Stratagem,1,Some(0));
        c.apply_power_to(0,PowerId::Vigor,3,Some(0));
        c.apply_power_to(1,PowerId::Vigor,5,Some(1));
        for p in 0..2 { c.cr_mut(p).block=0;c.players[p].energy=3;c.players[p].hand.clear(); }
        c.players[0].draw.clear();c.players[0].discard.clear();
        for _ in 0..5 {
            let q=c.new_card(0,CardId::StrikeRegent,false).unwrap();c.players[0].discard.push(q);
        }
        let blade=c.new_card(0,CardId::SovereignBlade,false).unwrap();c.players[0].hand.push(blade);
        let strike=c.new_card(1,CardId::StrikeIronclad,false).unwrap();c.players[1].hand.push(strike);
        let blade_damage=c.cards[blade as usize].damage.unwrap()+3;
        let strike_damage=c.cards[strike as usize].damage.unwrap()+5;
        assert!(c.play_card(0,0,Some(0)));
        assert!(c.fault.is_none(),"{:?}",c.fault);
        assert!(c.pending_choice_for_player(0).is_some(),"Stratagem's choice parks seat 0's attack");
        assert_eq!(c.cr(target).hp,100-blade_damage);
        assert_eq!(c.power_amount(0,PowerId::Vigor),3,"seat 0's AfterAttack waits for its command");
        // The action queue parks the open selector before the next player's action runs.
        c.park_live_choice();
        assert!(c.play_card(1,0,Some(0)));
        assert!(c.fault.is_none(),"{:?}",c.fault);
        assert_eq!(c.cr(target).hp,100-blade_damage-strike_damage);
        assert_eq!(c.power_amount(1,PowerId::Vigor),0,"seat 1's own command spent its Vigor");
        assert_eq!(c.power_amount(0,PowerId::Vigor),3,"seat 1's command did not finish seat 0's");
        assert_eq!(c.cr(0).block,0);
        assert!(c.pending_choice_for_player(0).is_some());
        assert!(c.resolve_pending_choice_for_player(0,Some(0)));
        assert!(c.fault.is_none(),"{:?}",c.fault);
        assert!(c.pending_choice_for_player(0).is_none());
        assert_eq!(c.power_amount(0,PowerId::Vigor),0,"seat 0's own AfterAttack after the choice");
        assert_eq!(c.cr(0).block,6,"Parry follows seat 0's finished command");
        assert!(c.hist.finished_plays.iter().any(|&(_,_,q)|q==blade));
    }

    #[test]
    fn a_parked_bound_cards_preview_keeps_its_vigor() {
        // VigorPower.ModifyDamageAdditive withholds Amount only from damage whose card source
        // is not the bound command's ModelSource. Seat 0's blade command is bound and parked
        // by the Stratagem choice (setup as above): previewing the blade still adds Vigor,
        // previewing another of seat 0's cards does not.
        let run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
        let mut c=Combat::new(run,1);c.run.relics.clear();
        c.add_player(80,80,3,0,&[]);
        c.setup_encounter("TUNNELER_WEAK",&mut crate::rng::Rng::new(1));
        c.start_combat();
        c.run.relics.push(crate::relic::Relic::new(RelicId::CentennialPuzzle));
        let target=c.enemies[0];
        c.cr_mut(target).hp=100;c.cr_mut(target).max_hp=100;c.cr_mut(target).block=0;
        c.apply_power_to(target,PowerId::FlameBarrier,4,Some(target));
        c.apply_power_to(0,PowerId::Stratagem,1,Some(0));
        c.apply_power_to(0,PowerId::Vigor,3,Some(0));
        c.players[0].energy=3;c.players[0].hand.clear();
        c.players[0].draw.clear();c.players[0].discard.clear();
        for _ in 0..5 {
            let q=c.new_card(0,CardId::StrikeRegent,false).unwrap();c.players[0].discard.push(q);
        }
        let blade=c.new_card(0,CardId::SovereignBlade,false).unwrap();c.players[0].hand.push(blade);
        let strike=c.new_card(0,CardId::StrikeRegent,false).unwrap();c.players[0].hand.push(strike);
        let blade_damage=c.cards[blade as usize].damage.unwrap();
        let strike_damage=c.cards[strike as usize].damage.unwrap();
        assert!(c.play_card(0,0,Some(0)));
        assert!(c.fault.is_none(),"{:?}",c.fault);
        assert!(c.pending_choice_for_player(0).is_some(),"Stratagem's choice parks seat 0's attack");
        c.park_live_choice();
        assert!(c.attack_stack.is_empty(),"the bound command is parked with its action");
        assert_eq!(c.power_amount(0,PowerId::Vigor),3);
        let props=crate::combat::Props::MOVE;
        assert_eq!(c.preview_damage(blade_damage,Some(0),Some(target),props,Some(blade)),
            Ok(blade_damage+3));
        assert_eq!(c.preview_damage(strike_damage,Some(0),Some(target),props,Some(strike)),
            Ok(strike_damage));
    }

    #[test]
    fn surviving_vigor_stays_bound_to_its_first_command() {
        // VigorPower.cs:53-54 binds the first command and the Amount then; :80-86 subtracts that
        // amount after the command and never clears commandToModify, so :41 never rebinds and
        // :69 adds Amount only to damage from the bound command's card. The blade (Replay 1)
        // binds Vigor 3 and parks on the Stratagem choice (setup as above); Vigor rises to 8
        // meanwhile. After the choice: 8 - 3 = 5 stays. The replay's new command adds those 5
        // (same card) without consuming them; another card gets none.
        let run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
        let mut c=Combat::new(run,1);c.run.relics.clear();
        c.setup_encounter("SLUDGE_SPINNER_WEAK",&mut crate::rng::Rng::new(1));
        c.start_combat();
        c.run.relics.push(crate::relic::Relic::new(RelicId::CentennialPuzzle));
        let target=c.enemies[0];
        c.cr_mut(target).hp=100;c.cr_mut(target).max_hp=100;c.cr_mut(target).block=0;
        c.apply_power_to(target,PowerId::FlameBarrier,4,Some(target));
        c.apply_power_to(0,PowerId::Stratagem,1,Some(0));
        c.apply_power_to(0,PowerId::Vigor,3,Some(0));
        c.players[0].energy=10;c.players[0].hand.clear();
        c.players[0].draw.clear();c.players[0].discard.clear();
        for _ in 0..5 {
            let q=c.new_card(0,CardId::StrikeRegent,false).unwrap();c.players[0].discard.push(q);
        }
        let blade=c.new_card(0,CardId::SovereignBlade,false).unwrap();c.players[0].hand.push(blade);
        c.cards[blade as usize].replay=1;
        let blade_damage=c.cards[blade as usize].damage.unwrap();
        assert!(c.play_card(0,0,Some(0)));
        assert!(c.fault.is_none(),"{:?}",c.fault);
        assert!(c.pending_choice.is_some(),"Stratagem's choice parks the bound command");
        assert_eq!(c.cr(target).hp,100-(blade_damage+3));
        c.apply_power_to(0,PowerId::Vigor,5,Some(0));
        assert_eq!(c.power_amount(0,PowerId::Vigor),8);
        assert!(c.resolve_pending_choice(Some(0)));
        assert!(c.fault.is_none(),"{:?}",c.fault);
        assert!(c.pending_choice.is_none());
        assert_eq!(c.cr(target).hp,100-(blade_damage+3)-(blade_damage+5),"the replay adds Vigor 5");
        assert_eq!(c.power_amount(0,PowerId::Vigor),5,"the replay's command does not consume it");
        let hp=c.cr(target).hp;
        let i=c.players[0].hand.iter().position(|&q|c.cards[q as usize].id==CardId::StrikeRegent).unwrap();
        let strike=c.players[0].hand[i];
        let strike_damage=c.cards[strike as usize].damage.unwrap();
        assert!(c.play_card(0,i,Some(0)));
        assert!(c.fault.is_none(),"{:?}",c.fault);
        assert_eq!(c.cr(target).hp,hp-strike_damage,"another card gets no Vigor");
        assert_eq!(c.power_amount(0,PowerId::Vigor),5);
    }

    #[test]
    fn an_attack_command_with_zero_hits_still_spends_vigor() {
        // AttackCommand.Execute runs Hook.BeforeAttack / AfterAttack around a hit count of 0
        // (DLL solo REGENT seeds 20261008010026 Radiate, 20261008010030 Stardust, no stars).
        for id in [CardId::Radiate,CardId::Stardust] {
            let run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
            let mut c=Combat::new(run,1);c.run.relics.clear();
            c.setup_encounter("SLUDGE_SPINNER_WEAK",&mut crate::rng::Rng::new(1));
            c.start_combat();
            let hp:Vec<_>=c.enemies.iter().map(|&e|c.cr(e).hp).collect();
            c.apply_power_to(0,PowerId::Vigor,2,Some(0));
            c.players[0].energy=10;c.players[0].stars=0;c.players[0].hand.clear();
            c.hist.stars_gained_this_turn[0]=0;
            let card=c.new_card(0,id,false).unwrap();c.players[0].hand.push(card);
            assert!(c.play_card(0,0,None),"{id:?}");
            assert!(c.fault.is_none(),"{:?}",c.fault);
            assert_eq!(c.enemies.iter().map(|&e|c.cr(e).hp).collect::<Vec<_>>(),hp,"{id:?}");
            assert_eq!(c.power_amount(0,PowerId::Vigor),0,"{id:?}");
        }
    }

    #[test]
    fn heavenly_drill_at_zero_energy_still_spends_vigor() {
        // HeavenlyDrill.OnPlay: DamageCmd.Attack(...).WithHitCount(0) (gate seed 35257493909877).
        let run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
        let mut c=Combat::new(run,1);c.run.relics.clear();
        c.setup_encounter("SLUDGE_SPINNER_WEAK",&mut crate::rng::Rng::new(1));
        c.start_combat();
        let hp=c.cr(c.enemies[0]).hp;
        c.apply_power_to(0,PowerId::Vigor,2,Some(0));
        c.players[0].energy=0;c.players[0].hand.clear();
        let card=c.new_card(0,CardId::HeavenlyDrill,false).unwrap();c.players[0].hand.push(card);
        assert!(c.play_card(0,0,Some(0)));
        assert!(c.fault.is_none(),"{:?}",c.fault);
        assert_eq!(c.cr(c.enemies[0]).hp,hp);
        assert_eq!(c.power_amount(0,PowerId::Vigor),0);
    }
}

impl Combat {
    pub(crate) fn finish_constellation_draw(&mut self, card: KRef, target: CId) {
        let energy=var(self,card,VarKey::Energy,1);
        let block=self.cards[card as usize].block.unwrap_or(0);
        gain_energy(self,target,energy);
        block_target(self,card,target,block);
    }
}

fn resolver(id: CardId, k: KRef) -> Resolver {
    Resolver { src: ChoiceSrc::Card(id), k, target: None, step: 0, arg: 0 }
}

fn weak_vuln(c: &mut Combat, k: KRef, t: CId, weak: i32, vuln: i32) {
    let w = var(c, k, VarKey::Weak, weak);
    let v = var(c, k, VarKey::Vulnerable, vuln);
    c.apply_power_to(t, PowerId::Weak, w, None);
    c.apply_power_to(t, PowerId::Vulnerable, v, None);
}

fn stars(c: &mut Combat, k: KRef, default: i32) {
    let n = var(c, k, VarKey::Stars, default);
    let who = owner(c, k);
    c.gain_stars(who, n);
}

fn forge(c: &mut Combat, k: KRef, default: i32) {
    let n = var(c, k, VarKey::Forge, default);
    let who = owner(c, k);
    c.forge(who, n, Some(k));
}

fn colorless_cards(c: &mut Combat, who: CId, count: usize) -> SmallVec<[KRef; 10]> {
    c.generate_colorless(who, count)
}

fn generated_to_hand(c: &mut Combat, k: KRef) {
    c.add_generated_card(k, PileKind::Hand, PilePos::Bottom, true);
}

/// `n` all-enemy hits, stopping once the owner is dead.
fn hit_all_n(c: &mut Combat, k: KRef, n: i32) {
    let who = owner(c, k);
    // AttackCommand.Execute applies Hook.ModifyAttackHitCount (Thumbscrew).
    let hits = c.attack_hit_count(k, n).max(0);
    if hits == 0 { c.begin_card_attack_without_hits(k); }
    for _ in 0..hits {
        if c.cr(who).is_dead() {
            break;
        }
        hit_all(c, k);
    }
}

/// Returns `false` for cards this group does not own.
pub(crate) fn play(c: &mut Combat, k: KRef, t: Option<CId>) -> bool {
    let id = c.cards[k as usize].id;
    let who = owner(c, k);
    let up = c.cards[k as usize].upgraded;
    match id {
        // ── BASIC ──
        CardId::StrikeRegent | CardId::KinglyKick | CardId::KinglyPunch | CardId::MakeItSo
        | CardId::Devastate | CardId::Bombardment | CardId::MinionDiveBomb => {
            hit(c, k, target(t));
        }
        CardId::DefendRegent | CardId::CloakOfStars | CardId::IAmInvincible | CardId::MinionSacrifice => {
            block(c, k);
        }
        CardId::FallingStar => {
            let tt = target(t);
            hit(c, k, tt);
            c.after_card_attack(k, t, |c, k, t, _| {
                let tt = target(t);
                weak_vuln(c, k, tt, 1, 1);
            });
        }
        CardId::Venerate => stars(c, k, 2),
        // ── COMMON ──
        // AstralPulse.OnPlay: DamageVar(6), WithHitCount(2), also when upgraded.
        CardId::AstralPulse => hit_all_n(c, k, var(c, k, VarKey::HitCount, 2)),
        CardId::Begone => {
            if !c.players[who].hand.is_empty() {
                let hand: ArrayVec<KRef, MAX_HAND_SIZE> = c.players[who].hand.iter().copied().collect();
                c.request_card_choice(&hand, PileKind::Hand, resolver(id, k), false);
            }
        }
        CardId::Constellation => {
            // C# Constellation.OnPlay: draw, energy and block all belong to the target.
            let tt = t.expect("CONSTELLATION without target");
            let n = var(c, k, VarKey::Cards, 1);
            c.draw_cards_for_branch(tt,n);
            if c.pending_choice.is_some() {
                c.pending_play.last_mut().expect("Constellation PendingPlay").post_draw_constellation=Some((k,tt));
            } else {
                c.finish_constellation_draw(k,tt);
            }
        }
        CardId::Plot => {
            // C# Plot.OnPlay applies DrawCardsNextTurn to every living teammate.
            let n = var(c, k, VarKey::Cards, 2);
            for player in 0..c.players.len() as CId {
                if c.cr(player).is_alive() {
                    c.apply_power_to(player, PowerId::DrawCardsNextTurn, n, Some(who));
                }
            }
        }
        CardId::Tutor => {
            // C# Tutor.OnPlay: cardPlay.Target.Player chooses from their own draw pile.
            let Some(player) = t else {
                c.unported("Tutor requires an ally target");
                return true;
            };
            let scheduling = c.run.choice_scheduling;
            if player != c.cards[k as usize].owner && scheduling.is_live() && scheduling.signals_choice(PileKind::Draw) {
                // BranchingPlayerChoiceContext: another player's selector moves OnPlay's
                // remainder to a hook action on the chooser's queue, so this play finishes
                // (result pile, AfterCardPlayed) first. FromCombatPile reads the pile when
                // that hook action starts.
                let collecting = c.collect_setup_choices;
                c.collect_setup_choices = true;
                let cards = draw_selector_order(c, player);
                c.request_card_choice_for_player(player, &cards, PileKind::Draw, resolver(id, k), false);
                c.collect_setup_choices = collecting;
                if let Some(mut choice) = c.signalled_setup_choice.take() {
                    choice.read_draw_pile_at_start = true;
                    c.deferred_setup_choices.push((player, None, choice));
                }
            } else if !c.players[player].draw.is_empty() {
                let cards = draw_selector_order(c, player);
                c.request_card_choice_for_player(player, &cards, PileKind::Draw, resolver(id, k), false);
            }
        }
        CardId::CelestialMight => {
            let n = var(c, k, VarKey::HitCount, 3);
            hit_n(c, k, target(t), n);
        }
        CardId::CollisionCourse => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                if let Some(d) = c.new_card(who, CardId::Debris, false) {
                    generated_to_hand(c, d);
                }
            });
        }
        CardId::CosmicIndifference => {
            block(c, k);
            if !c.players[who].discard.is_empty() {
                let cards = c.players[who].discard.clone();
                c.request_card_choice(&cards, PileKind::Discard, resolver(id, k), false);
            }
        }
        CardId::CrescentSpear => {
            let count = [&c.players[who].hand[..], &c.players[who].draw[..], &c.players[who].discard[..], &c.players[who].play[..], &c.players[who].exhaust[..]]
                .iter()
                .flat_map(|p| p.iter())
                .filter(|&&q| {
                    let card = &c.cards[q as usize];
                    card.star_cost > 0 || card.star_x
                })
                .count() as i32;
            let base = var(c, k, VarKey::CalcBase, c.cards[k as usize].damage.unwrap_or(6));
            let extra = var(c, k, VarKey::ExtraDamage, 2);
            hit_base(c, k, target(t), base + extra * count);
        }
        CardId::CrushUnder => {
            let enemies = c.hittable_enemies().to_vec();
            hit_all(c, k);
            let args = crate::damage::PostAttackArgs { creatures: enemies, ..Default::default() };
            c.after_card_attack_with(k, t, args, |c, k, _, a| {
                let n = var(c, k, VarKey::StrengthLoss, 1);
                for &e in &a.creatures {
                    c.apply_power_to(e, PowerId::CrushUnder, n, None);
                }
            });
        }
        CardId::GatherLight => {
            block(c, k);
            stars(c, k, 1);
        }
        CardId::Glitterstream => {
            block(c, k);
            let next = var(c, k, VarKey::BlockNextTurn, 0);
            if next != 0 {
                let amount = c.calculate_block(next, who, crate::combat::Props::MOVE, Some(k));
                c.apply_power_to(who, PowerId::BlockNextTurn, amount, None);
            }
        }
        CardId::Glow => {
            let amount=var(c,k,VarKey::Stars,1);
            let count=var(c,k,VarKey::Cards,1);
            c.gain_stars(who,amount);
            c.draw_cards_at_end_of_play(who,count);
            if c.pending_choice.is_some()||c.signalled_setup_choice.is_some() {
                c.pending_play.last_mut().expect("Glow frame").post_draw_power=Some((who,PowerId::DrawCardsNextTurn,count));
            } else {c.apply_power_to(who,PowerId::DrawCardsNextTurn,count,Some(who));}
        }
        CardId::GuidingStar => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                let n = var(c, k, VarKey::Cards, 2);
                self_power(c, k, PowerId::DrawCardsNextTurn, n);
            });
        }
        CardId::HiddenCache => {
            let n = var(c, k, VarKey::StarNextTurnPower, 3);
            self_power(c, k, PowerId::StarNextTurn, n);
            stars(c, k, 1);
        }
        CardId::KnowThyPlace => weak_vuln(c, k, target(t), 1, 1),
        CardId::Patter => {
            block(c, k);
            let n = var(c, k, VarKey::Vigor, 2);
            self_power(c, k, PowerId::Vigor, n);
        }
        CardId::PhotonCut => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                c.draw_then(k, var(c, k, VarKey::Cards, 1), None, |c, k, _, _| {
                    let who = c.cards[k as usize].owner;
                    let id = c.cards[k as usize].id;
                    if !c.players[who].hand.is_empty() {
                        let hand: ArrayVec<KRef, MAX_HAND_SIZE> = c.players[who].hand.iter().copied().collect();
                        c.request_card_choice(&hand, PileKind::Hand, resolver(id, k), false);
                    }
                });
            });
        }
        CardId::RefineBlade => {
            let n = var(c, k, VarKey::Energy, 1);
            self_power(c, k, PowerId::EnergyNextTurn, n);
            forge(c, k, 6);
        }
        CardId::SpoilsOfBattle => {
            forge(c, k, 6);
            c.draw_cards_at_end_of_play(who, var(c, k, VarKey::Cards, 2));
        }
        CardId::WroughtInWar => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                forge(c, k, 5);
            });
        }
        // ── UNCOMMON ──
        CardId::Alignment => gain_energy(c, who, var(c, k, VarKey::Energy, 2)),
        CardId::BlackHole => {
            let n = var(c, k, VarKey::BlackHole, 3);
            self_power(c, k, PowerId::BlackHole, n);
        }
        CardId::Bulwark => {
            block(c, k);
            forge(c, k, 10);
        }
        CardId::Charge => {
            let cards = draw_selector_order(c, who);
            if !cards.is_empty() {
                let n = var(c, k, VarKey::Cards, 2) as u16;
                c.request_multi_card_choice(&cards, PileKind::Draw, resolver(id, k), n, None, false);
            }
        }
        CardId::ChildOfTheStars => {
            let n = var(c, k, VarKey::BlockForStars, 2);
            self_power(c, k, PowerId::ChildOfTheStars, n);
        }
        CardId::Conqueror => {
            c.apply_power_to(target(t), PowerId::Conqueror, 1, None);
            forge(c, k, 3);
        }
        CardId::Convergence => {
            self_power(c, k, PowerId::RetainHand, 1);
            let e = var(c, k, VarKey::Energy, 1);
            self_power(c, k, PowerId::EnergyNextTurn, e);
            let s = var(c, k, VarKey::Stars, 1);
            self_power(c, k, PowerId::StarNextTurn, s);
        }
        CardId::Furnace => {
            let n = var(c, k, VarKey::Forge, 4);
            self_power(c, k, PowerId::Furnace, n);
        }
        CardId::GammaBlast => {
            let tt = target(t);
            hit(c, k, tt);
            c.after_card_attack(k, t, |c, k, t, _| {
                let tt = target(t);
                weak_vuln(c, k, tt, 2, 2);
            });
        }
        CardId::Glimmer => {
            c.draw_then(k, var(c, k, VarKey::Cards, 3), None, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                let id = c.cards[k as usize].id;
                if !c.players[who].hand.is_empty() {
                    let hand: ArrayVec<KRef, MAX_HAND_SIZE> = c.players[who].hand.iter().copied().collect();
                    c.request_card_choice(&hand, PileKind::Hand, resolver(id, k), false);
                }
            });
        }
        CardId::Hegemony => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                let n = var(c, k, VarKey::Energy, 2);
                self_power(c, k, PowerId::EnergyNextTurn, n);
            });
        }
        CardId::KnockoutBlow => {
            let tt = target(t);
            hit(c, k, tt);
            // KnockoutBlow.cs:32: the command's own WasTargetKilled.
            c.after_card_attack(k, t, |c, k, _, a| {
                if a.any_target_killed() {
                    stars(c, k, 5);
                }
            });
        }
        CardId::Largesse => {
            // C# Largesse.OnPlay / CardFactory.GetDistinctForCombat: target owns
            // the generated card; owner's run CombatCardGeneration supplies RNG.
            // ColorlessCardPool.GenerateAllCards order, minus Alchemize,
            // HandOfGreed and HiddenGem (CanBeGeneratedInCombat=false). Full unlocks
            // are the simulator's existing combat-generation contract.
            let Some(tt) = t else {
                c.unported("Largesse requires an ally target");
                return true;
            };
            let pool = crate::cardgen::character_pool(crate::character::CardPool::Colorless, c.players.len() > 1, None, None).expect("colorless pool");
            if let Some(&g) = c.generate_pool_cards(tt, pool, 1, true).first() {
                if up {
                    c.upgrade_card(g);
                }
                c.add_generated_card_batch_by(&[g], PileKind::Hand, PilePos::Bottom, Some(who));
            }
        }
        CardId::LunarBlast => {
            let n = plays_finished_of_type(c, who, CardType::Skill);
            hit_n(c, k, target(t), n);
        }
        CardId::ManifestAuthority => {
            block(c, k);
            if let Some(&g) = c.generate_unlocked_colorless_cards(who,1).first() {
                if up {
                    c.upgrade_card(g);
                }
                generated_to_hand(c, g);
            }
        }
        CardId::MonologueCard => self_power(c, k, PowerId::Monologue, 1),
        CardId::Orbit => self_power(c, k, PowerId::Orbit, 1),
        CardId::PaleBlueDot => {
            let n = var(c, k, VarKey::Cards, 1);
            self_power(c, k, PowerId::PaleBlueDot, n);
        }
        CardId::ParryCard => {
            let n = var(c, k, VarKey::Parry, 6);
            self_power(c, k, PowerId::Parry, n);
        }
        CardId::ParticleWall => {
            block(c, k);
            move_to_hand(c, k);
        }
        CardId::PillarOfCreation => {
            let n = var(c, k, VarKey::Block, 3);
            self_power(c, k, PowerId::PillarOfCreation, n);
        }
        CardId::Prophesize => draw(c, k, var(c, k, VarKey::Cards, 6)),
        CardId::Quasar => {
            let generated = colorless_cards(c, who,3);
            if up {
                for &g in &generated {
                    c.upgrade_card(g);
                }
            }
            if !generated.is_empty() {
                c.request_card_choice(&generated, PileKind::None, resolver(id, k), true);
            }
        }
        CardId::Radiate => {
            let n = c.hist.stars_gained_this_turn[who as usize];
            hit_all_n(c, k, n);
        }
        CardId::ReflectCard => {
            block(c, k);
            self_power(c, k, PowerId::Reflect, 1);
        }
        CardId::Resonance => {
            let n = var(c, k, VarKey::Strength, 1);
            self_power(c, k, PowerId::Strength, n);
            for e in c.hittable_enemies() {
                c.apply_power_to(e, PowerId::Strength, -1, None);
            }
        }
        CardId::RoyalGamble => stars(c, k, 9),
        CardId::ShiningStrike => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                stars(c, k, 2);
                if !c.cards[k as usize].exhausts() {
                    put_on_draw_top(c, k);
                }
            });
        }
        CardId::SpectrumShift => self_power(c, k, PowerId::SpectrumShift, 1),
        CardId::Stardust => {
            let spent_all = c.players[who].stars;
            let mut hits = spent_all;
            for r in 0..c.run.relics.len() {
                hits = c.relic_modify_x_value(r, c.run.relics[r].owner, k, hits);
            }
            if hits > 0 {
                c.spend_stars(who, spent_all);
                for _ in 0..c.attack_hit_count(k, hits) {
                    if c.cr(who).is_dead() {
                        break;
                    }
                    let alive = c.hittable_enemies();
                    if alive.is_empty() {
                        break;
                    }
                    let i = c.run.rngs.combat_targets.choice_index(alive.len());
                    hit(c, k, alive[i]);
                }
            } else {
                c.begin_card_attack_without_hits(k);
            }
        }
        CardId::SummonForth => {
            forge(c, k, 8);
            for pile in [PileKind::Draw, PileKind::Discard, PileKind::Exhaust] {
                let cards: Vec<KRef> = match pile {
                    PileKind::Draw => c.players[who].draw.clone(),
                    PileKind::Discard => c.players[who].discard.clone(),
                    _ => c.players[who].exhaust.clone(),
                };
                for q in cards {
                    if c.cards[q as usize].id == CardId::SovereignBlade && c.cards[q as usize].owner == who {
                        move_to_hand(c, q);
                    }
                }
            }
        }
        CardId::Supermassive => {
            let base = var(c, k, VarKey::CalcBase, c.cards[k as usize].damage.unwrap_or(5));
            let extra = var(c, k, VarKey::ExtraDamage, 3);
            let n = c.hist.generated_by_creator[who as usize];
            hit_base(c, k, target(t), base + extra * n);
        }
        CardId::Terraforming => {
            let n = var(c, k, VarKey::Vigor, 6);
            self_power(c, k, PowerId::Vigor, n);
        }
        // ── RARE ──
        CardId::Arsenal => {
            let n = var(c, k, VarKey::Arsenal, 1);
            self_power(c, k, PowerId::Arsenal, n);
        }
        CardId::BeatIntoShape => {
            hit(c, k, target(t));
            // BeatIntoShape.cs:41-43: CalculatedForge counts this turn's powered hits by the
            // owner on the target after the awaited attack, nested ones included, then
            // subtracts this command's own Results.
            c.after_card_attack(k, t, |c, k, t, a| {
                let who = c.cards[k as usize].owner;
                let base = var(c, k, VarKey::CalcBase, c.cards[k as usize].damage.unwrap_or(5));
                let extra = var(c, k, VarKey::CalcExtra, 5);
                let hits = c.hist.powered_hits_this_turn(who, target(t)) - a.results.len() as i32;
                c.forge(who, base + hits * extra, Some(k));
            });
        }
        CardId::BigBang => {
            c.draw_then(k, var(c, k, VarKey::Cards, 1), None, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                stars(c, k, 1);
                gain_energy(c, who, var(c, k, VarKey::Energy, 1));
                forge(c, k, 5);
            });
        }
        CardId::BundleOfJoy => {
            let n = var(c, k, VarKey::Cards, 3) as usize;
            for g in colorless_cards(c, who,n) {
                generated_to_hand(c, g);
            }
        }
        CardId::Comet => {
            let tt = target(t);
            hit(c, k, tt);
            c.after_card_attack(k, t, |c, k, t, _| {
                let tt = target(t);
                weak_vuln(c, k, tt, 3, 3);
            });
        }
        CardId::CrashLanding => {
            hit_all(c, k);
            c.after_card_attack(k, t, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                let n = MAX_HAND_SIZE.saturating_sub(c.players[who].hand.len());
                for _ in 0..n {
                    if let Some(d) = c.new_card(who, CardId::Debris, false) {
                        generated_to_hand(c, d);
                    }
                }
            });
        }
        CardId::DecisionsDecisions => {
            c.draw_then(k, var(c, k, VarKey::Cards, 3), None, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                let id = c.cards[k as usize].id;
                let skills: ArrayVec<KRef, MAX_HAND_SIZE> = c.players[who]
                    .hand
                    .iter()
                    .copied()
                    .filter(|&q| c.cards[q as usize].card_type == CardType::Skill && !c.cards[q as usize].is_unplayable())
                    .collect();
                if !skills.is_empty() {
                    c.request_card_choice(&skills, PileKind::Hand, resolver(id, k), false);
                }
            });
        }
        CardId::DyingStar => {
            // DyingStar.cs snapshots HittableEnemies before the attack and debuffs that list.
            let enemies = c.hittable_enemies().to_vec();
            hit_all(c, k);
            let args = crate::damage::PostAttackArgs { creatures: enemies, ..Default::default() };
            c.after_card_attack_with(k, t, args, |c, k, _, a| {
                let n = var(c, k, VarKey::StrengthLoss, 9);
                for &e in &a.creatures {
                    c.apply_power_to(e, PowerId::DyingStar, n, None);
                }
            });
        }
        CardId::ForegoneConclusion => {
            let n = var(c, k, VarKey::Cards, 2);
            self_power(c, k, PowerId::ForegoneConclusion, n);
        }
        CardId::Genesis => {
            let n = var(c, k, VarKey::StarsPerTurn, 2);
            self_power(c, k, PowerId::Genesis, n);
        }
        CardId::Guards => {
            if !c.players[who].hand.is_empty() {
                let hand: ArrayVec<KRef, MAX_HAND_SIZE> = c.players[who].hand.iter().copied().collect();
                let n = hand.len() as u16;
                c.request_multi_card_choice(&hand, PileKind::Hand, resolver(id, k), 0, Some(n), true);
            }
        }
        CardId::HammerTime => self_power(c, k, PowerId::HammerTime, 1),
        CardId::HeavenlyDrill => {
            let mut x = c.cards[k as usize].energy_spent;
            if x >= var(c, k, VarKey::Energy, 4) {
                x *= 2;
            }
            // DamageCmd.Attack runs BeforeAttack/AfterAttack (Vigor) even with X = 0 hits.
            if c.attack_hit_count(k, x) > 0 { hit_n(c, k, target(t), x); }
            else { c.begin_card_attack_without_hits(k); }
        }
        // C# HeirloomHammer.OnPlay: hit, then pick one hand card whose VisualCardPool is
        // colorless and add Repeat clones of it to the hand.
        CardId::HeirloomHammer => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                let id = c.cards[k as usize].id;
                let candidates: ArrayVec<KRef, MAX_HAND_SIZE> = c.players[who]
                    .hand
                    .iter()
                    .copied()
                    .filter(|&q| {
                        let card = &c.cards[q as usize];
                        card_info(card.id, card.upgraded).is_some_and(|i| i.visual_colorless)
                    })
                    .collect();
                if !candidates.is_empty() && !c.is_over_or_ending() {
                    c.request_card_choice(&candidates, PileKind::Hand, resolver(id, k), false);
                }
            });
        }
        CardId::MonarchsGazeCard => self_power(c, k, PowerId::MonarchsGaze, 1),
        CardId::NeutronAegis => {
            let n = var(c, k, VarKey::Plating, 8);
            self_power(c, k, PowerId::Plating, n);
        }
        CardId::RoyaltiesCard => {
            let gold = var(c, k, VarKey::Gold, 30);
            self_power(c, k, PowerId::Royalties, gold);
        }
        CardId::SeekingEdge => {
            forge(c, k, 7);
            self_power(c, k, PowerId::SeekingEdge, 1);
        }
        CardId::SevenStars => {
            let n = var(c, k, VarKey::HitCount, 7);
            hit_all_n(c, k, n);
        }
        CardId::SwordSage => self_power(c, k, PowerId::SwordSage, 1),
        CardId::TheSmith => forge(c, k, 30),
        CardId::TyrannyCard => self_power(c, k, PowerId::Tyranny, 1),
        CardId::VoidForm => {
            let n = var(c, k, VarKey::VoidFormPower, 2);
            self_power(c, k, PowerId::VoidForm, n);
            if let Some(play) = c.pending_play.last_mut() { play.end_owner_turn = true; }
        }
        // ── ANCIENT ──
        CardId::MeteorShower => {
            hit_all(c, k);
            c.after_card_attack(k, t, |c, k, _, _| {
                for e in c.hittable_enemies() {
                    weak_vuln(c, k, e, 2, 2);
                }
            });
        }
        CardId::TheSealedThrone => self_power(c, k, PowerId::TheSealedThrone, 1),
        // ── TOKENS (cards/status.py) ──
        CardId::MinionStrike => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                draw(c, k, var(c, k, VarKey::Cards, 1));
            });
        }
        // C# SovereignBlade.OnPlay: one attack with HitCount = Repeat (1; Sword Sage adds
        // replays instead, see Combat::sword_sage_replays).
        CardId::SovereignBlade => {
            if c.has_power(who, PowerId::SeekingEdge) {
                hit_all_n(c, k, 1);
            } else if let Some(tt) = t {
                hit(c, k, tt);
            }
            // SovereignBlade.cs:156 awaits the AttackCommand, Hook.AfterAttack included,
            // before :157-160 gains CalculatedBlock (0 + 1 x Parry, ValueProp.Move)
            // through CreatureCmd.GainBlock; ParryPower has no hooks.
            c.after_card_attack(k, t, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                let parry = c.power_amount(who, PowerId::Parry);
                if parry > 0 {
                    block_base(c, k, parry);
                }
            });
        }
        _ => return false,
    }
    true
}

/// Choice continuations.
pub(crate) fn resolve(c: &mut Combat, r: Resolver, selected: &[KRef]) -> bool {
    let ChoiceSrc::Card(id) = r.src else { return false };
    // ForegoneConclusionPower's search_draw_pile_to_hand (step 1: no card behind it).
    if id == CardId::ForegoneConclusion && r.step == 1 {
        for &q in selected {
            move_to_hand(c, q);
        }
        // ForegoneConclusionPower: PowerCmd.Remove(this) follows the awaited selection.
        if let Some(owner) = r.target && let Some(p) = c.find_power(owner, PowerId::ForegoneConclusion) {
            c.remove_power(owner, p);
        }
        return true;
    }
    // TyrannyPower's request_exhaust (step 1: no card behind it).
    if id == CardId::TyrannyCard && r.step == 1 {
        for &q in selected {
            if c.players[owner(c, q)].hand.contains(&q) {
                exhaust(c, q);
            }
        }
        return true;
    }
    let up = c.cards[r.k as usize].upgraded;
    match id {
        CardId::Begone => {
            if let Some(&q) = selected.first() {
                transform_in_pile(c, q, CardId::MinionStrike, up);
            }
        }
        CardId::Charge => {
            for &q in selected {
                // Charge.OnPlay transforms to a BASE MinionDiveBomb; generated-card
                // callbacks run before CardCmd.Upgrade on the returned replacement.
                if let Some(new) = transform_in_pile(c, q, CardId::MinionDiveBomb, false) {
                    if up { c.upgrade_card(new); }
                }
            }
        }
        CardId::Guards => {
            for &q in selected {
                transform_in_pile(c, q, CardId::MinionSacrifice, up);
            }
        }
        CardId::HeirloomHammer => {
            if let Some(&q) = selected.first() {
                for _ in 0..var(c, r.k, VarKey::Repeat, 1).max(0) {
                    c.clone_card_to_hand(q);
                }
            }
        }
        CardId::Tutor => {
            if let Some(&q) = selected.first() {
                move_to_hand(c, q);
            }
        }
        CardId::CosmicIndifference | CardId::PhotonCut | CardId::Glimmer => {
            if let Some(&q) = selected.first() {
                put_on_draw_top(c, q);
            }
        }
        // Quasar: `move_card_to_hand` of a generated card (was not in combat: entered-combat
        // hooks run; r7 records no generation).
        CardId::Quasar => {
            if let Some(&q) = selected.first()
                && !c.is_over_or_ending()
            {
                let who = owner(c, r.k);
                let p = &mut c.players[who];
                if p.hand.len() < MAX_HAND_SIZE {
                    p.hand.push(q);
                } else {
                    p.discard.push(q);
                }
                c.fire(Hook::AfterCardEnteredCombat, Ev::Card(q), None);
                c.fire_card_after_card_entered_combat(q);
                c.fire_after_card_changed_piles(q, PileKind::None, None);
            }
        }
        CardId::DecisionsDecisions => {
            if let Some(&q) = selected.first() {
                let n = var(c, r.k, VarKey::Repeat, 3);
                // DecisionsDecisions.OnPlay awaits every repeated AutoPlay.
                c.autoplay_snapshot(vec![q; n.max(0) as usize]);
            }
        }
        _ => return false,
    }
    true
}

/// KINGLY_KICK / KINGLY_PUNCH `after_card_drawn` (C# AfterCardDrawn: only when it is drawn).
pub(crate) fn on_after_card_drawn(c: &mut Combat, listener: KRef, drawn: KRef) {
    if listener != drawn {
        return;
    }
    match c.cards[listener as usize].id {
        // EnergyCost.AddThisCombat(-1): r7 set_combat_cost(max(0, cost - 1)).
        CardId::KinglyKick => {
            let card = &mut c.cards[listener as usize];
            card.add_combat_cost(-1);
        }
        CardId::KinglyPunch => {
            let n = var(c, listener, VarKey::Increase, 3);
            increase_damage(c, listener, n);
        }
        _ => {}
    }
}

/// Bombardment.AfterAutoPrePlayPhaseEnteredEarly: auto-plays itself from the exhaust
/// pile after every player's hand draw, not before its owner's.
pub(crate) fn on_after_auto_pre_play_early(c: &mut Combat, listener: KRef, player: CId) {
    if c.cards[listener as usize].id == CardId::Bombardment
        && c.cards[listener as usize].owner == player
        && c.players[player].exhaust.contains(&listener)
    {
        c.auto_play_card(listener, None, false);
    }
}

/// C# IAmInvincible.AfterAutoPostPlayPhaseEntered: only its owner's top draw card.
pub(crate) fn on_after_auto_post_play(c: &mut Combat, listener: KRef, player: CId) {
    if c.cards[listener as usize].id != CardId::IAmInvincible {
        return;
    }
    let who = owner(c, listener);
    if player == who && c.players[who].draw.first() == Some(&listener) {
        // IAmInvincible.cs:35-36 uses CardPileCmd.AutoPlayFromDrawPile (Top, 1).
        c.auto_play_from_draw(who, 1, false);
    }
}

/// MAKE_IT_SO late effect: returns to hand on every `cards`-th Skill played this turn.
pub(crate) fn on_late_effect(c: &mut Combat, watched: KRef, played: KRef) {
    if c.cards[watched as usize].id != CardId::MakeItSo {
        return;
    }
    let who = owner(c, watched);
    if c.cards[played as usize].owner != who || c.cards[played as usize].card_type != CardType::Skill {
        return;
    }
    if c.players[who].hand.contains(&watched) {
        return;
    }
    let interval = var(c, watched, VarKey::Cards, 3);
    if interval > 0 && plays_finished_of_type(c, who, CardType::Skill) % interval == 0 {
        move_to_hand(c, watched);
    }
}

/// SOVEREIGN_BLADE target type: all enemies while Seeking Edge is active.
pub(crate) fn target_type(c: &Combat, k: KRef) -> Option<TargetType> {
    let card = &c.cards[k as usize];
    (card.id == CardId::SovereignBlade && c.has_power(card.owner, PowerId::SeekingEdge)).then_some(TargetType::AllEnemies)
}
