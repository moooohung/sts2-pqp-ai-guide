//! Evaluated canonical integer variables and upgrades from 0.114.0 Fool cards; the first
//! 91 entries follow FoolCardPool.GenerateAllCards.
//! This is factory input, never parity-test expected output.
//! Keys use the existing runtime-table snake_case schema.
#[derive(Clone, Copy, Debug)]
pub struct CardSpec {
    pub id: &'static str,
    pub costs: [i32; 2],
    pub kind: &'static str,
    pub rarity: &'static str,
    pub target: &'static str,
    pub tags: &'static [&'static str],
    pub keywords: [u16; 2],
    pub flags: u16,
    pub vars: &'static [(&'static str, i32, i32)],
}
pub const EXHAUST: u16 = 1;
pub const RETAIN: u16 = 2;
pub const UNPLAYABLE: u16 = 4;
pub const INNATE: u16 = 8;
pub const ETHEREAL: u16 = 16;
pub const X_COST: u16 = 1;
pub const GAINS_BLOCK: u16 = 2;
pub const NO_COMBAT_GENERATION: u16 = 4;
pub const NO_UPGRADE: u16 = 8;
pub const MULTIPLAYER_ONLY: u16 = 16;
macro_rules! s {
    ($id:literal,$cost:expr,$up:expr,$kind:ident,$rarity:ident,$target:ident,
     $tags:expr,$kw:expr,$kwup:expr,$flags:expr,[$(($key:literal,$base:expr,$upvar:expr)),* $(,)?]) => {
        CardSpec { id:$id,costs:[$cost,$up],kind:stringify!($kind),rarity:stringify!($rarity),
            target:stringify!($target),tags:$tags,keywords:[$kw,$kwup],flags:$flags,
            vars:&[$(($key,$base,$upvar)),*] }
    }
}
pub const CARDS: &[CardSpec] = &[
    s!("ALL_IS_WELL",1,1,POWER,UNCOMMON,SELF,&[],0,0,0,[("all_is_well_power",4,6)]),
    s!("ANGUISH",1,1,ATTACK,UNCOMMON,ANY_ENEMY,&[],0,0,0,[("calculation_base",6,7),("extra_damage",6,7),("calculated_damage",0,0)]),
    s!("ARCHERY",1,1,POWER,RARE,SELF,&[],0,0,0,[("aim_power",6,8)]),
    s!("ARROW_STAB",2,2,ATTACK,COMMON,ANY_ENEMY,&[],0,0,0,[("damage",13,15),("aim_power",6,8)]),
    s!("BLOSSOM_SHOT",2,2,ATTACK,UNCOMMON,ANY_ENEMY,&["SHOOT"],0,0,0,[("damage",11,14)]),
    s!("BLOT_OUT_THE_SKY",1,0,SKILL,UNCOMMON,SELF,&[],EXHAUST,EXHAUST,0,[]),
    s!("BOUNCE",1,1,SKILL,RARE,SELF,&[],0,0,0,[("stretch_power",8,11)]),
    s!("BOW_SMACK",1,1,ATTACK,COMMON,ANY_ENEMY,&[],0,0,0,[("damage",8,11),("energy",1,1)]),
    s!("BRACE",0,0,SKILL,UNCOMMON,SELF,&[],0,0,X_COST,[("aim_power",8,11)]),
    s!("BRIGHTEN_UP",1,1,SKILL,RARE,SELF,&[],EXHAUST,EXHAUST,0,[("joy",2,3),("sadness",2,2)]),
    s!("CHO_BARBS",1,1,SKILL,COMMON,SELF,&["CHO"],0,0,GAINS_BLOCK,[("block",8,10),("cho_barbs_power",2,3)]),
    s!("CHO_CHORUS",3,3,SKILL,RARE,SELF,&["CHO"],0,0,GAINS_BLOCK,[("block",14,18)]),
    s!("CHO_FIRM",1,1,SKILL,COMMON,SELF,&["CHO"],0,0,GAINS_BLOCK,[("block",5,7)]),
    s!("CHO_KI",1,1,SKILL,UNCOMMON,SELF,&["CHO","KI"],0,0,GAINS_BLOCK,[("block",8,11)]),
    s!("CHO_LIMBS",2,2,SKILL,UNCOMMON,SELF,&["CHO"],0,0,GAINS_BLOCK,[("block",5,7)]),
    s!("CHO_READY",1,1,SKILL,COMMON,SELF,&["CHO"],0,0,GAINS_BLOCK,[("block",7,9),("aim_power",3,4)]),
    s!("CODA",6,6,ATTACK,RARE,ANY_ENEMY,&[],0,0,0,[("damage",40,55)]),
    s!("COMPOST",0,0,POWER,UNCOMMON,SELF,&[],0,0,MULTIPLAYER_ONLY,[("energy",1,2)]),
    s!("COVERING_FIRE",1,1,POWER,RARE,SELF,&[],0,0,MULTIPLAYER_ONLY,[("covering_fire_power",8,11)]),
    s!("DEEP_STRETCH",1,1,SKILL,COMMON,SELF,&[],0,0,0,[("cards",1,1),("stretch_power",7,10)]),
    s!("DEFEND_FOOL",1,1,SKILL,BASIC,SELF,&["DEFEND"],0,0,GAINS_BLOCK,[("block",5,8)]),
    s!("DISLIKE_YOU",1,1,ATTACK,UNCOMMON,ANY_ENEMY,&[],0,0,0,[("damage",8,9),("dislike_you_power",50,75)]),
    s!("DIVINE_SHOT",0,0,ATTACK,ANCIENT,ANY_ENEMY,&["SHOOT"],RETAIN,RETAIN,0,[("damage",40,50)]),
    s!("ECSTASY",2,1,POWER,RARE,SELF,&[],0,0,0,[("cards",1,1)]),
    s!("ENCORE",0,0,SKILL,RARE,SELF,&[],0,0,0,[("energy",1,1),("cards",2,3),("encore_power",1,1)]),
    s!("ENNUI",1,1,POWER,RARE,SELF,&[],0,0,0,[("ennui_power",2,3)]),
    s!("ENRAPTURE",1,1,SKILL,UNCOMMON,ANY_ALLY,&[],0,0,MULTIPLAYER_ONLY,[("vigor",6,9),("stretch_power",6,9)]),
    s!("ENSEMBLE",3,3,SKILL,RARE,SELF,&[],EXHAUST,EXHAUST,MULTIPLAYER_ONLY,[("cards",4,5)]),
    s!("EPIC_RETRIEVAL",2,2,ATTACK,UNCOMMON,ANY_ENEMY,&[],0,0,0,[("damage",15,20),("energy",3,4)]),
    s!("EXPLOSIVE_ARROWS",1,1,POWER,UNCOMMON,SELF,&[],0,0,0,[("explosive_arrows_power",8,11)]),
    s!("FLORESCENCE",1,1,SKILL,RARE,SELF,&[],0,0,0,[]),
    s!("GROWTH",1,1,SKILL,UNCOMMON,SELF,&[],0,0,GAINS_BLOCK,[("block",8,11)]),
    s!("HARMONIC_SHIELD",1,1,SKILL,UNCOMMON,SELF,&[],0,0,GAINS_BLOCK,[("calculation_base",4,6),("calculation_extra",4,6),("calculated_block",0,0)]),
    s!("HEAVY_SHOT",2,2,ATTACK,UNCOMMON,ANY_ENEMY,&["SHOOT"],0,0,0,[("damage",16,17),("aim_multiplier",3,4)]),
    s!("HIDDEN_ROOTS",1,1,POWER,UNCOMMON,SELF,&[],0,0,0,[("hidden_roots_power",3,4)]),
    s!("HOBBLING_SHOT",1,1,ATTACK,UNCOMMON,ANY_ENEMY,&["SHOOT"],0,0,0,[("damage",13,14),("power",1,2)]),
    s!("HONING",3,2,POWER,RARE,SELF,&[],0,0,0,[("honing_power",100,100)]),
    s!("JEST",2,2,SKILL,COMMON,SELF,&[],0,0,GAINS_BLOCK,[("block",15,19),("cards",1,1)]),
    s!("KI_CHANT",1,1,SKILL,COMMON,SELF,&["KI"],0,0,0,[("cards",3,4)]),
    s!("KI_HOP",1,1,ATTACK,COMMON,ANY_ENEMY,&["KI"],0,0,0,[("damage",7,8),("cards",2,3)]),
    s!("KI_REST",2,2,SKILL,UNCOMMON,SELF,&["KI"],0,0,0,[("energy",4,5)]),
    s!("KI_VERSE",1,1,SKILL,RARE,SELF,&["KI"],0,0,0,[("ki_verse_power",1,2)]),
    s!("KI_WHIP",1,1,ATTACK,COMMON,ANY_ENEMY,&["KI"],0,0,0,[("damage",5,6),("energy",2,3)]),
    s!("LOCKED_IN",1,0,SKILL,UNCOMMON,SELF,&[],0,0,0,[]),
    s!("FOOLISH_SHOT",1,1,ATTACK,BASIC,ANY_ENEMY,&["SHOOT"],0,0,0,[("damage",15,20)]),
    s!("LOST_LUTE",3,2,POWER,ANCIENT,SELF,&[],0,0,0,[("lost_lute_power",1,1)]),
    s!("LULLABY",1,1,POWER,RARE,SELF,&[],0,0,0,[("lullaby_power",12,16)]),
    s!("MELODIC_SHOT",1,1,ATTACK,RARE,ANY_ENEMY,&["SHOOT"],0,0,0,[("damage",12,14),("calculation_base",1,1),("calculation_extra",1,1),("calculated_hits",0,0)]),
    s!("MOTIF",2,1,POWER,RARE,SELF,&[],0,0,0,[("motif_power",1,1)]),
    s!("MOURNING_BLOW",0,0,ATTACK,COMMON,ANY_ENEMY,&[],0,0,0,[("damage",10,15)]),
    s!("MYTHIC_FORM",3,3,POWER,RARE,SELF,&[],ETHEREAL,0,0,[]),
    s!("NAIL",2,2,ATTACK,RARE,ANY_ENEMY,&[],0,0,0,[("damage",20,25),("power",2,3)]),
    s!("NOCK",0,0,SKILL,COMMON,SELF,&[],0,0,0,[("aim_power",5,7)]),
    s!("OPTIMISM",1,1,SKILL,RARE,SELF,&[],EXHAUST,0,0,[]),
    s!("PUNCH_OF_JOY",2,2,ATTACK,UNCOMMON,ANY_ENEMY,&[],0,0,0,[("damage",14,16),("cards",1,2)]),
    s!("QUICK_SHOT",0,0,ATTACK,COMMON,ANY_ENEMY,&["SHOOT"],0,0,0,[("damage",10,13)]),
    s!("QUIETUS",1,1,SKILL,RARE,SELF,&[],EXHAUST,EXHAUST,0,[("quietus_power",2,3)]),
    s!("QUIVER",1,1,POWER,UNCOMMON,SELF,&[],0,INNATE,0,[("repeat",1,1)]),
    s!("RAIN_SHOT",1,1,ATTACK,COMMON,ANY_ENEMY,&["SHOOT"],0,0,0,[("damage",12,15)]),
    s!("TWIN_SHOT",1,1,ATTACK,COMMON,ANY_ENEMY,&["SHOOT"],0,0,0,[("damage",7,10),("hit_count",2,2)]),
    s!("RECALL",0,0,SKILL,COMMON,ANY_ENEMY,&[],EXHAUST|RETAIN,RETAIN,0,[]),
    s!("REPEAT_SHOT",0,0,ATTACK,RARE,ANY_ENEMY,&["SHOOT"],0,0,X_COST,[("damage",13,16)]),
    s!("RHYTHM_STRIKE",0,0,ATTACK,UNCOMMON,ANY_ENEMY,&["STRIKE"],0,0,0,[("damage",4,5),("calculation_base",1,1),("calculation_extra",1,1),("calculated_hits",0,0)]),
    s!("RUMMAGE",1,1,SKILL,UNCOMMON,SELF,&[],0,0,0,[("cards",3,4)]),
    s!("SELF_DEPRECATE",1,1,SKILL,RARE,ALL_ALLIES,&[],0,0,MULTIPLAYER_ONLY,[("joy",1,2),("sadness",1,1)]),
    s!("SERRATED_ARROWS",1,1,POWER,UNCOMMON,SELF,&[],0,0,0,[("serrated_arrows_power",50,75)]),
    s!("SHOW_OFF",0,0,SKILL,RARE,SELF,&[],EXHAUST,EXHAUST,0,[("base_aim",5,5),("aim_power",5,5),("show_off_power",2,3)]),
    s!("SIMPLETON",2,2,POWER,RARE,SELF,&[],0,0,0,[("simpleton_power",1,2)]),
    s!("SKY_SHOT",1,1,ATTACK,RARE,ANY_ENEMY,&["SHOOT"],EXHAUST|INNATE,EXHAUST|INNATE,0,[("damage",30,40)]),
    s!("SONG_PATH",1,1,POWER,UNCOMMON,SELF,&[],0,0,0,[("song_path_power",4,6)]),
    s!("SORROWFUL_STRIKE",1,1,ATTACK,COMMON,ANY_ENEMY,&["STRIKE"],0,0,0,[("damage",13,17),("cards",1,1)]),
    s!("STEADY_CADENCE",1,1,ATTACK,UNCOMMON,ANY_ENEMY,&[],0,0,0,[("damage",10,13),("calculation_base",0,0),("calculation_extra",1,1),("calculated_cards",0,0)]),
    s!("STRIKE_FOOL",1,1,ATTACK,BASIC,ANY_ENEMY,&["STRIKE"],0,0,0,[("damage",6,9)]),
    s!("TIMBER",3,3,ATTACK,UNCOMMON,ANY_ENEMY,&[],0,0,0,[("damage",20,25),("on_kill_damage",30,35)]),
    s!("TRICK_SHOT",1,1,ATTACK,UNCOMMON,ANY_ENEMY,&["SHOOT"],0,0,0,[("damage",12,14),("cards",2,3)]),
    s!("TUNE",1,1,POWER,UNCOMMON,SELF,&[],0,0,0,[("cards",1,2)]),
    s!("UPROOT",0,0,SKILL,UNCOMMON,ANY_ENEMY,&[],0,0,0,[("vulnerable",3,4)]),
    s!("VIOLENT_CHORD",1,1,POWER,UNCOMMON,SELF,&[],0,0,0,[("violent_chord_power",7,9)]),
    s!("VITRIOL",0,0,SKILL,UNCOMMON,ANY_ENEMY,&[],0,0,0,[("weak",2,3),("cards",2,2)]),
    s!("WAH_BLAST",2,2,ATTACK,UNCOMMON,ALL_ENEMIES,&["WAH"],0,0,0,[("damage",14,18)]),
    s!("WAH_CHO",0,0,ATTACK,UNCOMMON,ANY_ENEMY,&["WAH","CHO"],0,0,GAINS_BLOCK,[("damage",3,5),("block",3,5)]),
    s!("WAH_CHO_KI",2,2,ATTACK,RARE,ANY_ENEMY,&["WAH","CHO","KI"],0,0,GAINS_BLOCK,[("damage",8,10),("block",8,10),("cards",1,2)]),
    s!("WAH_HAMMER",1,1,ATTACK,COMMON,ANY_ENEMY,&["WAH"],0,0,0,[("damage",9,11)]),
    s!("WAH_KI",1,1,ATTACK,UNCOMMON,ANY_ENEMY,&["WAH","KI"],0,0,0,[("damage",3,4),("hit_count",2,2)]),
    s!("WAH_SYMPHONY",2,2,ATTACK,RARE,ALL_ENEMIES,&["WAH"],0,0,0,[("calculation_base",6,6),("extra_damage",4,6),("calculated_damage",0,0)]),
    s!("WAH_SWEEP",1,1,ATTACK,COMMON,ALL_ENEMIES,&["WAH"],0,0,0,[("damage",8,11)]),
    s!("WAH_TOUCH",1,1,ATTACK,COMMON,ANY_ENEMY,&["WAH"],0,0,0,[("damage",6,8),("vulnerable",1,2)]),
    s!("WHISTLING_ARROWS",0,0,SKILL,UNCOMMON,SELF,&[],0,0,GAINS_BLOCK,[("block",3,4)]),
    s!("WREST",0,0,SKILL,UNCOMMON,ANY_ENEMY,&[],0,0,0,[("cards",2,3)]),
    s!("YAH",1,1,POWER,RARE,SELF,&[],0,0,0,[("energy",1,2)]),
    s!("YOGA",1,1,SKILL,UNCOMMON,ALL_ALLIES,&[],0,0,MULTIPLAYER_ONLY,[("stretch_power",6,8)]),
    s!("AMNESIA",-1,-1,STATUS,STATUS,NONE,&[],0,0,NO_COMBAT_GENERATION|NO_UPGRADE,[("amnesia_power",1,1),("cards",2,2),("energy",1,1)]),
    s!("SADNESS",-1,-1,STATUS,STATUS,NONE,&[],RETAIN|UNPLAYABLE,RETAIN|UNPLAYABLE,NO_COMBAT_GENERATION|NO_UPGRADE,[]),
    s!("JOY",0,0,SKILL,TOKEN,SELF,&[],EXHAUST,EXHAUST,0,[("energy",1,2),("cards",1,1)]),
    s!("THE_SHOT",0,0,ATTACK,TOKEN,ANY_ENEMY,&["SHOOT"],EXHAUST,EXHAUST,0,[("damage",20,25)]),
    s!("DEATH",0,0,SKILL,TOKEN,ANY_ENEMY,&[],EXHAUST,EXHAUST,0,[("doom",66,81)]),
    s!("JUDGEMENT",0,0,SKILL,TOKEN,ANY_ENEMY,&[],EXHAUST,EXHAUST,0,[("threshold",30,40)]),
    s!("JUSTICE",0,0,ATTACK,TOKEN,ANY_ENEMY,&[],EXHAUST,EXHAUST,0,[("damage",30,35)]),
    s!("STRENGTH",0,0,SKILL,TOKEN,SELF,&[],EXHAUST,EXHAUST,0,[("strength",4,5)]),
    s!("TEMPERANCE",0,0,SKILL,TOKEN,SELF,&[],EXHAUST,EXHAUST,GAINS_BLOCK,[("block",20,25)]),
    s!("THE_CHARIOT",0,0,ATTACK,TOKEN,ALL_ENEMIES,&[],EXHAUST,EXHAUST,0,[("damage",25,30)]),
    s!("THE_DEVIL",0,0,SKILL,TOKEN,SELF,&[],EXHAUST,EXHAUST,0,[]),
    s!("THE_EMPEROR",0,0,SKILL,TOKEN,SELF,&[],EXHAUST,EXHAUST,0,[("energy",3,4)]),
    s!("THE_EMPRESS",0,0,SKILL,TOKEN,ANY_ENEMY,&[],EXHAUST,EXHAUST,0,[("power",3,4)]),
    s!("THE_FOOL",0,0,SKILL,TOKEN,SELF,&[],EXHAUST,EXHAUST,0,[("cards",2,3)]),
    s!("THE_HANGED_MAN",0,0,SKILL,TOKEN,SELF,&[],EXHAUST,EXHAUST,0,[("hp_loss",6,3)]),
    s!("THE_HERMIT",0,0,SKILL,TOKEN,SELF,&[],EXHAUST,EXHAUST,0,[("cards",3,4)]),
    s!("THE_HIEROPHANT",0,0,SKILL,TOKEN,SELF,&[],EXHAUST,EXHAUST,0,[("cards",3,4)]),
    s!("THE_HIGH_PRIESTESS",0,0,SKILL,TOKEN,SELF,&[],EXHAUST|RETAIN,EXHAUST|RETAIN,0,[("cards",4,5)]),
    s!("THE_LOVERS",0,0,SKILL,TOKEN,SELF,&[],EXHAUST,EXHAUST,0,[]),
    s!("THE_MAGICIAN",0,0,SKILL,TOKEN,SELF,&[],EXHAUST,EXHAUST,0,[("repeat",3,4)]),
    s!("THE_MOON",0,0,SKILL,TOKEN,SELF,&[],EXHAUST,EXHAUST,0,[]),
    s!("THE_STAR",0,0,SKILL,TOKEN,SELF,&[],EXHAUST,EXHAUST,0,[("cards",3,4),("energy",3,4)]),
    s!("THE_SUN",0,0,SKILL,TOKEN,SELF,&[],EXHAUST,EXHAUST,0,[("cards",2,3),("energy",2,3)]),
    s!("THE_TOWER",0,0,ATTACK,TOKEN,ANY_ENEMY,&[],EXHAUST,EXHAUST,0,[("calculation_base",0,0),("extra_damage",1,2),("calculated_damage",0,0)]),
    s!("THE_WORLD",0,0,SKILL,TOKEN,SELF,&[],EXHAUST,EXHAUST,0,[("cards",5,7)]),
    s!("WHEEL_OF_FORTUNE",0,0,SKILL,TOKEN,SELF,&[],EXHAUST,EXHAUST,0,[("cards",7,9)]),
];

pub const TAROT: &[&str] = &[
    "JUDGEMENT", "THE_FOOL", "THE_HIGH_PRIESTESS", "THE_EMPEROR", "THE_EMPRESS",
    "THE_HANGED_MAN", "THE_HIEROPHANT", "THE_CHARIOT", "JUSTICE", "THE_MAGICIAN",
    "THE_MOON", "THE_TOWER", "STRENGTH", "DEATH", "TEMPERANCE", "THE_DEVIL",
    "THE_HERMIT", "THE_LOVERS", "THE_STAR", "THE_SUN", "THE_WORLD", "WHEEL_OF_FORTUNE",
];

pub fn get(id: &str) -> Option<&'static CardSpec> { CARDS.iter().find(|s| s.id == id) }

#[cfg(test)]
mod power_var_key_tests {
    use crate::tables::{CardId, card_info};
    /// The original DLL names `PowerVar<VulnerablePower>` identically on Bash and Uproot; a
    /// second simulator key for it hides the 0.111 key from the live (original DLL) name lookup.
    #[test]
    fn fool_power_vars_share_the_keys_of_the_existing_cards() {
        let key = |id, name: &str| card_info(id, false).unwrap().vars.iter()
            .map(|(k, _)| *k).find(|k| format!("{k:?}").eq_ignore_ascii_case(name));
        let vulnerable = key(CardId::Bash, "Vulnerable").unwrap();
        assert_eq!(key(CardId::Uproot, "Vulnerable"), Some(vulnerable));
        assert_eq!(key(CardId::WahTouch, "Vulnerable"), Some(vulnerable));
        assert_eq!(key(CardId::Vitriol, "Weak"), key(CardId::Deathbringer, "Weak"));
        assert_eq!(key(CardId::Death, "Doom"), key(CardId::Deathbringer, "Doom"));
        assert_eq!(key(CardId::Enrapture, "Vigor"), key(CardId::Patter, "Vigor"));
        assert!(key(CardId::Vitriol, "Weak").is_some() && key(CardId::Death, "Doom").is_some()
            && key(CardId::Enrapture, "Vigor").is_some());
    }
}
