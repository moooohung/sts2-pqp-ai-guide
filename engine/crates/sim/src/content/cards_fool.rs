//! Full Fool pool and tokens. Authority: Models/Cards in the 0.114.0 (ddceb879) decompile.
use super::kit;
use crate::{
    card::{CId, CostExpiry, KRef},
    choice::{ChoiceSrc, Resolver},
    combat::{Combat, PileKind, PilePos, Props, MAX_HAND_SIZE},
    damage::PostAttackArgs,
    fool::{runtime as r, specs},
    tables::*,
};

/// The original model entry: D declares `<NAME>_CARD` engine ids where a power shares the name.
fn entry(c: &Combat, k: KRef) -> &'static str {
    let id = c.cards[k as usize].id;
    card_info(id, false).map_or(id.name(), |info| info.entry)
}
fn value(c: &Combat, k: KRef, key: &str) -> i32 {
    let spec = specs::get(entry(c, k)).expect("Fool source spec");
    let &(_, base, up) = spec.vars.iter().find(|&&(name, _, _)| name == key).expect("Fool source variable");
    r::stat(c, k, key, base, up)
}
fn owner(c: &Combat, k: KRef) -> CId { c.cards[k as usize].owner }
fn power(c: &mut Combat, k: KRef, target: CId, id: PowerId, n: i32) -> Option<crate::creature::PRef> {
    r::apply(c, target, id, n, owner(c, k), Some(k))
}
fn generated(c: &mut Combat, k: KRef, recipient: CId, id: CardId, count: i32) -> Vec<KRef> {
    r::generate(c, recipient, owner(c, k), id, count, false, PileKind::Hand)
}
fn resolver(c: &Combat, k: KRef, step: u8) -> Resolver {
    Resolver { src: ChoiceSrc::Card(c.cards[k as usize].id), k, target: None, step, arg: 0 }
}
fn choose(c: &mut Combat, k: KRef, source: PileKind, cards: &[KRef], step: u8) {
    c.request_card_choice_for_player(owner(c, k), cards, source, resolver(c, k, step), false);
}
fn attack(c: &mut Combat, k: KRef, targets: &[CId], base: i32, hits: i32, arrow: bool) {
    let who = owner(c, k);
    let props = if arrow { Props::MOVE.or(Props::FROM_ARROW) } else { Props::MOVE };
    for _ in 0..c.attack_hit_count(k, hits).max(0) {
        if c.cr(who).is_dead() { break; }
        for &target in targets {
            if c.can_hit(target) {
                let damage = c.calculate_damage(base, Some(who), target, props);
                c.apply_damage_with_card_source(target, damage, props, Some(who), Some(k));
            }
        }
    }
}
fn timber_hit(c: &mut Combat, k: KRef, target: CId, amount: i32) {
    let who = owner(c, k);
    if c.cr(who).is_dead() { return; }
    let damage = c.calculate_damage(amount, Some(who), target, Props::MOVE);
    c.apply_damage_with_card_source(target, damage, Props::MOVE, Some(who), Some(k));
}
fn base_damage(c: &Combat, k: KRef) -> i32 { c.cards[k as usize].damage.unwrap_or_else(|| value(c, k, "damage")) }

/// The same live multiplier feeds the calculated damage/block preview and OnPlay.
/// Callers decide when to sample it (notably The Shot, after shooting the arrow).
pub(crate) fn calculated_multiplier(c: &Combat, k: KRef) -> Option<i32> {
    let card = &c.cards[k as usize];
    Some(match card.id {
        CardId::Anguish => c.players[card.owner].fool.sadness_generated,
        CardId::TheTower => c.run.total_floor,
        CardId::WahSymphony => c.pile_cards(card.owner).into_iter().filter(|&q| {
            let tags = r::tags(c, q);
            tags.contains(crate::fool::MelodyTags::CHO) || tags.contains(crate::fool::MelodyTags::KI)
        }).count() as i32,
        CardId::HarmonicShield => c.players[card.owner].fool.melody.melodies_this_turn(),
        _ => return None,
    })
}

fn calculated_amount(c: &Combat, k: KRef, extra: &str) -> i32 {
    value(c, k, "calculation_base") + value(c, k, extra)
        * calculated_multiplier(c, k).expect("calculated Fool card")
}

fn normal_attack(c: &mut Combat, k: KRef, target: Option<CId>) {
    if c.cards[k as usize].target == TargetType::AllEnemies {
        attack_all(c, k, base_damage(c, k), 1);
    } else {
        attack(c, k, &[target.expect("Fool enemy target")], base_damage(c, k), 1, false);
    }
}

/// DamageCmd.Attack(..).TargetingAllOpponents: each hit is one batched CreatureCmd.Damage.
fn attack_all(c: &mut Combat, k: KRef, base: i32, hits: i32) {
    let hits = c.attack_hit_count(k, hits).max(0);
    c.deal_card_damage_all_hits(k, base, hits);
}

/// Awaited commands stay on their owning PendingPlay, including nested autoplays.
#[derive(Clone, Debug)]
pub struct FoolSequence { pub card: KRef, steps: Vec<Step> }
#[derive(Clone, Debug)]
enum Step {
    Draw(i32),
    Generate(CId, CardId, i32),
    Apply(CId, PowerId, i32),
    Exhaust(KRef),
    Upgrade(KRef),
    Auto(KRef),
    AutoDraw(i32, bool),
    RandomHand(i32),
    Followup(fn(&mut Combat, KRef)),
}
fn sequence(c: &mut Combat, k: KRef, steps: impl IntoIterator<Item = Step>) {
    let mut seq = FoolSequence { card: k, steps: steps.into_iter().collect() };
    seq.steps.reverse();
    run_sequence(c, seq);
}
pub(crate) fn resume_sequence(c: &mut Combat, sequence: FoolSequence) { run_sequence(c, sequence); }
fn run_sequence(c: &mut Combat, mut seq: FoolSequence) {
    let k = seq.card;
    let who = owner(c, k);
    if c.pending_choice.is_some() || c.signalled_setup_choice.is_some() {
        let frame = c.pending_play.iter_mut().rev().find(|frame| frame.card == k)
            .expect("Fool continuation requires its owning play");
        assert!(frame.fool_sequence.is_none());
        frame.fool_sequence = Some(seq);
        return;
    }
    while let Some(step) = seq.steps.pop() {
        match step {
            Step::Draw(n) => { c.draw_cards_at_end_of_play(who, n); }
            Step::Generate(target, id, n) => { generated(c, k, target, id, n); }
            Step::Apply(target, id, n) => { power(c, k, target, id, n); }
            Step::Exhaust(card) => kit::exhaust(c, card),
            Step::Upgrade(card) => c.upgrade_card(card),
            Step::Auto(card) => { c.auto_play_card(card, None, false); }
            Step::AutoDraw(count, upgraded) => {
                c.auto_play_from_draw_with_modifier(who, count.max(0) as usize, false,
                    upgraded.then_some(upgrade_autoplay as fn(&mut Combat, KRef)));
            }
            Step::RandomHand(remaining) => {
                if remaining > 0 {
                    let mut candidates: Vec<_> = c.players[who].hand.iter().copied()
                        .filter(|&q| c.card_keywords(q) & KW_UNPLAYABLE == 0).collect();
                    c.dotnet_sort_combat_cards(&mut candidates);
                    c.run.rngs.combat_card_selection.shuffle(&mut candidates);
                    seq.steps.push(Step::RandomHand(remaining - 1));
                    if let Some(&card) = candidates.first() { c.auto_play_card(card, None, false); }
                }
            }
            Step::Followup(run) => run(c, k),
        }
        if c.fault.is_some() { return; }
        if c.pending_choice.is_some() || c.signalled_setup_choice.is_some() {
            if !seq.steps.is_empty() {
                let frame = c.pending_play.iter_mut().rev().find(|frame| frame.card == k)
                    .expect("Fool continuation requires its owning play");
                assert!(frame.fool_sequence.is_none());
                frame.fool_sequence = Some(seq);
            }
            return;
        }
    }
}
fn upgrade_autoplay(c: &mut Combat, card: KRef) { c.upgrade_card(card); }

pub(crate) fn tarot_pool(c: &mut Combat) -> Vec<CardId> {
    let mut out = Vec::new();
    for &name in specs::TAROT {
        let Some(id) = r::card_id(name) else {
            c.unported("Fool Tarot identity/metadata pending"); return Vec::new();
        };
        // All 22 source Tarot cards inherit the unconstrained Standard predicate.
        out.push(id);
    }
    out
}
pub(crate) fn transform_cards(c: &mut Combat, cards: &[KRef], id: CardId, upgraded: bool) {
    kit::transform_cards_in_pile(c, cards, id, upgraded);
}

pub(crate) fn play(c: &mut Combat, k: KRef, target: Option<CId>) -> bool {
    let name = entry(c, k);
    if specs::get(name).is_none() { return false; }
    let who = owner(c, k);
    let simple_power = match name {
        "ALL_IS_WELL" => Some((PowerId::AllIsWell, "all_is_well_power")),
        "ARCHERY" => Some((PowerId::Archery, "aim_power")),
        "COMPOST" => Some((PowerId::Compost, "energy")),
        "COVERING_FIRE" => Some((PowerId::CoveringFire, "covering_fire_power")),
        "ECSTASY" => Some((PowerId::Ecstasy, "cards")),
        "ENSEMBLE" => Some((PowerId::Ensemble, "cards")),
        "EXPLOSIVE_ARROWS" => Some((PowerId::ExplosiveArrows, "explosive_arrows_power")),
        "HIDDEN_ROOTS" => Some((PowerId::HiddenRoots, "hidden_roots_power")),
        "HONING" => Some((PowerId::Honing, "honing_power")),
        "KI_VERSE" => Some((PowerId::KiVerse, "ki_verse_power")),
        "LOST_LUTE" => Some((PowerId::LostLute, "lost_lute_power")),
        "LULLABY" => Some((PowerId::Lullaby, "lullaby_power")),
        "MOTIF" => Some((PowerId::Motif, "motif_power")),
        "QUIETUS" => Some((PowerId::Quietus, "quietus_power")),
        "SERRATED_ARROWS" => Some((PowerId::SerratedArrows, "serrated_arrows_power")),
        "SIMPLETON" => Some((PowerId::Simpleton, "simpleton_power")),
        "SONG_PATH" => Some((PowerId::SongPath, "song_path_power")),
        "TUNE" => Some((PowerId::Tune, "cards")),
        "VIOLENT_CHORD" => Some((PowerId::ViolentChord, "violent_chord_power")),
        "YAH" => Some((PowerId::Yah, "energy")),
        _ => None,
    };
    if let Some((id, key)) = simple_power {
        power(c, k, who, id, value(c, k, key)); return true;
    }
    match name {
        "STRIKE_FOOL" | "CODA" | "JUSTICE" | "THE_CHARIOT" | "WAH_SWEEP" | "WAH_HAMMER" => normal_attack(c, k, target),
        "FOOLISH_SHOT" | "QUICK_SHOT" | "HEAVY_SHOT" | "SKY_SHOT" | "DIVINE_SHOT"
        | "TRICK_SHOT" | "RAPID_SHOT" | "TWIN_SHOT" | "REPEAT_SHOT" | "MELODIC_SHOT" | "BLOSSOM_SHOT"
        | "HOBBLING_SHOT" | "RAIN_SHOT" | "THE_SHOT" => shot(c, k, target.expect("Fool shot target")),
        "ARROW_STAB" | "BOW_SMACK" | "KI_HOP" | "KI_WHIP" | "DISLIKE_YOU" | "EPIC_RETRIEVAL"
        | "PUNCH_OF_JOY" | "MOURNING_BLOW" | "SORROWFUL_STRIKE" | "STEADY_CADENCE"
        | "WAH_TOUCH" | "WAH_CHO_KI" | "WAH_KI" => {
            let target = target.expect("Fool attack target");
            let snapshot = i32::from(r::is_impaled(c, target));
            let hits = if name == "WAH_KI" { value(c, k, "hit_count") } else { 1 };
            attack(c, k, &[target], base_damage(c, k), hits, false);
            c.after_card_attack_with(k, target, PostAttackArgs { n: snapshot, ..Default::default() }, attack_done);
        }
        // Timber.cs (0.114.0): two CreatureCmd.Damage calls in one AttackContext, so one
        // BeforeAttack/AfterAttack pair (and one Gigantification activation) covers both.
        "TIMBER" => {
            let target = target.expect("Timber target");
            c.begin_attack_context(k);
            timber_hit(c, k, target, base_damage(c, k));
            let killed = c.scope_attack_results().iter().any(|r| r.was_target_killed);
            c.after_card_damage(k, target, PostAttackArgs { n: i32::from(killed), ..Default::default() }, |c, k, _, args| {
                if args.n == 0 { return; }
                let amount = value(c, k, "on_kill_damage");
                c.deal_card_damage_all_hits(k, amount, 1);
            });
        }
        "NAIL" => {
            let target = target.expect("Nail target");
            if r::is_impaled(c, target) {
                normal_attack(c, k, Some(target));
                c.after_card_attack(k, target, |c, k, target, _| {
                    let target = target.unwrap();
                    sequence(c, k, [Step::Apply(target,PowerId::Weak,value(c,k,"power")),
                        Step::Apply(target,PowerId::Vulnerable,value(c,k,"power"))]);
                });
            }
        }
        "ANGUISH" | "WAH_SYMPHONY" | "THE_TOWER" => {
            let base = calculated_amount(c, k, "extra_damage");
            if name == "WAH_SYMPHONY" { attack_all(c,k,base,1); } else { attack(c,k,&[target.unwrap()],base,1,false); }
        }
        "RHYTHM_STRIKE" => {
            let hits = value(c,k,"calculation_base") + value(c,k,"calculation_extra") * c.players[who].fool.melody.melodies_this_turn();
            attack(c,k,&[target.unwrap()],base_damage(c,k),hits,false);
        }
        "WAH_BLAST" => {
            let history = &c.players[who].fool.melody;
            let hits = if history.played(crate::fool::MelodyTags::CHO) || history.played(crate::fool::MelodyTags::KI) {2} else {1};
            attack_all(c,k,base_damage(c,k),hits);
        }
        "WAH_CHO" => {
            kit::block(c,k);
            normal_attack(c,k,target);
        }
        "DEFEND_FOOL" | "WHISTLING_ARROWS" | "TEMPERANCE" => { kit::block(c,k); }
        "CHO_FIRM" | "CHO_LIMBS" => {
            let gains = if name == "CHO_LIMBS" || c.available_arrows(who) > 0 {2} else {1};
            for _ in 0..gains { kit::block(c,k); }
        }
        "CHO_READY" | "CHO_BARBS" | "CHO_KI" | "CHO_CHORUS" => {
            let stretch = r::amount(c,who,PowerId::Stretch);
            kit::block(c,k);
            match name {
                "CHO_READY" => { power(c,k,who,PowerId::Aim,value(c,k,"aim_power")); }
                "CHO_BARBS" => { power(c,k,who,PowerId::ChoBarbs,value(c,k,"cho_barbs_power")); }
                "CHO_KI" => { if stretch>0 {power(c,k,who,PowerId::Stretch,stretch);} }
                _ => {
                    let cards:Vec<_>=c.players[who].hand.iter().copied()
                        .filter(|&q|r::has_tag(c,q,CardTag::Wah)||r::has_tag(c,q,CardTag::Ki)).collect();
                    sequence(c,k,cards.into_iter().map(Step::Auto));
                }
            }
        }
        "HARMONIC_SHIELD" => {
            let block = calculated_amount(c, k, "calculation_extra");
            kit::block_base(c,k,block);
        }
        "BOUNCE" | "DEEP_STRETCH" | "NOCK" => {
            let (id, key) = if name=="NOCK" {(PowerId::Aim,"aim_power")} else {(PowerId::Stretch,"stretch_power")};
            power(c,k,who,id,value(c,k,key));
            if name=="DEEP_STRETCH" {sequence(c,k,[Step::Draw(value(c,k,"cards"))]);}
        }
        "BRACE" => {
            for _ in 0..c.cards[k as usize].energy_spent {power(c,k,who,PowerId::Aim,value(c,k,"aim_power"));}
        }
        "QUIVER" => {for _ in 0..value(c,k,"repeat"){c.gain_arrow_slot(who);}}
        "BRIGHTEN_UP" => sequence(c,k,[Step::Generate(who,CardId::Sadness,value(c,k,"sadness")),Step::Generate(who,CardId::Joy,value(c,k,"joy"))]),
        "JEST" => {kit::block(c,k); generated(c,k,who,CardId::Sadness,value(c,k,"cards"));}
        "RUMMAGE" => sequence(c,k,[Step::Draw(value(c,k,"cards")),Step::Generate(who,CardId::Sadness,1)]),
        "ENCORE" => {
            kit::gain_energy(c,who,value(c,k,"energy"));
            sequence(c,k,[Step::Draw(value(c,k,"cards")),Step::Apply(who,PowerId::Encore,value(c,k,"encore_power"))]);
        }
        "ENNUI" => {if let Some(p)=power(c,k,who,PowerId::Ennui,value(c,k,"ennui_power")){c.powers[p as usize].vars[0]+=1;}}
        "MYTHIC_FORM" => {power(c,k,who,PowerId::MythicForm,1);}
        "SHOW_OFF" => {
            power(c,k,who,PowerId::Aim,value(c,k,"aim_power"));
            if let Some(p)=power(c,k,who,PowerId::ShowOff,value(c,k,"show_off_power")){c.powers[p as usize].vars[0]=k as i32+1;}
        }
        "ENRAPTURE" => {
            let target=target.unwrap();
            sequence(c,k,[Step::Apply(target,PowerId::Vigor,value(c,k,"vigor")),Step::Apply(target,PowerId::Stretch,value(c,k,"stretch_power"))]);
        }
        "YOGA" => {
            let steps:Vec<_>=c.teammates_of(who).into_iter().filter(|&p|c.players.is_player(p)&&c.cr(p).is_alive())
                .map(|p|Step::Apply(p,PowerId::Stretch,value(c,k,"stretch_power"))).collect();
            sequence(c,k,steps);
        }
        "SELF_DEPRECATE" => {
            let mut steps=vec![Step::Generate(who,CardId::Sadness,value(c,k,"sadness"))];
            steps.extend(c.teammates_of(who).into_iter().filter(|&p|p!=who&&c.players.is_player(p)&&c.cr(p).is_alive())
                .map(|p|Step::Generate(p,CardId::Joy,value(c,k,"joy"))));
            sequence(c,k,steps);
        }
        "KI_REST" => {
            let melody=&c.players[who].fool.melody;
            let retain=melody.played(crate::fool::MelodyTags::WAH)||melody.played(crate::fool::MelodyTags::CHO);
            let mut steps=vec![Step::Apply(who,PowerId::EnergyNextTurn,value(c,k,"energy"))];
            if retain{steps.push(Step::Apply(who,PowerId::RetainHand,1));}
            sequence(c,k,steps);
        }
        "VITRIOL" => sequence(c,k,[Step::Apply(target.unwrap(),PowerId::Weak,value(c,k,"weak")),Step::Generate(who,CardId::Sadness,value(c,k,"cards"))]),
        "UPROOT" | "WREST" | "RECALL" => {
            let target=target.unwrap();
            if c.players[who].fool.arrows.is_impaled(target) {
                c.retrieve_all_arrows(who,target,Some(k));
                match name {
                    "UPROOT" => {power(c,k,target,PowerId::Vulnerable,value(c,k,"vulnerable"));}
                    "WREST" => sequence(c,k,[Step::Draw(value(c,k,"cards"))]),
                    _ => {}
                }
            }
        }
        "OPTIMISM" => {
            let sadness:Vec<_>=c.players[who].hand.iter().copied().filter(|&q|c.cards[q as usize].id==CardId::Sadness).collect();
            let count=sadness.len() as i32;
            let mut steps:Vec<_>=sadness.into_iter().map(Step::Exhaust).collect();
            if count>0{steps.push(Step::Draw(count));}
            sequence(c,k,steps);
        }
        "LOCKED_IN" => {
            let cards:Vec<_>=kit::draw_selector_order(c,who).into_iter().filter(|&q|r::has_tag(c,q,CardTag::Shoot)).collect();
            choose(c,k,PileKind::Draw,&cards,0);
        }
        "KI_CHANT" => ki_chant(c,k),
        "BLOT_OUT_THE_SKY" => {
            let Some(pool) = crate::fool::potions::character_combat_pool(c, crate::character::Character::Fool) else { return true; };
            let pool:Vec<_>=pool.into_iter().filter(|&id|card_info(id,false).is_some_and(|i|i.tags.contains(&CardTag::Shoot))).collect();
            let cards=c.generate_pool_cards(who,&pool,1,true);
            for &card in &cards{c.cards[card as usize].set_energy_cost(0,CostExpiry::Turn,false);}
            c.add_generated_card_batch_by(&cards,PileKind::Hand,PilePos::Bottom,Some(who));
        }
        "FLORESCENCE" => {
            let cards = c.players[who].hand.to_vec();
            choose(c, k, PileKind::Hand, &cards, 4);
        }
        "GROWTH" => {
            kit::block(c, k);
            let mut sadness: Vec<_> = c.players[who].hand.iter().copied()
                .filter(|&q| c.cards[q as usize].id == CardId::Sadness).collect();
            if !sadness.is_empty() {
                c.dotnet_sort_combat_cards(&mut sadness);
                c.run.rngs.combat_card_selection.shuffle(&mut sadness);
                let clone = c.create_clone(k);
                let replacement = c.cards.len() as KRef;
                c.cards.push(clone);
                kit::transform_into_created(c, sadness[0], replacement);
            }
        }
        "JOY" => {kit::gain_energy(c,who,value(c,k,"energy"));sequence(c,k,[Step::Draw(value(c,k,"cards"))]);}
        "DEATH" => {power(c,k,target.unwrap(),PowerId::Doom,value(c,k,"doom"));}
        "STRENGTH" => {power(c,k,who,PowerId::Strength,value(c,k,"strength"));}
        "JUDGEMENT" => {
            let target=target.unwrap();
            if c.cr(target).is_alive()&&c.cr(target).hp<=value(c,k,"threshold"){c.set_current_hp(target,0);}
        }
        "THE_EMPEROR" => kit::gain_energy(c,who,value(c,k,"energy")),
        "THE_EMPRESS" => {
            let target=target.unwrap();
            sequence(c,k,[Step::Apply(target,PowerId::Weak,value(c,k,"power")),Step::Apply(target,PowerId::Vulnerable,value(c,k,"power"))]);
        }
        "THE_HANGED_MAN" => {
            // CreatureCmd.Damage with the owner as dealer, outside any AttackCommand.
            let props=Props::UNBLOCKABLE.or(Props::UNPOWERED).or(Props::MOVE);
            let damage=c.modify_damage(value(c,k,"hp_loss"),Some(who),who,props,Some(k));
            c.apply_damage_with_card_source(who,damage,props,Some(who),Some(k));
            c.after_card_damage(k,Some(who),Default::default(),|c,k,_,_|{power(c,k,owner(c,k),PowerId::Ambergris,1);});
        }
        "THE_HIGH_PRIESTESS" => sequence(c,k,[Step::Draw(value(c,k,"cards"))]),
        "THE_STAR" => sequence(c,k,[Step::Apply(who,PowerId::EnergyNextTurn,value(c,k,"energy")),Step::Apply(who,PowerId::DrawCardsNextTurn,value(c,k,"cards"))]),
        "THE_SUN" => sequence(c,k,[Step::Draw(value(c,k,"cards")),Step::Followup(sun_done)]),
        "THE_MAGICIAN" => {
            let repeat=value(c,k,"repeat");
            c.add_orb_slots(who,repeat);
            for _ in 0..repeat{c.channel_random_orb(who);}
        }
        "THE_MOON" => {
            let count=MAX_HAND_SIZE.saturating_sub(c.players[who].hand.len()) as i32;
            let cards=generated(c,k,who,CardId::Shiv,count);
            if c.cards[k as usize].upgraded{sequence(c,k,cards.into_iter().map(Step::Upgrade));}
        }
        "THE_HIEROPHANT" => {
            let cards=c.generate_unlocked_colorless_cards(who,value(c,k,"cards").max(0)as usize);
            c.add_generated_card_batch_by(&cards, PileKind::Hand, PilePos::Bottom, Some(who));
        }
        "THE_LOVERS" => lovers(c,k),
        "THE_WORLD" => {
            let count=value(c,k,"cards").max(0).min(MAX_HAND_SIZE.saturating_sub(c.players[who].hand.len())as i32)as usize;
            let mut cards=c.players[who].discard.clone();
            c.run.rngs.combat_card_selection.shuffle(&mut cards);
            cards.truncate(count);
            c.move_cards_to_pile(&cards,PileKind::Hand,PilePos::Bottom);
        }
        "WHEEL_OF_FORTUNE" => {
            let cards=c.players[who].hand.to_vec();
            c.discard_cards(who,&cards,value(c,k,"cards"));
        }
        "THE_FOOL" => sequence(c,k,[Step::RandomHand(value(c,k,"cards"))]),
        "THE_DEVIL" => {
            let cards=c.players[who].hand.to_vec();
            let count=cards.len()as i32;
            let mut steps:Vec<_>=cards.into_iter().map(Step::Exhaust).collect();
            steps.push(Step::AutoDraw(count,c.cards[k as usize].upgraded));
            sequence(c,k,steps);
        }
        "THE_HERMIT" => {let cards=c.players[who].hand.to_vec();choose(c,k,PileKind::Hand,&cards,3);}
        "SADNESS" | "AMNESIA" => {}
        _ => unreachable!("Every E source spec must have a card body"),
    }
    true
}

fn shot(c:&mut Combat,k:KRef,target:CId){
    if c.cr(target).is_dead(){return;}
    let who=owner(c,k);
    let name=entry(c,k);
    let hits=match name{
        "RAPID_SHOT"|"TWIN_SHOT"=>value(c,k,"hit_count"),
        "REPEAT_SHOT"=>c.cards[k as usize].energy_spent,
        "MELODIC_SHOT"=>value(c,k,"calculation_base")+value(c,k,"calculation_extra")*c.players[who].fool.melody.melodies_this_turn(),
        _=>1,
    };
    if name=="REPEAT_SHOT"&&hits<=0{return;}
    let Some(slot)=c.try_shoot_arrow(who,Some(k))else{return;};
    if c.cr(target).is_dead(){c.retrieve_arrow(who,slot);trick_shot_draw(c,k);return;}
    let base = base_damage(c, k);
    let args=PostAttackArgs{n:slot as i32,..Default::default()};
    if name=="RAIN_SHOT"{
        c.begin_attack_context(k);
        let props=Props::MOVE.or(Props::FROM_ARROW);
        let damage=c.calculate_damage(base,Some(who),target,props);
        c.apply_damage_with_card_source(target,damage,props,Some(who),Some(k));
        c.after_card_damage(k,Some(target),args,rain_primary_done);
    }else{
        attack(c,k,&[target],base,hits,true);
        c.after_card_attack_with(k,target,args,shot_done);
    }
}
fn rain_primary_done(c:&mut Combat,k:KRef,target:Option<CId>,args:&PostAttackArgs){
    let who=owner(c,k);
    let result=c.scope_attack_results().first().copied();
    r::remove(c,who,PowerId::Aim);r::remove(c,who,PowerId::Quietus);
    if let Some(result)=result{
        for teammate in c.teammates_of(result.receiver){
            if Some(teammate)!=target&&c.can_hit(teammate){
                c.deal_cap_only_damage(who,teammate,result.total()+result.overkill,Props::MOVE,Some(k));
            }
        }
    }
    c.after_card_damage(k,target,PostAttackArgs{n:args.n,..Default::default()},rain_impale_done);
}
/// RainShot.cs: ArrowCmd.ImpaleTarget attaches the arrow after its action, then the
/// AttackContext is disposed (Hook.AfterAttack).
fn rain_impale_done(c:&mut Combat,k:KRef,target:Option<CId>,args:&PostAttackArgs){
    shot_done(c,k,target,args);
    c.after_card_attack(k,target,|_,_,_,_|{});
}
fn shot_done(c:&mut Combat,k:KRef,target:Option<CId>,args:&PostAttackArgs){
    let target=target.unwrap();let who=owner(c,k);
    if entry(c,k)=="BLOSSOM_SHOT"{
        let amount=args.results.iter().map(|r|r.total()+r.overkill).sum();
        power(c,k,who,PowerId::Stretch,amount);
    }
    c.impale_arrow(who,args.n as usize,target,Some(k));
    if entry(c,k)=="HOBBLING_SHOT"{
        sequence(c,k,[Step::Apply(target,PowerId::Weak,value(c,k,"power")),Step::Apply(target,PowerId::Vulnerable,value(c,k,"power"))]);
    }
    trick_shot_draw(c,k);
}
/// TrickShot draws once ShootArrowAtTarget reports that an arrow was shot.
fn trick_shot_draw(c:&mut Combat,k:KRef){
    if entry(c,k)=="TRICK_SHOT"{sequence(c,k,[Step::Draw(value(c,k,"cards"))]);}
}
fn attack_done(c:&mut Combat,k:KRef,target:Option<CId>,args:&PostAttackArgs){
    let who=owner(c,k);let target=target.unwrap();
    match entry(c,k){
        "BOW_SMACK"=>{if args.n!=0{kit::gain_energy(c,who,value(c,k,"energy"));}}
        "KI_HOP"=>{if args.n!=0{sequence(c,k,[Step::Draw(value(c,k,"cards"))]);}}
        "ARROW_STAB"=>{power(c,k,who,PowerId::Aim,value(c,k,"aim_power"));}
        "DISLIKE_YOU"=>{power(c,k,target,PowerId::DislikeYou,value(c,k,"dislike_you_power"));}
        "KI_WHIP"=>{power(c,k,who,PowerId::EnergyNextTurn,value(c,k,"energy"));}
        "WAH_TOUCH"=>{power(c,k,target,PowerId::Vulnerable,value(c,k,"vulnerable"));}
        "SORROWFUL_STRIKE"=>{generated(c,k,who,CardId::Sadness,value(c,k,"cards"));}
        "WAH_CHO_KI"=>{kit::block(c,k);sequence(c,k,[Step::Draw(value(c,k,"cards"))]);}
        "WAH_KI"=>{let cards=c.players[who].discard.clone();choose(c,k,PileKind::Discard,&cards,1);}
        "STEADY_CADENCE"=>{
            let count=value(c,k,"calculation_base")+value(c,k,"calculation_extra")*c.players[who].fool.melody.melodies_this_turn();
            sequence(c,k,[Step::Draw(count)]);
        }
        "PUNCH_OF_JOY"=>{
            let mut cards:Vec<_>=c.players[who].hand.iter().copied().filter(|&q|c.cards[q as usize].id==CardId::Sadness).collect();
            if !cards.is_empty(){
                // StableShuffle sorts by CardModel.CompareTo with combat-resolved costs.
                c.dotnet_sort_combat_cards(&mut cards);
                c.run.rngs.combat_card_selection.shuffle(&mut cards);
                cards.truncate(value(c,k,"cards").max(0) as usize);
                kit::transform_cards_in_pile(c,&cards,CardId::Joy,false);
            }
        }
        "MOURNING_BLOW"=>{
            if c.play_is_last_in_series(){
                c.cards[k as usize].cv.fool_transform_after_play=c.new_card(who,CardId::Sadness,false);
            }
        }
        "EPIC_RETRIEVAL"=>{}
        _=>unreachable!(),
    }
}
fn sun_done(c:&mut Combat,k:KRef){
    let who=owner(c,k);kit::gain_energy(c,who,value(c,k,"energy"));
    // CardPileCmd.AddToCombatAndPreview<Soot>: creates and adds each card before the next.
    if c.cr(who).is_dead(){return;}
    for _ in 0..2{
        let Some(card)=c.new_card(who,CardId::Soot,false)else{continue;};
        c.add_generated_card_batch_by(&[card],PileKind::Draw,PilePos::Random,Some(who));
    }
}
fn lovers(c:&mut Combat,k:KRef){
    let who=owner(c,k);
    let original=c.players[who].character;
    let mut pool=Vec::new();
    let sources=crate::fool::potions::source_characters(c);
    for &character in &sources{
        if Some(character)==original&&sources.len()>1{continue;}
        let Some(cards)=crate::fool::potions::character_combat_pool(c,character)else{return;};
        for id in cards {
            let Some(info)=card_info(id,false)else{c.unported("The Lovers card factory missing");return;};
            if info.gen_combat{pool.push(id);}
        }
    }
    let count=MAX_HAND_SIZE.saturating_sub(c.players[who].hand.len());
    let cards=c.generate_pool_cards(who,&pool,count,false);
    if c.cards[k as usize].upgraded{for &card in &cards{c.upgrade_card(card);}}
    c.add_generated_card_batch_by(&cards,PileKind::Hand,PilePos::Bottom,Some(who));
}
fn ki_chant(c:&mut Combat,k:KRef){
    let who=owner(c,k);
    let count=value(c,k,"cards")as usize;
    let existing=c.players[who].draw.clone();
    if existing.is_empty()||(existing.len()<count&&!c.players[who].discard.is_empty()){
        c.shuffle_piles(who);
        if !existing.is_empty(){
            chant_state(c,k).prefix=existing;
        }
        if c.pending_choice.is_some(){sequence(c,k,[Step::Followup(chant_choose)]);return;}
    }
    chant_choose(c,k);
}
fn chant_state(c:&mut Combat,k:KRef)->&mut crate::fool::ChantState{
    let who=owner(c,k);
    let states=&mut c.players[who].fool.chants;
    let index=states.iter().position(|s|s.card==k).unwrap_or_else(||{
        states.push(crate::fool::ChantState{card:k,prefix:Vec::new(),top:Vec::new()});
        states.len()-1
    });
    &mut states[index]
}
fn chant_choose(c:&mut Combat,k:KRef){
    let who=owner(c,k);
    let existing=std::mem::take(&mut chant_state(c,k).prefix);
    for card in existing.into_iter().rev(){
        if c.card_pile(card)==PileKind::Draw{c.move_card_to_pile(card,PileKind::Draw,PilePos::Top);}
    }
    let cards:Vec<_>=c.players[who].draw.iter().copied().take(value(c,k,"cards")as usize).collect();
    chant_state(c,k).top=cards.clone();
    let ordered:Vec<_>=kit::draw_selector_order(c,who).into_iter().filter(|q|cards.contains(q)).collect();
    choose(c,k,PileKind::Draw,&ordered,2);
}
pub(crate) fn resolve(c:&mut Combat,resolver:Resolver,selected:&[KRef])->bool{
    let ChoiceSrc::Card(id)=resolver.src else{return false;};
    if specs::get(card_info(id,false).map_or(id.name(),|info|info.entry)).is_none(){return false;}
    let k=resolver.k;let who=owner(c,k);
    match resolver.step{
        0=>{for &q in selected{kit::move_to_hand(c,q);}}
        1=>{for &q in selected{c.move_card_to_pile(q,PileKind::Draw,PilePos::Top);}}
        2=>{
            for &q in selected{kit::move_to_hand(c,q);}
            let remaining:Vec<_>=std::mem::take(&mut chant_state(c,k).top).into_iter()
                .filter(|q|!selected.contains(q)&&c.card_pile(*q)==PileKind::Draw).collect();
            c.players[who].fool.chants.retain(|state|state.card!=k);
            c.discard_combat_pile_cards(who,&remaining);
        }
        3=>{
            let mut steps=Vec::new();
            for &q in selected{
                if c.cards[q as usize].card_type==CardType::Curse{steps.push(Step::Exhaust(q));}
                else{c.discard_cards(who,&[q],0);}
            }
            steps.push(Step::Draw(value(c,k,"cards")));sequence(c,k,steps);
        }
        4=>{
            kit::transform_cards_in_pile(c, selected, CardId::TheShot, c.cards[k as usize].upgraded);
        }
        _=>return false,
    }
    true
}
pub(crate) fn energy_cost(c:&Combat,k:KRef,cost:i32)->i32{
    let h=&c.players[owner(c,k)].fool.melody;
    match entry(c,k){
        "CODA"=>(cost-2*h.melodies_this_turn()).max(0),
        "CHO_LIMBS" if h.played(crate::fool::MelodyTags::WAH)||h.played(crate::fool::MelodyTags::KI)=>(cost-2).max(0),
        _=>cost,
    }
}
pub(crate) fn damage_multiplier(c:&Combat,k:KRef,target:Option<CId>)->f64{
    if entry(c,k)=="WAH_HAMMER"&&target.is_some_and(|t|r::is_impaled(c,t)){2.0}else{1.0}
}
pub(crate) fn result_pile(c:&Combat,k:KRef,pile:PileKind)->PileKind{
    if pile!=PileKind::Discard{return pile;}
    match entry(c,k){
        "MOURNING_BLOW"=>PileKind::Hand,
        _=>pile,
    }
}
pub(crate) fn bounce_before_draw(c:&mut Combat,k:KRef,player:CId){
    if entry(c,k)=="BOUNCE"&&owner(c,k)==player
        &&c.hist.finished_plays.iter().any(|&(owner,turn,card)|owner==player&&turn==c.players[player].turn_number-1&&card==k)
        &&c.card_pile(k)!=PileKind::Hand{
        c.move_card_to_pile(k,PileKind::Hand,PilePos::Bottom);
    }
}
