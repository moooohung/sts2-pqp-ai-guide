use sts2_sim::{combat::Combat, rng::Rng, run::{RunManager, RunOptions}, tables::CardId};

fn battle() -> Combat {
    let run = RunManager::new(1, RunOptions::default()).run_ctx().clone();
    let mut c = Combat::new(run, 1);
    c.setup_encounter("SLUDGE_SPINNER_WEAK", &mut Rng::new(1));
    c.players[0].hand.clear();
    c.players[0].energy = 3;
    c
}

#[path = "cards_a/opening_draw_reverses_multiple_innates.rs"] mod innate;
#[path = "cards_a/autoplay_malaise_uses_unspent_energy_for_x.rs"] mod x_cost;
#[path = "cards_a/anger_discard_clone_inherits_enchantment.rs"] mod anger;
#[path = "cards_a/exhausting_enchanted_drum_grants_owner_energy.rs"] mod drum;
#[path = "cards_a/hand_of_greed_does_not_refuse_nonlethal_reattach_target.rs"] mod greed;
#[path = "cards_a/knife_trap_records_the_exhausted_shiv_as_a_play.rs"] mod knife_trap;
#[path = "cards_a/multiplayer_splash_can_offer_outrage.rs"] mod splash;
