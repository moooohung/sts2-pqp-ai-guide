//! MelodyCmd's started-play queries, scoped to one owner (0.114.0 reads CardPlaysStarted only).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MelodyTags(pub u8);

impl MelodyTags {
    pub const WAH: Self = Self(1);
    pub const CHO: Self = Self(2);
    pub const KI: Self = Self(4);
    pub const ALL: [Self; 3] = [Self::WAH, Self::CHO, Self::KI];

    pub fn contains(self, tag: Self) -> bool { self.0 & tag.0 != 0 }
    pub fn is_melody(self) -> bool { self.0 & 7 != 0 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MelodyPlay {
    pub identity: u64,
    pub tags: MelodyTags,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MelodyHistory {
    pub started: Vec<MelodyPlay>,
}

impl MelodyHistory {
    /// Call at each combat side-turn boundary (not on one player's readiness).
    pub fn reset_side_turn(&mut self) {
        self.started.clear();
    }

    pub fn start(&mut self, identity: u64, tags: MelodyTags) {
        self.started.push(MelodyPlay { identity, tags });
    }

    pub fn played(&self, tag: MelodyTags) -> bool {
        assert!(MelodyTags::ALL.contains(&tag), "Not a valid song tag");
        self.started.iter().any(|p| p.tags.contains(tag))
    }

    /// Nested autoplay can finish before an outer play's AfterCardPlayed hook.
    pub fn is_first_play(&self, identity: u64, tag: MelodyTags) -> bool {
        assert!(MelodyTags::ALL.contains(&tag), "Not a valid song tag");
        self.started.iter().find(|p| p.tags.contains(tag))
            .is_some_and(|p| p.identity == identity)
    }

    /// LostLutePower itself uses started COUNT == 1, unlike MelodyCmd.IsFirstPlay.
    pub fn started_count(&self, tag: MelodyTags) -> usize {
        self.started.iter().filter(|p| p.tags.contains(tag)).count()
    }

    pub fn melodies_this_turn(&self) -> i32 {
        MelodyTags::ALL.into_iter().filter(|&tag| self.played(tag)).count() as i32
    }
}
