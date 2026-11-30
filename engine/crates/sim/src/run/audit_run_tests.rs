use super::*;

macro_rules! case {
    ($name:ident) => { mod $name { include!(concat!("audit_run_tests/", stringify!($name), ".rs")); } };
}
case!(starting_ascenders_bane_records_floor_one);
case!(potion_reward_at_exact_tenth_is_rare);
case!(treasure_roll_at_exact_uncommon_ceiling_selects_rare_bag);
case!(removal_selector_opens_before_gold_is_spent);
case!(unknown_roll_equal_to_first_monster_threshold_enters_combat);
case!(unaffordable_choir_candidate_leaves_relic_bag_untouched);
case!(cook_action_describes_five_max_hp);
case!(first_removal_with_membership_card_costs_37_at_a0);
case!(purchasing_membership_reprices_current_removal);
case!(late_solo_merchant_prunes_disallowed_relics_before_rarity_fallback);
case!(glory_lantern_key_replaces_the_drawn_event_with_repy);
