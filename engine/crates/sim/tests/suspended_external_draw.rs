use sts2_sim::{combat::Combat, rng::Rng, run::{RunManager,RunOptions},
    tables::{CardId,PowerId,PotionId,RelicId}, relic::Relic};

fn setup(owner:u8) -> Combat {
    let mut run=RunManager::new(1,RunOptions::default()).run_ctx().clone();
    run.deck.clear();run.relics.clear();
    let mut c=Combat::new(run,1);
    if owner>0 {c.add_player(50,50,3,0,&[]);}
    c.setup_encounter("SLUDGE_SPINNER_WEAK",&mut Rng::new(1));c.start_combat();
    c.apply_power_to(owner,PowerId::Stratagem,1,Some(owner));
    for _ in 0..8 {
        let k=c.new_card(owner,CardId::DefendIronclad,false).unwrap();
        c.players[owner].discard.push(k);
    }
    c
}

fn answer(c:&mut Combat,owner:u8) {
    assert_eq!(c.fault,None);
    assert_eq!(c.pending_choice.as_ref().unwrap().player,owner);
    assert!(c.resolve_pending_choice_for_player(owner,Some(0)));
    if c.pending_choice.is_some() {assert!(c.resolve_pending_choice_for_player(owner,None));}
    assert_eq!(c.fault,None);
    assert!(c.pending_choice.is_none());
}

/// SwiftPotion/SneckoOil.OnUse await CardPileCmd.Draw; Stratagem.AfterShuffle selects
/// a card before the batch draws. Snecko's cost RNG and ReptileTrinket.AfterPotionUsed
/// must wait until the seven-card batch finishes.
#[test]
fn potion_draws_resume_after_stratagem_before_post_draw_effects() {
    for owner in 0..=1 {
        for potion in [PotionId::Swiftpotion,PotionId::Sneckooil] {
            let mut c=setup(owner);
            let mut r=Relic::new(RelicId::ReptileTrinket);r.owner=owner;c.run.relics.push(r);
            if owner==0 {c.run.potions=vec![Some(potion)];}
            else {c.players[owner].potions=Some(vec![Some(potion)]);}
            assert!(c.use_potion_for_player(owner,0,None));
            assert_eq!(c.power_amount(owner,PowerId::Strength),0);
            assert_eq!(c.run.rngs.combat_energy_costs.counter,0);
            answer(&mut c,owner);
            let draw=if potion==PotionId::Swiftpotion {3}else{7};
            assert_eq!(c.players[owner].hand.len(),draw+1);
            assert_eq!(c.run.rngs.combat_energy_costs.counter,if draw==7 {8}else{0});
            assert!(c.power_amount(owner,PowerId::Strength)>0);
        }
    }
}

/// GremlinHorn.AfterDeath draws after energy gain; Stratagem's selector pauses it.
#[test]
fn relic_draw_resumes_the_remaining_batch() {
    let mut c=setup(0);
    let mut r=Relic::new(RelicId::GremlinHorn);r.owner=0;c.run.relics.push(r);
    let e=c.enemies[0];
    // Leave a second enemy alive so the death-triggered draw is not suppressed.
    let (cr,ai)=c.create_monster(sts2_sim::tables::MonsterKind::SludgeSpinner,0);
    c.add_enemy(cr,ai);
    c.kill_creature(e);
    answer(&mut c,0);
    assert_eq!(c.players[0].hand.len(),2);
}

/// Vicious.AfterPowerAmountChanged draws when its owner's Vulnerable is applied.
#[test]
fn power_draw_resumes_after_a_shuffle_selector() {
    let mut c=setup(1);
    c.apply_power_to(1,PowerId::Vicious,2,Some(1));
    c.apply_power_to(c.enemies[0],PowerId::Vulnerable,1,Some(1));
    answer(&mut c,1);
    assert_eq!(c.players[1].hand.len(),3);
}
