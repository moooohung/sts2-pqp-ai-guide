use super::*;

#[test]
fn cook_action_describes_five_max_hp() {
    let mut run = RunManager::new(113, RunOptions::default());
    run.run_ctx_mut().relics.push(Relic::new(RelicId::MeatCleaver));
    run.enter_rest_site().unwrap();
    let mut actions = Vec::new();
    run.rest_actions(&mut actions);
    let cook = actions.iter().find(|a| a.option_id == Some("COOK")).unwrap();
    assert!(cook.description.unwrap().contains("5 Max HP"));
}
