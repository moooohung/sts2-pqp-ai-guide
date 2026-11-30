using System.Collections.Immutable;
using System.Text.Json;
using System.Runtime.CompilerServices;
using MegaCrit.Sts2.Core.Combat;
using MegaCrit.Sts2.Core.Entities.Cards;
using MegaCrit.Sts2.Core.Entities.Creatures;
using MegaCrit.Sts2.Core.Entities.Merchant;
using MegaCrit.Sts2.Core.Entities.Players;
using MegaCrit.Sts2.Core.Entities.RestSite;
using MegaCrit.Sts2.Core.Events;
using MegaCrit.Sts2.Core.Hooks;
using MegaCrit.Sts2.Core.Localization.DynamicVars;
using MegaCrit.Sts2.Core.Map;
using MegaCrit.Sts2.Core.Models;
using MegaCrit.Sts2.Core.Models.Powers;
using MegaCrit.Sts2.Core.MonsterMoves.Intents;
using MegaCrit.Sts2.Core.Rewards;
using MegaCrit.Sts2.Core.Rooms;
using MegaCrit.Sts2.Core.Runs;
using MegaCrit.Sts2.Core.ValueProps;

namespace HumanPlayRecorder.Ai;

/// <summary>Allowlisted public game data, captured on the game thread. No RNG,
/// save objects, native actions, or simulated replacements cross this boundary.</summary>
public static partial class LiveObservation
{
    // A vote change re-captures advice: the seats' votes are observation edges.
    sealed class MapVoteHistory
    {
        public MapVoteHistory(RunState run, bool fromRunStart = false)
        {
            var synchronizer = RunManager.Instance.MapSelectionSynchronizer;
            synchronizer.PlayerVoteChanged += (_, _, _) => RecorderMod.MarkAdvisorDirty();
            synchronizer.PlayerVoteCancelled += (_, _) => RecorderMod.MarkAdvisorDirty();
        }
        // MapSelectionSynchronizer.OnLocationChanged clears every seat's vote once the party enters a room
        // (native map_vote.rs on_location_changed), so the votes the synchronizer holds are the whole state.
        public static MapCoord? GetVote(Player player) =>
            RunManager.Instance.MapSelectionSynchronizer.GetVote(player)?.coord;
    }
    static readonly ConditionalWeakTable<RunState, MapVoteHistory> mapVoteHistories = new();
    static readonly ConditionalWeakTable<MapPoint, StrongBox<long>> mapPointCreation = new();
    static long mapPointsCreated;
    // Postfix of the MapPoint(col, row) constructor: the game's own point creation sequence.
    internal static void MapPointCreated(MapPoint __instance) =>
        mapPointCreation.AddOrUpdate(__instance, new(Interlocked.Increment(ref mapPointsCreated)));
    static long? MapPointCreatedAt(MapPoint point) =>
        mapPointCreation.TryGetValue(point, out var index) ? index.Value : null;
    internal static void ObserveRunStart(RunState state)
    {
        if (state.Players.Count > 1 && state.TotalFloor == 0)
            mapVoteHistories.GetValue(state, run => new MapVoteHistory(run, true));
    }
    internal static MapCoord? CurrentVote(RunState state, Player player)
    {
        mapVoteHistories.GetValue(state, run => new MapVoteHistory(run));
        return MapVoteHistory.GetVote(player);
    }
    // NativeObs wire order differs from the game's MapPointType enum order.
    static readonly MapPointType[] NativeMapPointTypes = [
        MapPointType.Unassigned, MapPointType.Unknown, MapPointType.Monster, MapPointType.Elite,
        MapPointType.Boss, MapPointType.Shop, MapPointType.RestSite, MapPointType.Treasure, MapPointType.Ancient
    ];
    // The snapshot's output types are closed: a name enters only as an argument of Id.Of, the Element constructor,
    // Element.N/Float/F, the detail setter, Snapshot.Add/Edge/AddOption or ScreenRows.Action (live-vocabulary-test
    // resolves exactly those call sites), and their state reads back immutable.
    public sealed record Id
    {
        public string @namespace { get; }
        public string name { get; }
        Id(string space, string name) { @namespace = space; this.name = name; }
        internal static Id Of(string space, string name) => new(space, name);
    }
    public sealed class Element(string kind)
    {
        public string kind { get; } = kind;
        public Id? model { get; set; }
        public Id? color { get; set; }
        public ImmutableArray<Id?> detail { get; set; } = [];
        public int owner { get; set; }
        public int parent { get; set; }
        public ImmutableSortedDictionary<string, int> numbers { get; private set; } = ImmutableSortedDictionary.Create<string, int>(StringComparer.Ordinal);
        public ImmutableSortedDictionary<string, float> floats { get; private set; } = ImmutableSortedDictionary.Create<string, float>(StringComparer.Ordinal);
        public ImmutableSortedDictionary<string, bool> flags { get; private set; } = ImmutableSortedDictionary.Create<string, bool>(StringComparer.Ordinal);
        public Element N(string name, int value) { numbers = numbers.SetItem(name, value); return this; }
        public Element Float(string name, float value) { floats = floats.SetItem(name, value); return this; }
        public Element F(string name, bool value) { flags = flags.SetItem(name, value); return this; }
        // Only flags are read back by the shared projection (map reachability/selection).
        internal void KeepFlagsOnly()
        {
            model = color = null;
            detail = [];
            numbers = numbers.Clear();
            floats = floats.Clear();
        }
    }
    public sealed class Option
    {
        public string binding { get; }
        public string action { get; }
        public int source { get; }
        public int target { get; }
        public Id? model { get; }
        public ImmutableSortedDictionary<string, int> numbers { get; }
        public ImmutableSortedDictionary<string, bool> flags { get; }
        public bool legal { get; }
        internal Option(string binding, string action, int source, int target, Id? model, Element candidate, bool legal)
        {
            (this.binding, this.action, this.source, this.target, this.model, this.legal) = (binding, action, source, target, model, legal);
            (numbers, flags) = (candidate.numbers, candidate.flags);
        }
    }
    public sealed class Snapshot(int seat)
    {
        public string schema => "sts2-live-advice-v1";
        public int seat { get; } = seat;
        public ImmutableList<Element> rows { get; private set; } = [];
        public ImmutableList<Option> options { get; private set; } = [];
        public ImmutableList<ImmutableArray<object>> edges { get; private set; } = [];
        internal LiveProjectionFingerprint? FingerprintWriter;
        internal bool FingerprintOnly;
        internal long Fingerprint;
        internal int Add(Element row)
        {
            FrameCaptureBudget.Check();
            FingerprintWriter?.Write(row);
            if (FingerprintOnly) row.KeepFlagsOnly();
            rows = rows.Add(row);
            return rows.Count;
        }
        internal void Edge(int from, int to, string relation)
        {
            FrameCaptureBudget.Check();
            FingerprintWriter?.Write(from, to, relation);
            if (!FingerprintOnly) edges = edges.Add([from, to, relation]);
        }
        // An option carries the candidate element's numbers and flags.
        internal void AddOption(string binding, string action, int source, int target, Id? model, Element candidate, bool legal)
        {
            var option = new Option(binding, action, source, target, model, candidate, legal);
            FrameCaptureBudget.Check();
            FingerprintWriter?.Write(option);
            if (!FingerprintOnly) options = options.Add(option);
        }
        internal void OrderOptions(Func<Option, int> key) => options = [.. options.OrderBy(key)];
    }

    static Id I(string space, object name)
    {
        string text = name.ToString()!;
        // SaveUtil.*OrDeprecated loads content an old save names and this build removed as a DEPRECATED_ placeholder;
        // the simulator has no such content, so the state cannot be shown to the policy.
        if (text.StartsWith("DEPRECATED_", StringComparison.Ordinal))
            throw new AdviceUnavailableException(AdviceReason.UnsupportedScreen, "LIVE_DEPRECATED_CONTENT:" + space + "." + text);
        return Id.Of(space, text);
    }
    // The game's IntentType has no multi-attack value (MultiAttackIntent reports Attack);
    // the training observation names the MultiAttackIntent class MultiAttack.
    static Id IntentId(AbstractIntent intent) =>
        I("IntentType", intent is MultiAttackIntent ? "MultiAttack" : intent.IntentType);
    // AttackIntent.GetSingleDamage for the given target instead of the local player (the advised seat may be an
    // AI teammate): the move's damage through Hook.ModifyDamage, floored at zero.
    static int AttackDamage(RunState run, AttackIntent attack, Creature target, Creature owner) =>
        Math.Max(0, (int)Hook.ModifyDamage(run, owner.CombatState, target, owner, attack.DamageCalc!(), ValueProp.Move,
            null, null, ModifyDamageHookType.All, CardPreviewMode.None, out _));
    static Id? Model(object source) => source switch {
        CardModel c => I("CardId", c.Id.Entry), RelicModel r => I("RelicId", r.Id.Entry),
        PotionModel p => I("PotionId", p.Id.Entry), EventOption e => I("EventOptionId", EventKey(e.TextKey)),
        EventModel e => I("EventId", e.Id.Entry), PowerModel p => I("PowerId", p.Id.Entry),
        MonsterModel m => I("MonsterKind", m.Id.Entry),
        _ => null
    };
    static Id? CardColor(CardModel card)
    {
        CardPoolModel pool;
        try { pool = LiveModelData.Property(card, "Pool", () => card.Pool); }
        catch (InvalidProgramException) { return null; } // Unregistered injected cards have no pool.
        if (pool is MegaCrit.Sts2.Core.Models.CardPools.ColorlessCardPool or
            MegaCrit.Sts2.Core.Models.CardPools.CurseCardPool or
            MegaCrit.Sts2.Core.Models.CardPools.StatusCardPool) return null;
        // ModelDb.AllCharacters re-resolves every character id on each read; one
        // resolution per pool and capture keeps a full deck from repeating it per card.
        if (poolColors.TryGetValue(pool.Id, out var known)) return known;
        var color = ResolveCardColor(card, pool);
        poolColors[pool.Id] = color;
        return color;
    }
    // Cleared at the start of every projection, so characters registered later are seen.
    static readonly Dictionary<ModelId, Id?> poolColors = [];
    static Id? ResolveCardColor(CardModel card, CardPoolModel pool)
    {
        foreach (var character in ModelDb.AllCharacters.Append(card.Owner.Character).Distinct()) {
            FrameCaptureBudget.Check();
            try {
                if (LiveModelData.Property(character, "CardPool", () => character.CardPool).Id == pool.Id)
                    return I("Character", character.Id.Entry);
            } catch (Exception) {
                // An unrelated character cannot veto this card's colour.
                FrameCaptureBudget.Check();
            }
        }
        return null;
    }
    // ModelDb.AllRelicPools re-resolves (slugifies) every pool id on each read: index the
    // pools once per projection; cleared with poolColors.
    static Dictionary<ModelId, Id>? relicPools;
    internal static Id? RelicPool(RelicModel relic)
    {
        if (relicPools is null) {
            relicPools = [];
            // DeprecatedRelicPool holds only DeprecatedRelic, whose own id I refuses; no live relic is in it.
            foreach (var pool in ModelDb.AllRelicPools.Where(pool => !pool.Id.Entry.StartsWith("DEPRECATED_", StringComparison.Ordinal)))
                foreach (var id in pool.AllRelicIds)
                    relicPools.TryAdd(id, I("RelicPool", pool.Id.Entry)); // first pool wins, as before
        }
        return relicPools.GetValueOrDefault(relic.Id);
    }
    static void Decimal(Element row, decimal value)
    {
        if (value == decimal.Truncate(value) && value >= int.MinValue && value <= int.MaxValue) {
            row.N("amount", (int)value);
            return;
        }
        var bits = decimal.GetBits(value);
        row.N("decimal_scale", (bits[3] >> 16) & 0xff).N("sign", bits[3] < 0 ? -1 : 1);
        for (int i = 0; i < 6; i++) row.N("coefficient_" + i, (int)(((uint)bits[i / 2] >> (16 * (i % 2))) & 0xffff));
    }
    static void Variables(Snapshot snapshot, IEnumerable<DynamicVar> vars, int parent, int owner)
    {
        foreach (var variable in vars) {
            bool integer = variable.BaseValue == decimal.Truncate(variable.BaseValue) &&
                variable.BaseValue >= int.MinValue && variable.BaseValue <= int.MaxValue;
            var row = new Element(integer ? "EffectParameter" : "Modifier") {
                owner = owner, parent = parent,
                model = integer ? I("PublicVariable", variable.Name) : null,
                detail = integer ? [] : [I("PublicVariable", variable.Name)]
            };
            if (integer) row.N("amount", (int)variable.BaseValue);
            else Decimal(row, variable.BaseValue);
            snapshot.Add(row);
        }
    }
    static int Relic(Snapshot snapshot, RelicModel relic, int owner, int parent, int? order = null)
    {
        var row = new Element("Relic") { model = Model(relic), owner = owner, parent = parent,
            detail = [I("RelicRarity", relic.Rarity), RelicPool(relic)] };
        // Offered relics (event/shop/reward previews) carry no counter in the training observation.
        if (order is { } index) {
            row.N("inventory_order", index).F("Used", relic.Status.ToString() == "Disabled");
            if (relic.ShowCounter) row.N("display_counter", relic.DisplayAmount);
        }
        int handle = snapshot.Add(row);
        Variables(snapshot, relic.DynamicVars.Values, handle, owner);
        return handle;
    }
    static int Potion(Snapshot snapshot, PotionModel? potion, int owner, int parent,
        int? slot = null, int? capacity = null)
    {
        var row = new Element("Potion") { model = potion is null ? null : Model(potion), owner = owner, parent = parent };
        if (slot is { } index) row.N("slot", index);
        if (capacity is { } count) row.N("capacity", count);
        if (potion is not null) row.detail = [I("PotionRarity", potion.Rarity), I("PotionUsageType", potion.Usage),
            I("PotionTargetType", potion.TargetType)];
        int handle = snapshot.Add(row);
        if (potion is not null) Variables(snapshot, potion.DynamicVars.Values, handle, owner);
        return handle;
    }
    // A multiplayer bundle is Scroll Boxes' own offer (encoder/multiplayer.rs scroll_box_bundles) and numbers its
    // cards; the solo one sits under its CardBundles reward.
    static int Bundle(Snapshot snapshot, IReadOnlyList<CardModel> cards, int owner, int parent, int order, bool multi)
    {
        int offer = snapshot.Add(new Element("Offer") { owner = owner, parent = parent,
            model = multi ? I("RelicId", "SCROLL_BOXES") : null }
            .N("bundle_size", cards.Count).N("offer_order", order));
        foreach (var (card, index) in cards.Select((card, index) => (card, index))) {
            int child = Card(snapshot, card, owner, offer, "None", multi ? index : null);
            snapshot.Edge(offer, child, "Member");
        }
        return offer;
    }
    static bool IsDisplayVariable(DynamicVar variable)
    {
        if (variable is DamageVar or BlockVar or OstyDamageVar or ExtraDamageVar or
            CalculatedDamageVar or CalculatedBlockVar) return true;
        for (var type = variable.GetType(); type is not null; type = type.BaseType)
            if (type.IsGenericType && type.GetGenericTypeDefinition() == typeof(PowerVar<>)) return true;
        return false;
    }
    static void CardValues(Element row, IReadOnlyList<DisplayValue> vars, string damage, string block)
    {
        foreach (var variable in vars) {
            if (variable.Damage)
                row.N(damage, decimal.ToInt32(variable.PreviewValue));
            if (variable.Block)
                row.N(block, decimal.ToInt32(variable.PreviewValue));
        }
    }
    static int ObservationEnergyCost(CardModel card)
    {
        // Outside a combat pile the solo native card keeps its factory X-cost marker -1 (sim Card.cost); the game's
        // CardEnergyCost reports 0 there, as the native multiplayer roster's cards do.
        if (card.EnergyCost.CostsX && card.Pile?.IsCombatPile != true && card.Owner?.RunState.Players.Count == 1) return -1;
        int cost = !FrameCaptureBudget.Active ? card.EnergyCost.GetWithModifiers(CostModifiers.All) :
            LiveModelData.Item(card, "energy_cost", () => LiveModelData.EnergyCost(card));
        return card.Pile?.IsCombatPile == true ? Math.Max(0, cost) : cost;
    }
    static int ObservationStarCost(CardModel card) =>
        Math.Max(0, !FrameCaptureBudget.Active
            ? card.HasStarCostX ? card.CurrentStarCost : card.GetStarCostWithModifiers()
            : LiveModelData.Item(card, "star_cost", () => LiveModelData.StarCost(card)));
    static void DisplayVariables(Snapshot snapshot, CardModel card, IReadOnlyList<DisplayValue> preview,
        int handle, int owner, int target = 0)
    {
        int? energyX = null, starX = null;
        if (card.Pile?.IsCombatPile == true && card.Owner.PlayerCombatState is { } combat) {
            if (FrameCaptureBudget.Active && (LiveModelData.Energy(card).CostsX ||
                LiveModelData.Property(card, "HasStarCostX", () => card.HasStarCostX)))
                throw new AdviceUnavailableException(AdviceReason.PreviewUnavailable, "추천 불가: 게임이 X 비용 미리보기 값을 공개하지 않았습니다.");
            if (card.EnergyCost.CostsX) energyX = Hook.ModifyXValue(card.CombatState!, card, combat.Energy);
            if (card.HasStarCostX) starX = Hook.ModifyXValue(card.CombatState!, card, combat.Stars);
        }
        // A calculated effect count is a combat preview value only (encoder/v2.rs display_variables over
        // Combat::card_preview_into); its hit count is every preview row's display_hits.
        bool combatPreview = card.Pile?.IsCombatPile == true;
        int? hits = combatPreview && preview.FirstOrDefault(v => v.Effect && v.Name == "CalculatedHits") is { } hitCount
            ? decimal.ToInt32(hitCount.PreviewValue) : null;
        foreach (var variable in preview) {
            if (variable.Effect && !combatPreview) continue;
            var row = new Element("CardPreview") {
                model = Model(card), owner = owner, parent = handle,
                detail = [I("PublicVariable", variable.Name)]
            }.N("display_value", decimal.ToInt32(variable.PreviewValue))
                .N("enchanted_base", decimal.ToInt32(variable.EnchantedValue));
            if (hits is { } count) row.N("display_hits", count);
            if (energyX is { } energy) row.N("energy_x", energy);
            if (starX is { } stars) row.N("star_x", stars);
            int child = snapshot.Add(row);
            if (target > 0) snapshot.Edge(child, target, "Target");
        }
        // An X card with no displayed values still shows its X (encoder/v2.rs display_variables).
        if (preview.Count == 0)
            foreach (var (name, lane, amount) in new[] { ("EnergyX", "energy_x", energyX), ("StarX", "star_x", starX) })
                if (amount is { } value)
                    snapshot.Add(new Element("CardPreview") {
                        model = Model(card), owner = owner, parent = handle, detail = [I("PublicVariable", name)]
                    }.N("display_value", value).N(lane, value));
    }
    static int Card(Snapshot snapshot, CardModel card, int owner, int parent, string pile, int? order)
        => LiveModelData.Item(card, "Card", () => CardRows(snapshot, card, owner, parent, pile, order));
    static int CardRows(Snapshot snapshot, CardModel card, int owner, int parent, string pile, int? order)
    {
        FrameCaptureBudget.Check();
        var preview = Preview(card, null);
        var row = new Element("Card") {
            model = Model(card), owner = owner, parent = parent,
            color = CardColor(card),
            detail = [I("CardType", LiveModelData.Property(card, "Type", () => card.Type)),
                I("CardRarity", LiveModelData.Property(card, "Rarity", () => card.Rarity)),
                I("TargetType", LiveModelData.Property(card, "TargetType", () => card.TargetType)), I("PileKind", pile)]
        };
        row.N("energy_cost", ObservationEnergyCost(card))
            .N("star_cost", ObservationStarCost(card)).N("upgrades", card.CurrentUpgradeLevel)
            .N("replay_count", card.BaseReplayCount);
        if (order is { } index) row.N("hand_order", index);
        CardValues(row, preview, "display_damage", "display_block");
        var cardKeywords = !FrameCaptureBudget.Active ? card.Keywords : LiveModelData.Keywords(card);
        var keywords = cardKeywords.Select(k => k.ToString()).ToHashSet(StringComparer.Ordinal);
        // The card's runtime keywords, keywords applied in play included (Snap's CardCmd.ApplyKeyword
        // Retain). The descriptor advisor requires Unplayable and RetainKeyword and refuses a card
        // without them; Retained additionally carries the single-turn retain.
        foreach (var (flag, keyword) in new[] {
            ("Exhausts", "Exhaust"), ("Ethereal", "Ethereal"), ("Innate", "Innate"),
            ("Sly", "Sly"), ("Eternal", "Eternal"), ("Unplayable", "Unplayable"), ("RetainKeyword", "Retain")
        }) row.F(flag, keywords.Contains(keyword));
        row.F("Upgraded", card.CurrentUpgradeLevel > 0).F("XCost", LiveModelData.Energy(card).CostsX)
            .F("StarXCost", LiveModelData.Property(card, "HasStarCostX", () => card.HasStarCostX))
            .F("Retained", LiveModelData.Retained(card, cardKeywords));
        int handle = snapshot.Add(row);
        if (card.Enchantment is { } enchantment)
            snapshot.Add(new Element("Modifier") {
                model = I("EnchantmentId", enchantment.Id.Entry), parent = handle, owner = owner
            }.N("amount", enchantment.Amount));
        if (card.Affliction is { } affliction)
            snapshot.Add(new Element("Modifier") {
                model = I("CardAffliction", affliction.Id.Entry), parent = handle, owner = owner
            }.N("amount", affliction.Amount));
        foreach (var variable in LiveModelData.Variables(card).Values.Where(v => v is not CalculatedVar)) {
            var retained = new Element("Modifier") {
                parent = handle, owner = owner, detail = [I("VarKey", variable.Name)]
            };
            Decimal(retained, variable.BaseValue);
            snapshot.Add(retained);
        }
        // Card state the training encoder retains as a variable although the original card keeps it outside its
        // DynamicVars: Darkness.OnPlay's passive trigger count and SpoilsMap.SpoilsActIndex.
        int? stateVariable = card switch {
            MegaCrit.Sts2.Core.Models.Cards.Darkness => card.IsUpgraded ? 2 : 1,
            MegaCrit.Sts2.Core.Models.Cards.SpoilsMap spoils => spoils.SpoilsActIndex,
            _ => null
        };
        if (stateVariable is { } stateAmount)
            snapshot.Add(new Element("Modifier") { parent = handle, owner = owner,
                detail = [I("VarKey", card is MegaCrit.Sts2.Core.Models.Cards.Darkness ? "Passives" : "SpoilsActIndex")]
            }.N("amount", stateAmount));
        foreach (var tag in LiveModelData.Tags(card)) snapshot.Add(new Element("Modifier") {
            model = I("CardTag", tag), owner = owner, parent = handle
        }.N("amount", 1));
        DisplayVariables(snapshot, card, preview, handle, owner);
        return handle;
    }
    static void Pile(Snapshot snapshot, IEnumerable<CardModel> source, string pile, int owner,
        Dictionary<object, int> handles, int relics = 0, int potions = 0)
    {
        var cards = new List<CardModel>();
        var row = new Element("PileSummary") { owner = owner, parent = owner, detail = [I("PileKind", pile)] };
        foreach (string name in new[] { "total", "attacks", "skills", "powers", "curses", "statuses", "upgraded",
            "cost_zero", "cost_one", "cost_two", "cost_three", "cost_four_plus", "x_cost", "unplayable" })
            row.N(name, 0);
        row.N("relics", relics).N("potions", potions);
        foreach (var card in source) {
            FrameCaptureBudget.Check();
            cards.Add(card);
            row.N("total", row.numbers["total"] + 1);
            string? type = LiveModelData.Property(card, "Type", () => card.Type) switch { CardType.Attack => "attacks", CardType.Skill => "skills",
                CardType.Power => "powers", CardType.Curse => "curses", CardType.Status => "statuses", _ => null };
            if (type is not null) row.N(type, row.numbers[type] + 1);
            if (card.CurrentUpgradeLevel > 0) row.N("upgraded", row.numbers["upgraded"] + 1);
            int cost = ObservationEnergyCost(card);
            string lane = LiveModelData.Energy(card).CostsX ||
                LiveModelData.Property(card, "HasStarCostX", () => card.HasStarCostX) ? "x_cost" : cost < 0 ? "unplayable" :
                new[] { "cost_zero", "cost_one", "cost_two", "cost_three", "cost_four_plus" }[Math.Min(cost, 4)];
            row.N(lane, row.numbers[lane] + 1);
        }
        int summary = snapshot.Add(row);
        foreach (var (card, index) in cards.Select((c, i) => (c, i))) {
            int handle = Card(snapshot, card, owner, owner, pile, pile == "Hand" ? index : null);
            handles[card] = handle;
            snapshot.Edge(summary, handle, "Member");
        }
    }
    static void Routes(Snapshot snapshot, MapPoint start, Dictionary<object, int> handles)
    {
        var distances = new Dictionary<MapPoint, int>(ReferenceEqualityComparer.Instance) { [start] = 0 };
        var queue = new Queue<MapPoint>();
        queue.Enqueue(start);
        while (queue.TryDequeue(out var point))
            foreach (var child in point.Children)
                if (handles.ContainsKey(child) && distances.TryAdd(child, distances[point] + 1))
                    queue.Enqueue(child);
        foreach (var kind in NativeMapPointTypes) {
            var values = distances.Where(p => p.Key.PointType == kind).Select(p => p.Value).ToArray();
            var row = new Element("RouteSummary") {
                parent = handles[start], detail = [I("MapPointType", kind)]
            }.N("count", values.Length);
            if (values.Length > 0) row.N("nearest", values.Min()).N("farthest", values.Max());
            snapshot.Add(row);
        }
    }

    public static Snapshot Capture(RunState run, int seat, IReadOnlyList<AiAdvisor.LiveOption> options)
        => Project(run, seat, options, false);

    internal static long Signature(RunState run, int seat, IReadOnlyList<AiAdvisor.LiveOption> options)
        => Project(run, seat, options, true).Fingerprint;

    static Snapshot Project(RunState run, int seat, IReadOnlyList<AiAdvisor.LiveOption> options, bool fingerprintOnly)
    {
        FrameCaptureBudget.Check();
        // The simulator has no Dread mode (no dominions or their powers), so the policy never saw a Dread run.
        if (run.GameMode == GameMode.Dread)
            throw new AdviceUnavailableException(AdviceReason.UnsupportedScreen, "LIVE_DREAD_RUN_UNSUPPORTED");
        poolColors.Clear();
        relicPools = null;
        var snapshot = new Snapshot(seat) { FingerprintOnly = fingerprintOnly };
        using var fingerprint = new LiveProjectionFingerprint(snapshot.schema, seat);
        snapshot.FingerprintWriter = fingerprint;
        var handles = new Dictionary<object, int>(ReferenceEqualityComparer.Instance);
        var inputs = options.Select(o => {
            FrameCaptureBudget.Check();
            return o.Input;
        }).ToArray();
        bool multi = run.Players.Count > 1;
        var voteHistory = multi ? mapVoteHistories.GetValue(run, state => new MapVoteHistory(state)) : null;
        bool hasMap = run.Map is not NullActMap;
        bool rewards = run.CurrentRoom is not (EventRoom or TreasureRoom or MerchantRoom) &&
            inputs.Any(a => a.kind is "PickCard" or "Skip" or "RerollCardReward" or "SacrificeCardReward" or "OpenReward" or
                "PickPotion" or "SkipPotion" or "PickRelicReward" or "SkipRelic" or "SkipRewards" or "Collect" or
                "PickSpecialCard");
        // A rest site keeps its own phase while a service's deck choice is open (encoder/solo.rs RunPhase::RestSite).
        if (!multi && run.CurrentRoom is not RestSiteRoom && (run.CurrentRoom is not CombatRoom || !CombatManager.Instance.IsInProgress) &&
            inputs.Any(a => a.kind is "Choose" or "ConfirmChoice" or "PickCardBundle")) rewards = true;
        bool map = inputs.Any(a => a.kind == "Move");
        var combat = (run.CurrentRoom as CombatRoom)?.CombatState;
        bool fighting = combat is not null && CombatManager.Instance.IsInProgress && !rewards && !map;
        string room = run.CurrentRoom switch {
            MerchantRoom => "Shop", RestSiteRoom => "RestSite", TreasureRoom => "Treasure", _ => "Event"
        };
        // Each phase spelled out per registry, so live-vocabulary-test resolves exactly the MpPhase and RunPhase ids sent.
        var phase = multi
            ? I("MpPhase", map ? "Map" : rewards ? "Rewards" : fighting ? "Combat"
                : run.CurrentRoom is EventRoom && run.CurrentRoom.ModelId?.Entry == "NEOW" ? "Neow" : room)
            : I("RunPhase", map ? "MapChoice" : rewards ? "CardReward" : fighting ? "Combat" : room);
        var global = new Element("Global") {
            detail = [phase, I("RoomType", run.CurrentRoom?.RoomType.ToString() ?? "None"),
                hasMap ? I("PublicBossId", run.Act.BossEncounter.Id.Entry) : null]
        }.N("act", run.CurrentActIndex).N("floor", run.TotalFloor).N("ascension", run.AscensionLevel)
            .N("participating_seats", run.Players.Count).N("owner_seat", seat);
        if (run.CurrentMapCoord is { } coord) global.N("current_x", coord.col).N("current_y", coord.row);
        if (fighting) global.N("turn", combat!.RoundNumber).N("side", combat.CurrentSide switch {
            CombatSide.Player => 0, CombatSide.Enemy => 1, _ => -1
        });
        int root = snapshot.Add(global);
        int[] seats = new int[run.Players.Count];
        for (int i = 0; i < run.Players.Count; i++) {
            var player = run.Players[i];
            var pcs = fighting ? player.PlayerCombatState : null;
            var row = new Element("Seat") { parent = root, detail = [I("Character", player.Character.Id.Entry)] }
                .N("absolute_seat", i).N("relative_seat", (i + run.Players.Count - seat) % run.Players.Count)
                .N("hp", player.Creature.CurrentHp).N("max_hp", player.Creature.MaxHp)
                .N("max_energy", player.MaxEnergy).N("gold", player.Gold).N("potion_capacity", player.PotionSlots.Count)
                .F("Alive", player.Creature.IsAlive).F("Participating", true);
            if (pcs is not null) row.N("block", player.Creature.Block).N("energy", pcs.Energy).N("stars", pcs.Stars)
                .N("hand_count", pcs.Hand.Cards.Count).N("draw_count", pcs.DrawPile.Cards.Count)
                .N("discard_count", pcs.DiscardPile.Cards.Count).N("exhaust_count", pcs.ExhaustPile.Cards.Count)
                .N("readiness_generation", pcs.TurnNumber).F("Ready", CombatManager.Instance.IsPlayerReadyToEndTurn(player))
                .N("orb_slots", pcs.OrbQueue.Capacity);
            seats[i] = snapshot.Add(row);
            handles[player] = seats[i];
            // The Fool's arrows: one Arrow row per PlayerCombatState.Arrows slot under its seat, in slot order
            // (native_obs schema arrow_contract).
            if (pcs is not null)
                foreach (var (slot, order) in pcs.Arrows.Select((s, index) => (s, index)))
                    handles[slot] = snapshot.Add(new Element("Arrow") {
                        model = I("ArrowStatus", slot.Status), detail = [I("ArrowStatus", slot.Status)],
                        parent = seats[i], owner = seats[i]
                    }.N("order", order));
        }
        if (fighting) {
            // Combat attach order (CombatState.AttachCreature numbers CombatId), the order the training
            // encoder lists creatures in; monster RNG seeds from the same id.
            var creatures = combat!.Creatures.OrderBy(c => c.CombatId).ToArray();
            foreach (var creature in creatures) {
                int owner = creature.Player is { } player ? seats[run.GetPlayerSlotIndex(player)] :
                    run.Players.Select((p, index) => (p, index))
                        .Where(p => p.p.PlayerCombatState?.Pets.Contains(creature) == true)
                        .Select(p => seats[p.index]).FirstOrDefault();
                var row = new Element("Creature") {
                    parent = root, owner = owner,
                    model = !creature.IsPet && creature.Monster is { } m ? I("MonsterKind", m.Id.Entry) : null,
                    detail = [I("Side", creature.Side)]
                }.N("hp", creature.CurrentHp).N("max_hp", creature.MaxHp).N("block", creature.Block)
                    .F("Alive", creature.IsAlive).F("Targetable", creature.IsHittable).F("Pet", creature.IsPet)
                    .N("creature_index", (int)creature.CombatId!.Value);
                // Displayed attack intents toward the player side: an enemy's own total as the advised seat sees
                // it, a player creature's sum over every living enemy as that player sees it.
                int incomingDamage = 0, incomingHits = 0;
                var viewer = creature.IsPlayer ? creature : run.Players[seat].Creature;
                Creature[] attackers = creature.Side == CombatSide.Enemy ? [creature]
                    : creature.IsPlayer ? combat.Enemies.Where(e => e.IsAlive).ToArray() : Array.Empty<Creature>();
                foreach (var attacker in attackers)
                    foreach (var attack in attacker.Monster?.NextMove.Intents.OfType<AttackIntent>() ?? []) {
                        incomingDamage += AttackDamage(run, attack, viewer, attacker) * attack.Repeats;
                        incomingHits += attack.Repeats;
                    }
                row.N("incoming_damage", incomingDamage).N("incoming_hits", incomingHits);
                if (creature.Player?.PlayerCombatState is { } own) row.N("max_energy", own.MaxEnergy);
                if (creature.Monster?.NextMove.Intents.FirstOrDefault() is { } intent)
                    row.detail = [I("Side", creature.Side), IntentId(intent)];
                handles[creature] = snapshot.Add(row);
            }
            foreach (var creature in creatures) {
                int parent = handles[creature];
                if (creature.Monster is { } monster)
                    foreach (var (intent, order) in monster.NextMove.Intents.Select((v, i) => (v, i))) {
                        var row = new Element("Intent") {
                            model = IntentId(intent), parent = parent, owner = parent,
                            detail = [IntentId(intent)]
                        }.N("order", order);
                        if (intent is AttackIntent attack)
                            row.N("displayed_damage", AttackDamage(run, attack, run.Players[seat].Creature, creature))
                                .N("displayed_hits", attack.Repeats);
                        if (intent is StatusIntent status) row.N("status_cards", status.CardCount);
                        snapshot.Add(row);
                    }
                foreach (var power in creature.Powers.Where(p => p.IsVisible)) {
                    var row = new Element("Power") { model = I("PowerId", power.Id.Entry), parent = parent, owner = parent,
                        detail = [I("PowerType", power.Type), I("PowerStackType", power.StackType)] }
                        .N("amount", power.Amount).N("display_counter", power.DisplayAmount);
                    int handle = snapshot.Add(row);
                    // ImpaledPower.Arrows: each held slot of the applier links to the power (relation Impales).
                    if (power is ImpaledPower impaled && impaled.Applier?.Player is not null)
                        foreach (var arrow in impaled.Arrows)
                            snapshot.Edge(handles.TryGetValue(arrow, out int arrowHandle) ? arrowHandle
                                : throw new InvalidOperationException("impaling arrow outside its applier's slots"), handle, "Impales");
                    if (power.Target is { } target && handles.TryGetValue(target, out int targetHandle))
                        snapshot.Edge(handle, targetHandle, "Target");
                }
            }
        }
        for (int i = 0; i < run.Players.Count; i++) {
            var player = run.Players[i];
            int owner = seats[i];
            Pile(snapshot, player.Deck.Cards, "None", owner, handles, player.Relics.Count, player.PotionSlots.Count(p => p is not null));
            foreach (var (relic, index) in player.Relics.Select((r, at) => (r, at))) {
                handles[relic] = Relic(snapshot, relic, owner, owner, index);
            }
            foreach (var (potion, slot) in player.PotionSlots.Select((p, at) => (p, at))) {
                int handle = Potion(snapshot, potion, owner, owner, slot, player.PotionSlots.Count);
                if (potion is not null) handles[potion] = handle;
            }
            if (fighting && player.PlayerCombatState is { } pcs) {
                foreach (var (orb, index) in pcs.OrbQueue.Orbs.Select((o, at) => (o, at)))
                    snapshot.Add(new Element("Orb") { model = I("OrbType", orb.Id.Entry), owner = owner, parent = owner }
                        .N("order", index).N("passive", decimal.ToInt32(orb.PassiveVal)).N("evoke", decimal.ToInt32(orb.EvokeVal)));
                if (i == seat)
                    foreach (var pile in pcs.AllPiles) Pile(snapshot, pile.Cards, pile.Type.ToString(), owner, handles);
            }
        }
        var screen = new ScreenRows();
        if (fighting && inputs.Any(a => a.kind is "Choose" or "ConfirmChoice"))
            SelectionRows(snapshot, run.Players[seat], seats[seat], options, handles, screen, true);
        var mapOptionOrder = new Dictionary<int, int>();
        if (hasMap) {
        if (map && Environment.GetEnvironmentVariable("STS2_LIVE_PARITY_MAP_TRACE") == "1")
            Console.WriteLine(JsonSerializer.Serialize(new {
                live_map_trace = true,
                current = run.CurrentMapCoord,
                root_children = run.Map.StartingMapPoint.Children.Select(p => new[] { p.coord.col, p.coord.row }),
                current_children = run.CurrentMapPoint?.Children.Select(p => new[] { p.coord.col, p.coord.row }),
                start_points = run.Map.startMapPoints.Select(p => new[] { p.coord.col, p.coord.row })
            }));
        var endpoints = new[] { run.Map.StartingMapPoint, run.Map.BossMapPoint }
            .Concat(run.Map.SecondBossMapPoint is { } secondBoss ? [secondBoss] : Array.Empty<MapPoint>());
        var mapPoints = run.Map.GetAllMapPoints().Concat(endpoints)
            .Where(p => ReferenceEquals(run.Map.GetPoint(p.coord), p)).Distinct()
            .OrderBy(p => p.coord.row).ThenBy(p => p.coord.col).ToArray();
        foreach (var point in mapPoints) {
            int visit = run.VisitedMapCoords.ToList().IndexOf(point.coord);
            var row = new Element("MapNode") { detail = [null, I("MapPointType", point.PointType)] }
                .N("x", point.coord.col).N("y", point.coord.row).N("act", run.CurrentActIndex)
                .F("Revealed", true).F("Reachable", inputs.Any(a => a.kind == "Move" &&
                    a.coord?.SequenceEqual(new[] { point.coord.col, point.coord.row }) == true))
                .F("Current", run.CurrentMapCoord == point.coord).F("Visited", visit >= 0);
            if (visit >= 0) row.N("visit_order", visit);
            handles[point] = snapshot.Add(row);
        }
        foreach (var point in mapPoints)
            foreach (var child in point.Children.OrderBy(p => p.coord.row).ThenBy(p => p.coord.col))
                if (handles.TryGetValue(child, out int target)) snapshot.Edge(handles[point], target, "MapConnection");
        var reachable = mapPoints.Where(p => snapshot.rows[handles[p] - 1].flags["Reachable"]).ToArray();
        IEnumerable<MapPoint> originalOrder = run.CurrentMapCoord == run.Map.StartingMapPoint.coord
            ? run.Map.startMapPoints : run.CurrentMapPoint?.Children ?? Enumerable.Empty<MapPoint>();
        var destinations = reachable.Length <= 1 ? reachable : originalOrder.Where(reachable.Contains).ToArray();
        // Winged Boots opens the whole next row (MapTravel), beyond the current point's children. The native lists
        // them in the order the map generation created its points (sim map.rs get_or_create), which the game's
        // MapPoint constructor order records (MapPointCreated).
        if (destinations.Length != reachable.Length && reachable.Length > 1 && reachable.All(p => MapPointCreatedAt(p) is not null))
            destinations = reachable.OrderBy(p => MapPointCreatedAt(p)).ToArray();
        if (destinations.Length != reachable.Length)
            throw new InvalidOperationException("LIVE_MAP_ORDER_UNAVAILABLE");
        foreach (var (point, index) in destinations.Select((p, i) => (p, i))) {
            mapOptionOrder[handles[point]] = index;
            Routes(snapshot, point, handles);
        }
        bool nextBoss = true;
        var bosses = new[] { (run.Map.BossMapPoint, run.Act.BossEncounter) }
            .Concat(run.Map.SecondBossMapPoint is { } secondPoint && run.Act.SecondBossEncounter is { } secondEncounter
                ? [(secondPoint, secondEncounter)] : Array.Empty<(MapPoint, EncounterModel)>());
        foreach (var ((point, encounter), order) in bosses.Select((boss, index) => (boss, index))) {
            bool complete = run.Players.Any(p => p.Creature.CurrentHp > 0) &&
                run.VisitedMapCoords.Contains(point.coord) && (run.CurrentMapCoord != point.coord || !fighting);
            int boss = snapshot.Add(new Element("Boss") {
                model = I("PublicBossId", encounter.Id.Entry), parent = root
            }.N("order", order).N("act", run.CurrentActIndex)
                .F("Complete", complete).F("Current", nextBoss && !complete));
            snapshot.Edge(boss, handles[point], "Target");
            nextBoss &= complete;
        }
        if (multi)
            foreach (var (player, index) in run.Players.Select((player, index) => (player, index)))
                if (CurrentVote(run, player) is { } vote &&
                    run.Map.GetPoint(vote) is { } destination && handles.TryGetValue(destination, out int target))
                    snapshot.Edge(seats[index], target, "Target");
        }
        ScreenState(snapshot, run, seat, seats[seat], options, handles, screen, fighting);
        var encodedOptions = fighting && inputs.Any(a => a.kind is "PlayCard" or "EndTurn" or "UsePotion" or "DiscardPotion")
            ? GameOptionAdapters.CombatWithMasks(run, run.Players[seat], combat!) : options;
        // Outside combat the native decision also lists the potion belt (encoded only; the advised domain is unchanged).
        if (!fighting && options.Count > 0 && (!multi || inputs.Any(a => a.kind == "Move") || rewards || run.CurrentRoom is EventRoom))
            encodedOptions = [.. encodedOptions, .. GameOptionAdapters.InventoryPotions(seat, run.Players[seat], !multi,
                run.CurrentRoom is MerchantRoom || run.CurrentRoom is EventRoom && RunManager.Instance.EventSynchronizer
                    .GetEventForPlayer(run.Players[seat]).Id.Entry == "FAKE_MERCHANT")];
        for (int index = 0; index < encodedOptions.Count; index++) {
            var option = encodedOptions[index];
            var input = option.Input;
            int owner = seats[seat];
            if (!handles.TryGetValue(option.Option, out int source)) {
                source = option.Option switch {
                    CardModel card => Card(snapshot, card, owner, owner, "None", null),
                    IReadOnlyList<CardModel> bundle => Bundle(snapshot, bundle, owner, 0, input.index ?? index, multi),
                    MapPoint point => handles[point],
                    RestSiteOption rest => snapshot.Add(new Element("RestService") { owner = owner,
                        detail = [I("RestOptionKind", rest.OptionId)] }),
                    RelicModel relic => Relic(snapshot, relic, owner, owner),
                    PotionModel potion => Potion(snapshot, potion, owner, owner),
                    GoldReward gold => snapshot.Add(new Element("Reward") { owner = owner }
                        .N("amount", gold.Amount).N("reward_order", input.reward_index ?? index)),
                    Reward => snapshot.Add(new Element("Reward") { owner = owner }.N("reward_order", input.reward_index ?? index)),
                    MerchantEntry merchant => snapshot.Add(new Element("Offer") { owner = owner }
                        .N("price", merchant.Cost).N("offer_order", input.index ?? index).F("Sold", !merchant.IsStocked)),
                    _ => owner
                };
                if (source != owner) handles[option.Option] = source;
            }
            if (input.kind is "UsePotion" or "DiscardPotion") source = owner;
            if (ReferenceEquals(option.Option, AiAdvisor.Options.Confirm) && screen.Choice > 0)
                source = screen.Choice;
            if (input.kind is "Skip" or "RerollCardReward" or "SacrificeCardReward" && screen.FocusedReward > 0)
                source = screen.FocusedReward;
            int target = option.Target is not null && handles.TryGetValue(option.Target, out int found) ? found : 0;
            if (screen.Targets.TryGetValue(option.Option, out int choiceTarget)) target = choiceTarget;
            if (input.kind == "UsePotion" && option.Option is PotionModel { TargetType: TargetType.Self })
                target = 0;
            if (input.kind == "UsePotion" && !fighting)
                target = option.Option is PotionModel { TargetType: TargetType.AnyPlayer } ? owner : 0;
            var candidate = new Element("Candidate");
            if (screen.Parameters.TryGetValue(option.Option, out int parameter)) candidate.N("parameter", parameter);
            if (screen.Amounts.TryGetValue(option.Option, out int amount)) candidate.N("amount", amount);
            if (input.kind == "Choose" && screen.Choice > 0 && screen.Targets.ContainsKey(option.Option))
                candidate.F("Selected", snapshot.rows[screen.Targets[option.Option] - 1].flags["Selected"]);
            if (option.Option is CardModel cardSource && input.kind == "PlayCard") {
                candidate.N("energy_cost", ObservationEnergyCost(cardSource))
                    .N("star_cost", ObservationStarCost(cardSource));
                var preview = Preview(cardSource, option.Target as Creature);
                CardValues(candidate, preview, "display_damage", "display_block");
                if (target > 0) DisplayVariables(snapshot, cardSource, preview, source, owner, target);
            }
            int? cost = screen.GoldCosts.TryGetValue(option.Option, out var shown) ? shown : input.price;
            if (cost is { } price) candidate.N("gold_cost", price);
            if (input.coord is { Length: 2 } destination) candidate.N("x", destination[0]).N("y", destination[1]);
            if (input.kind == "Move" && option.Option is MapPoint) target = source;
            // Recorded inputs named apart from their native action: the chest open (SoloCommand::OpenTreasure,
            // MpOpenTreasure) and Mend's target pick (MpRestMend).
            snapshot.AddOption(option.Binding, screen.ActionFor(option.Option, input.kind switch {
                    "OpenChest" => "TreasureOpen", "MendTarget" => "Choose", _ => input.kind }),
                source, target, screen.Models.GetValueOrDefault(option.Option, Model(option.Option)), candidate, option.Legal);
        }
        if (!multi && mapOptionOrder.Count > 0)
            snapshot.OrderOptions(o => mapOptionOrder.GetValueOrDefault(o.source, int.MaxValue));
        snapshot.Fingerprint = fingerprint.Finish();
        snapshot.FingerprintWriter = null;
        return snapshot;
    }
}
