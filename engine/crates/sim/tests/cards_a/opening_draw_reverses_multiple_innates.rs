use super::*;

#[test]
fn opening_draw_reverses_multiple_innates() {
    let mut c = battle();
    c.players[0].draw.clear();
    c.players[0].turn_number = 0;
    let a = c.new_card(0, CardId::Backstab, false).unwrap();
    let b = c.new_card(0, CardId::Assassinate, false).unwrap();
    c.players[0].draw.extend([a, b]);
    c.start_player_turn();
    assert_eq!(c.fault, None);
    assert_eq!(c.players[0].hand.as_slice(), &[b, a]);
}
