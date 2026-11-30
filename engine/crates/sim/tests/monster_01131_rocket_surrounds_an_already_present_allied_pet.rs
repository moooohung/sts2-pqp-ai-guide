use sts2_sim::{combat::Combat, content::state_index, rng::Rng, run::{RunManager, RunOptions}, tables::{MonsterKind, PowerId}};

fn combat() -> Combat {
    let run = RunManager::new(7, RunOptions { ascension: 10, ..Default::default() });
    Combat::new(run.run_ctx().clone(), 1)
}

#[test]
fn rocket_surrounds_an_already_present_allied_pet() {
    let mut c = combat();
    let pet = c.summon_osty(0, 3).unwrap();
    c.setup_encounter("KAISER_CRAB_BOSS", &mut Rng::new(12));
    assert_eq!(c.power_amount(pet, PowerId::Surrounded), 1);
}
