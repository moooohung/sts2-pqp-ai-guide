use super::*;

#[test]
fn starting_ascenders_bane_records_floor_one() {
    let run = RunManager::new(113, RunOptions { ascension: 5, ..Default::default() });
    let bane = run.run_ctx().deck.iter().find(|c| c.id == CardId::AscendersBane).unwrap();
    assert_eq!(bane.floor_added_to_deck, Some(1));
}
