use super::*;

fn is_attack(intent: IntentType) -> bool {
    matches!(intent, IntentType::Attack | IntentType::MultiAttack | IntentType::DeathBlow)
}

impl NativeEncoder {
    pub(super) fn combat_seats(&mut self, obs: &mut NativeObsV1, c: &Combat, global: RowHandle,
        character: impl Fn(usize) -> Character) -> Result<Vec<Vec<RowHandle>>> {
        let anchor = if self.team { 0 } else { usize::from(self.decision.actor) };
        let mut arrows = Vec::with_capacity(c.players.len());
        for owner in 0..c.players.len() {
            let p = &c.players[owner as u8]; let cr = c.cr(owner as u8);
            let mut row = Row { kind: RowKind::Seat, parent: global, ..Row::default() };
            row.detail[0] = id(Namespace::Character, character(owner) as usize);
            ints(&mut row.numbers, &[(0, as_i32(owner)?), (1, as_i32((owner + c.players.len() - anchor) % c.players.len())?),
                (2, cr.hp), (3, cr.max_hp), (4, cr.block), (5, p.energy), (6, p.base_max_energy), (7, p.stars),
                (10, as_i32(p.hand.len())?), (11, as_i32(p.draw.len())?), (12, as_i32(p.discard.len())?),
                (13, as_i32(p.exhaust.len())?), (14, p.turn_number)])?;
            self.seat_characters[owner] = Some(character(owner));
            // C# OrbQueue.Capacity: known zero for characters without orb slots.
            if !self.legacy_mode { ints(&mut row.numbers, &[(row_fields::seat::ORB_SLOTS, i32::from(p.orbs.capacity))])?; }
            if let Some(gold) = if owner == 0 { Some(c.run.gold) } else { p.gold } { ints(&mut row.numbers, &[(8, gold)])?; }
            if owner == 0 { ints(&mut row.numbers, &[(9, c.run.max_potion_slots)])?; }
            else if let Some(potions) = &p.potions { ints(&mut row.numbers, &[(9, as_i32(potions.len())?)])?; }
            row.flags.set(Flag::Alive, cr.is_alive()); row.flags.set(Flag::Participating, c.is_player_taking_turn(owner as u8));
            row.flags.set(Flag::Ready, c.is_player_ready_to_end_turn(owner as u8));
            self.seat_rows[owner] = Self::row(obs, row)?;
            let slots: Vec<_> = p.fool.arrows.arrows.iter()
                .map(|a| arrows::ArrowSlotObs { status: a.status as usize }).collect();
            arrows.push(Self::arrows(obs, self.seat_rows[owner], &slots)?);
        }
        Ok(arrows)
    }

    pub(super) fn combat_creatures(&mut self, obs: &mut NativeObsV1, c: &Combat, global: RowHandle) -> Result<()> {
        // C# Player.MaxEnergy runs hooks that may record faults; probe a copy.
        let max_energy: Vec<i32> = if self.legacy_mode { Vec::new() } else {
            let mut probe = c.clone();
            (0..c.players.len()).map(|owner| probe.max_energy(owner as u8)).collect()
        };
        for (index, cr) in c.creatures.iter().enumerate() {
            if !cr.in_combat && !cr.is_player { continue; }
            let mut row = Row { kind: RowKind::Creature, parent: global, ..Row::default() };
            if let Some(ai) = &cr.ai { row.model = id(Namespace::MonsterKind, ai.kind.index()); }
            row.detail[0] = id(Namespace::Side, cr.side as usize);
            row.owner = if cr.is_player { self.seat_rows[index] }
                else { cr.pet_owner.map_or(RowHandle::ABSENT, |owner| self.seat_rows[usize::from(owner)]) };
            ints(&mut row.numbers, &[(0, cr.hp), (1, cr.max_hp), (2, cr.block)])?;
            if !self.legacy_mode {
                use row_fields::creature::{CREATURE_INDEX, INCOMING_DAMAGE, INCOMING_HITS, MAX_ENERGY};
                let (damage, hits) = self.displayed_attacks(c, index)?;
                ints(&mut row.numbers, &[(CREATURE_INDEX, as_i32(index)?), (INCOMING_DAMAGE, damage), (INCOMING_HITS, hits)])?;
                if cr.is_player && let Some(energy) = max_energy.get(index) { ints(&mut row.numbers, &[(MAX_ENERGY, *energy)])?; }
            }
            row.flags.set(Flag::Alive, cr.is_alive()); row.flags.set(Flag::Pet, cr.is_pet);
            row.flags.set(Flag::Targetable, if cr.side == Side::Enemy { c.can_hit(index as u8) } else { cr.is_alive() });
            if let Some(ai) = &cr.ai && let Some(next) = ai.peek_move() && let Some(intent) = ai.intents(next).first() {
                row.detail[1] = id(Namespace::IntentType, intent.kind.index());
            }
            self.creature_rows[index] = Self::row(obs, row)?;
        }
        Ok(())
    }

    // An enemy's own displayed total, or a player creature's sum over living enemies.
    fn displayed_attacks(&self, c: &Combat, index: usize) -> Result<(i32, i32)> {
        let cr = &c.creatures[index];
        let attackers: Vec<_> = if cr.side == Side::Enemy { vec![index] }
            else if cr.is_player { (0..c.creatures.len()).filter(|&e| c.creatures[e].side == Side::Enemy && c.creatures[e].is_alive()).collect() }
            else { Vec::new() };
        let viewer = if cr.is_player { index as u8 } else if self.team { 0 } else { self.decision.actor };
        let (mut damage, mut hits) = (0, 0);
        for enemy in attackers {
            let Some(ai) = &c.creatures[enemy].ai else { continue };
            let Some(next) = ai.peek_move() else { continue };
            for at in 0..ai.intents(next).len() {
                let Some(intent) = c.public_intent(enemy as u8, viewer, at).map_err(EncodeError::Gameplay)? else { continue };
                if is_attack(intent.kind) { damage += intent.damage * intent.hits; hits += intent.hits; }
            }
        }
        Ok((damage, hits))
    }

    pub(super) fn combat_intents_and_powers(&self, obs: &mut NativeObsV1, c: &Combat, arrows: &[Vec<RowHandle>]) -> Result<()> {
        // All creature handles must exist before a power can target another creature.
        let actor = self.decision.actor;
        for (index, cr) in c.creatures.iter().enumerate() {
            let parent = self.creature_rows[index]; if parent == RowHandle::ABSENT { continue; }
            if let Some(ai) = &cr.ai && let Some(next) = ai.peek_move() {
                for at in 0..ai.intents(next).len() {
                    let intent = c.public_intent(index as u8, if self.team { 0 } else { actor }, at).map_err(EncodeError::Gameplay)?
                        .ok_or(EncodeError::InvalidState("displayed intent missing"))?;
                    let mut row = Row { kind: RowKind::Intent, model: id(Namespace::IntentType, intent.kind.index()),
                        parent, owner: parent, ..Row::default() };
                    row.detail[0] = row.model;
                    ints(&mut row.numbers, &[(3, as_i32(at)?)])?;
                    if is_attack(intent.kind) { ints(&mut row.numbers, &[(0, intent.damage), (1, intent.hits)])?; }
                    if intent.kind == IntentType::StatusCard { ints(&mut row.numbers, &[(2, intent.cards)])?; }
                    Self::row(obs, row)?;
                }
            }
            for power_ref in cr.power_list() {
                let power = &c.powers[usize::from(power_ref)]; let meta = power_meta(power.id);
                if !meta.visible { continue; }
                // ImpaledPower.cs:35 IsVisibleInternal => LocalContext.IsMe(Applier).
                if power.id == PowerId::Impaled && !self.team && power.applier != Some(actor) { continue; }
                let mut row = Row { kind: RowKind::Power, model: id(Namespace::PowerId, power.id.index()),
                    detail: [id(Namespace::PowerType, meta.power_type as usize), id(Namespace::PowerStackType, meta.stack_type as usize),
                        ContentId::ABSENT, ContentId::ABSENT, ContentId::ABSENT, ContentId::ABSENT], parent, owner: parent, ..Row::default() };
                ints(&mut row.numbers, &[(0, power.amount), (1, power_counter(c, power_ref))])?;
                let handle = Self::row(obs, row)?;
                if power.id == PowerId::Impaled && let Some(applier) = power.applier && c.players.is_player(applier) {
                    let held = c.players[applier].fool.arrows.impaled.iter().find(|i| usize::from(i.target) == index)
                        .map_or(&[][..], |i| i.arrows.as_slice());
                    Self::impales(obs, handle, &arrows[usize::from(applier)], held)?;
                }
                if let Some(target) = power.target {
                    let target = self.creature_rows[usize::from(target)];
                    if target != RowHandle::ABSENT { obs.push_edge(Edge { from: handle, to: target, relation: Relation::Target })?; }
                }
            }
        }
        Ok(())
    }
}
