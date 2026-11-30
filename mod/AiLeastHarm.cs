using System.Reflection;
using System.Runtime.CompilerServices;
using HarmonyLib;
using HumanPlayRecorder.Ai;
using MegaCrit.Sts2.Core.CardSelection;
using MegaCrit.Sts2.Core.Commands;
using MegaCrit.Sts2.Core.Entities.Cards;
using MegaCrit.Sts2.Core.Entities.RestSite;
using MegaCrit.Sts2.Core.Events;
using MegaCrit.Sts2.Core.HoverTips;
using MegaCrit.Sts2.Core.Models;

namespace HumanPlayRecorder;

/// <summary>What an AI seat picks when it acts without advice (AiFallback.cs): the least harmful legal option.
/// Leaving (skip, cancel, proceed, confirm, end the turn, an event's proceed option) comes first, then options proven
/// free, then options whose cost the mod cannot establish; an option that pays gold or HP, removes or transforms
/// cards, takes a curse or loses a relic only when nothing else is legal. A forced card selection (MinSelect &gt; 0,
/// not cancelable) takes its minimum by <see cref="Pick"/>.</summary>
internal static class AiLeastHarm
{
    /// <summary>Ranked best first. <see cref="Free"/> is proven: an option that only moves or obtains (a map move,
    /// a reward, a card, relic or potion that is not a curse or status), or an event or rest-site option whose own
    /// code calls only known free commands. <see cref="Unknown"/>: its code calls a command the mod does not
    /// classify or a game method outside its own type, the walk reached its limit, or there is no code to read.</summary>
    internal enum Harm { Leave, Free, Unknown, Costly }

    /// <summary>The least harmful legal option, in offered order within a harm level; null when none is legal.</summary>
    internal static AiAdvisor.LiveOption? Choose(IReadOnlyList<AiAdvisor.LiveOption> options) =>
        options.Where(option => option.Legal).OrderBy(Of).FirstOrDefault();

    internal static Harm Of(AiAdvisor.LiveOption option) => option.Action switch {
        AiAdvisor.DecisionAction.Skip or AiAdvisor.DecisionAction.Proceed or AiAdvisor.DecisionAction.Confirm or
            AiAdvisor.DecisionAction.EndTurn => Harm.Leave,
        AiAdvisor.DecisionAction.BuyCard or AiAdvisor.DecisionAction.BuyRelic or AiAdvisor.DecisionAction.BuyPotion or
            AiAdvisor.DecisionAction.RemoveCard or AiAdvisor.DecisionAction.DiscardPotion or
            AiAdvisor.DecisionAction.UsePotion => Harm.Costly,
        AiAdvisor.DecisionAction.EventChoice when option.Option is EventOption choice =>
            choice.IsProceed ? Harm.Leave : Of(choice),
        AiAdvisor.DecisionAction.RestOption when option.Option is RestSiteOption rest =>
            CodeCost(rest.GetType().GetMethod(nameof(RestSiteOption.OnSelect), Type.EmptyTypes)).Harm,
        _ when option.Option is CardModel card && Unwanted(card) => Harm.Costly,
        AiAdvisor.DecisionAction.Move or AiAdvisor.DecisionAction.OpenReward or AiAdvisor.DecisionAction.Collect or
            AiAdvisor.DecisionAction.PickCard or AiAdvisor.DecisionAction.PickRelic or AiAdvisor.DecisionAction.PickPotion =>
            Harm.Free,
        _ => Harm.Unknown,
    };

    /// <summary>An event option costs when the game flags it as one that can kill (it deals damage or lowers max
    /// HP), shows a curse it adds, or its own code calls a costly command; else its code decides.</summary>
    static Harm Of(EventOption choice) =>
        choice.WillKillPlayer is not null || choice.HoverTips.OfType<CardHoverTip>().Any(tip => tip.Card.Type == CardType.Curse)
            ? Harm.Costly
            : CodeCost(EventOptions.OnChosen?.GetValue(choice) is Delegate { Method: var chosen } ? chosen : null).Harm;

    static class EventOptions
    {
        internal static readonly PropertyInfo? OnChosen = AccessTools.Property(typeof(EventOption), "OnChosen");
    }

    // The game commands that pay gold, HP or max HP, take cards out of the deck or downgrade or change them, add
    // curses, or take a relic, potion or potion slot away. A call to one of them anywhere in an option's own code
    // makes it costly. Entries are only compared with the methods an option calls, so a command absent from the
    // loaded build (RemoveAllUpgrades before 0.114.0) never matches and disables nothing.
    static readonly HashSet<(Type, string)> CostlyCommands = [
        Command(typeof(PlayerCmd), nameof(PlayerCmd.LoseGold)),
        Command(typeof(PlayerCmd), nameof(PlayerCmd.LoseMaxPotionCount)),
        Command(typeof(CreatureCmd), nameof(CreatureCmd.Damage)),
        Command(typeof(CreatureCmd), nameof(CreatureCmd.LoseMaxHp)),
        Command(typeof(CreatureCmd), nameof(CreatureCmd.Kill)),
        Command(typeof(CardPileCmd), nameof(CardPileCmd.RemoveFromDeck)),
        Command(typeof(CardPileCmd), nameof(CardPileCmd.AddCursesToDeck)),
        Command(typeof(CardPileCmd), nameof(CardPileCmd.AddCurseToDeck)),
        Command(typeof(CardCmd), nameof(CardCmd.Transform)),
        Command(typeof(CardCmd), nameof(CardCmd.TransformTo)),
        Command(typeof(CardCmd), nameof(CardCmd.TransformToRandom)),
        Command(typeof(CardCmd), nameof(CardCmd.Downgrade)),
        Command(typeof(CardCmd), nameof(CardCmd.RemoveAllUpgrades)),
        Command(typeof(CardSelectCmd), nameof(CardSelectCmd.FromDeckForTransformation)),
        Command(typeof(CardSelectCmd), nameof(CardSelectCmd.FromDeckForRemoval)),
        Command(typeof(RelicCmd), nameof(RelicCmd.Remove)),
        Command(typeof(RelicCmd), nameof(RelicCmd.Melt)),
        Command(typeof(RelicCmd), nameof(RelicCmd.Replace)),
        Command(typeof(PotionCmd), nameof(PotionCmd.Discard)),
    ];
    // The commands that only give (heal, gold, max HP, a relic, a potion, a reward, an upgrade, a choice of cards to
    // obtain) or only wait, show or say something. Any other command leaves the option's cost unknown.
    static readonly HashSet<(Type, string)> FreeCommands = [
        Command(typeof(CreatureCmd), nameof(CreatureCmd.Heal)),
        Command(typeof(CreatureCmd), nameof(CreatureCmd.GainMaxHp)),
        Command(typeof(CreatureCmd), nameof(CreatureCmd.GainBlock)),
        Command(typeof(CreatureCmd), nameof(CreatureCmd.TriggerAnim)),
        Command(typeof(PlayerCmd), nameof(PlayerCmd.GainGold)),
        Command(typeof(PlayerCmd), nameof(PlayerCmd.GainMaxPotionCount)),
        Command(typeof(PlayerCmd), nameof(PlayerCmd.MimicRestSiteHeal)),
        Command(typeof(RelicCmd), nameof(RelicCmd.Obtain)),
        Command(typeof(PotionCmd), nameof(PotionCmd.TryToProcure)),
        Command(typeof(RewardsCmd), nameof(RewardsCmd.OfferCustom)),
        Command(typeof(RewardsCmd), nameof(RewardsCmd.GenerateCustom)),
        Command(typeof(CardCmd), nameof(CardCmd.Upgrade)),
        Command(typeof(CardCmd), nameof(CardCmd.Preview)),
        Command(typeof(CardCmd), nameof(CardCmd.PreviewCardPileAdd)),
        Command(typeof(CardSelectCmd), nameof(CardSelectCmd.FromDeckForUpgrade)),
        Command(typeof(CardSelectCmd), nameof(CardSelectCmd.FromChooseACardScreen)),
        Command(typeof(CardSelectCmd), nameof(CardSelectCmd.FromChooseABundleScreen)),
        Command(typeof(CardSelectCmd), nameof(CardSelectCmd.FromSimpleGridForRewards)),
        Command(typeof(RelicSelectCmd), nameof(RelicSelectCmd.FromChooseARelicScreen)),
        Command(typeof(Cmd), nameof(Cmd.Wait)),
        Command(typeof(Cmd), nameof(Cmd.TryWait)),
        Command(typeof(Cmd), nameof(Cmd.CustomScaledWait)),
    ];
    [GameNameMatchOnly]
    static (Type, string) Command(Type type, string name) => (type, name);
    static readonly HashSet<Type> ShowOnlyCommands = [typeof(SfxCmd), typeof(VfxCmd), typeof(TalkCmd), typeof(ThinkCmd)];

    internal readonly record struct Cost(Harm Harm, string Why);
    static readonly ConditionalWeakTable<MethodBase, StrongBox<Cost>> costs = new();

    /// <summary>The cost of an option's code: the method, its async/iterator body and the methods it calls on its own
    /// type (and the types it derives from or is nested in), at most 256 methods. A costly command anywhere makes it
    /// <see cref="Harm.Costly"/>. It is <see cref="Harm.Free"/> only when the walk finished and every other game
    /// call is a known free or show-only command, a property getter or a constructor; else <see cref="Harm.Unknown"/>, with the
    /// first call that left it unknown.</summary>
    internal static Cost CodeCost(MethodBase? root)
    {
        if (root is null) return new(Harm.Unknown, "no code to read");
        return costs.GetValue(root, method => new(Walk(method))).Value;
        static Cost Walk(MethodBase root)
        {
            var owner = Outermost(root.DeclaringType);
            var seen = new HashSet<MethodBase>();
            var queue = new Queue<MethodBase>([root]);
            string? unknown = null;
            while (queue.TryDequeue(out var method)) {
                if (!seen.Add(method)) continue;
                if (seen.Count > 256) { unknown ??= "the walk reached 256 methods"; break; }
                if (method.GetCustomAttribute<StateMachineAttribute>()?.StateMachineType.GetMethod("MoveNext",
                        BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic) is { } body)
                    queue.Enqueue(body);
                foreach (var called in GameDependencies.CalledMethods(method)) {
                    if (called.DeclaringType is not { } type || type.Assembly != typeof(CardModel).Assembly) continue;
                    if (CostlyCommands.Contains((type, called.Name))) return new(Harm.Costly, type.Name + "." + called.Name);
                    if (owner is not null && Outermost(type) is { } outer && outer.IsAssignableFrom(owner)) queue.Enqueue(called);
                    else if (!FreeCommands.Contains((type, called.Name)) && !ShowOnlyCommands.Contains(type) && !called.IsConstructor &&
                        !(called.IsSpecialName && called.Name.StartsWith("get_", StringComparison.Ordinal)))
                        unknown ??= type.Name + "." + called.Name;
                }
            }
            return unknown is null ? new(Harm.Free, "only free commands") : new(Harm.Unknown, unknown);
        }
        static Type? Outermost(Type? type) { while (type?.DeclaringType is { } outer) type = outer; return type; }
    }

    static bool Unwanted(CardModel card) => card.Type is CardType.Curse or CardType.Status;

    static readonly Lazy<HashSet<(string, string)>> losingPrompts = new(() => new[] {
        CardSelectorPrefs.TransformSelectionPrompt, CardSelectorPrefs.ExhaustSelectionPrompt,
        CardSelectorPrefs.RemoveSelectionPrompt, CardSelectorPrefs.DiscardSelectionPrompt,
        CardSelectorPrefs.AbsorbSelectionPrompt,
    }.Select(prompt => (prompt.LocTable, prompt.LocEntryKey)).ToHashSet());

    /// <summary>True when the chosen cards leave the deck or hand or change into others: the game's transform,
    /// removal and discard selectors, or a selection prompting to transform, exhaust, remove, discard or absorb.</summary>
    internal static bool SelectionLosesCards(string? selector, CardSelectorPrefs prefs) =>
        selector is nameof(CardSelectCmd.FromDeckForTransformation) or nameof(CardSelectCmd.FromDeckForRemoval) or
            nameof(CardSelectCmd.FromHandForDiscard) ||
        prefs.Prompt is { } prompt && losingPrompts.Value.Contains((prompt.LocTable, prompt.LocEntryKey));

    /// <summary>The documented least-harm rule for a forced selection of <paramref name="count"/> cards. When the
    /// chosen cards are lost (transform, exhaust, remove, discard, absorb), the ones whose loss harms least go first:
    /// curses, then statuses, then basic cards, then common, uncommon, rare and the other rarities, unupgraded
    /// before upgraded. Otherwise (the chosen cards are kept, upgraded, enchanted or obtained) curses and statuses go
    /// last. Ties keep the offered order.</summary>
    internal static CardModel[] Pick(IReadOnlyList<CardModel> cards, int count, bool losesCards) =>
        cards.Select((card, index) => (card, index))
            .OrderBy(pair => losesCards ? LossRank(pair.card) : Unwanted(pair.card) ? 1 : 0)
            .ThenBy(pair => losesCards ? pair.card.CurrentUpgradeLevel : 0)
            .ThenBy(pair => pair.index)
            .Take(Math.Max(0, count)).Select(pair => pair.card).ToArray();

    static int LossRank(CardModel card) => card.Type switch {
        CardType.Curse => 0,
        CardType.Status => 1,
        _ => card.Rarity switch {
            CardRarity.Basic => 2, CardRarity.Common => 3, CardRarity.Uncommon => 4, CardRarity.Rare => 5, _ => 6,
        },
    };

    /// <summary>A card to obtain from a forced pick: the first that is not a curse or status.</summary>
    internal static int CardIndex(IReadOnlyList<CardModel> cards) =>
        cards.Count == 0 ? -1 : cards.ToList().IndexOf(Pick(cards, 1, losesCards: false)[0]);

    /// <summary>The bundle with the fewest curses and statuses, first in offered order on a tie.</summary>
    internal static int BundleIndex(IReadOnlyList<IReadOnlyList<CardModel>> bundles) =>
        bundles.Count == 0 ? -1 : bundles.Select((bundle, index) => (harm: bundle.Count(Unwanted), index))
            .OrderBy(pair => pair.harm).ThenBy(pair => pair.index).First().index;
}
