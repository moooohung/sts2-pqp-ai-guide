using System.Collections;
using System.Globalization;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using MegaCrit.Sts2.Core.Localization.DynamicVars;
using MegaCrit.Sts2.Core.Models;

namespace HumanPlayRecorder;

public sealed record VanillaCatalog(string game_hash, string fingerprint, SortedDictionary<string, string> models);

public static class VanillaContent
{
    public static bool Relevant(AbstractModel m) => !m.IsMock && m is (CardModel or RelicModel or PotionModel or PowerModel or
        EventModel or MonsterModel or EncounterModel or CharacterModel or ActModel or CardPoolModel or RelicPoolModel or PotionPoolModel or
        AfflictionModel or EnchantmentModel or OrbModel or ModifierModel);
    // Audited canonical gameplay properties, not localized strings, art or mutable run state.
    static readonly string[] Properties = [
        "Type","Rarity","MultiplayerConstraint","CanonicalEnergyCost","HasEnergyCostX","CanonicalStarCost",
        "HasStarCostX","TargetType","CanonicalKeywords","CanonicalTags","MaxUpgradeLevel","CanBeGeneratedInCombat",
        "CanBeGeneratedByModifiers","GainsBlock","IsAllowedInShops","HasUponPickupEffect","IsStackable",
        "SpawnsPets","AddsPet","MerchantCost","Usage","InstanceType","StackType","IsDeterministic","IsShared",
        "StartingHp","StartingGold","MaxEnergy","BaseOrbSlotCount","StartingDeck","StartingRelics","StartingPotions",
        "MinInitialHp","MaxInitialHp","RoomType","IsWeak","ShouldGiveRewards","MinGoldReward","MaxGoldReward",
        "AllPossibleMonsters","Tags","AllCards","AllRelics","AllPotions","Index","IsDefault","BaseNumberOfRooms",
        "NumberOfWeakEncounters","AllEncounters","AllAncients","AllEvents","IsColorless"
    ];
    static PropertyInfo? Find(Type type, string name)
    {
        for (Type? t=type; t is not null; t=t.BaseType)
        {
            var p=t.GetProperty(name,BindingFlags.Public|BindingFlags.NonPublic|BindingFlags.Instance|BindingFlags.DeclaredOnly);
            if(p is not null) return p;
        }
        return null;
    }
    static object? Value(object? v) => v switch {
        null => null, AbstractModel m => m.Id.ToString(), ModelId id => id.ToString(),
        string s => s, Enum e => e.ToString(), bool or byte or int or long or float or double or decimal => v,
        IEnumerable list => list.Cast<object?>().Select(Value).ToArray(),
        _ => throw new InvalidOperationException("unsupported canonical value: "+v.GetType().FullName)
    };
    public static string ModelHash(AbstractModel model)
    {
        var data=new SortedDictionary<string,object?>(StringComparer.Ordinal) {
            ["id"]=model.Id.ToString(),["type"]=model.GetType().FullName
        };
        foreach(string name in Properties)
        {
            var p=Find(model.GetType(),name);
            if(p?.GetMethod is null || p.GetIndexParameters().Length!=0) continue;
            data[name]=Value(p.GetValue(model));
        }
        var canonical=Find(model.GetType(),"CanonicalVars")?.GetValue(model) as IEnumerable<DynamicVar>;
        if(canonical is not null) data["vars"]=canonical.Select(v=>new {
            name=v.Name,type=v.GetType().FullName,value=v.BaseValue.ToString(CultureInfo.InvariantCulture)
        }).OrderBy(v=>v.name,StringComparer.Ordinal).ToArray();
        // Method bytecode seals model-specific rules as well as exposed constants.
        data["rules"]=model.GetType().GetMethods(BindingFlags.Public|BindingFlags.NonPublic|BindingFlags.Instance|BindingFlags.DeclaredOnly)
            .Where(m=>RuntimeGameplayPatchClassifier.IsGameplay(m) && m.GetMethodBody() is not null)
            .OrderBy(m=>m.ToString(),StringComparer.Ordinal)
            .Select(m=>m.ToString()+":"+Convert.ToHexString(SHA256.HashData(m.GetMethodBody()!.GetILAsByteArray()!))).ToArray();
        return Hash(JsonSerializer.SerializeToUtf8Bytes(data));
    }
    public static string Hash(byte[] bytes)=>Convert.ToHexStringLower(SHA256.HashData(bytes));
    public static VanillaCatalog Generate(Func<AbstractModel,bool>? include=null)
    {
        var builder=new CatalogBuilder(include);
        builder.Step(null);
        return builder.Catalog();
    }
    /// <summary>Hashes the game's models a step at a time, on the thread that steps it.</summary>
    internal sealed class CatalogBuilder(Func<AbstractModel,bool>? include)
    {
        AbstractModel[]? models;
        int next;
        readonly SortedDictionary<string,string> hashes=new(StringComparer.Ordinal);
        /// <summary>Hashes models until <paramref name="deadline"/> (Stopwatch ticks) has passed, or all of them
        /// when it is null; true once every model is hashed.</summary>
        public bool Step(long? deadline)
        {
            models??=ModelDb.All.Where(Relevant).Where(include??(_=>true)).OrderBy(m=>m.Id.ToString(),StringComparer.Ordinal).ToArray();
            while(next<models.Length)
            {
                var model=models[next++];
                hashes.Add(model.Id.ToString(),ModelHash(model));
                if(deadline is { } end && System.Diagnostics.Stopwatch.GetTimestamp()>=end) break;
            }
            return next>=models.Length;
        }
        public VanillaCatalog Catalog()
        {
            string game=GameBuild.FileSha256(typeof(ModelDb).Assembly.Location);
            return new(game,Hash(Encoding.UTF8.GetBytes(string.Join("\n",hashes.Select(p=>p.Key+"="+p.Value)))),hashes);
        }
    }
    // A build other than the verified one has no shipped catalog: its baseline is the loaded game's own models (mod
    // models are not in it, so the content gate still refuses them). A mod that changed a game model changes this
    // fingerprint, so the server can compare it with the build's clean fingerprint (--generate-vanilla on the
    // unmodded game) once the build is verified.
    static readonly Func<AbstractModel,bool> GameModels=m=>m.GetType().Assembly==typeof(ModelDb).Assembly;
    static VanillaCatalog Build()=>GameBuild.Verified?Load():Generate(GameModels);
    static readonly object baselineGate=new();
    static Task<VanillaCatalog>? baseline;
    static CatalogBuilder? building;
    /// <summary>Recording only (its activation), so the first recorded run does not pay for the baseline; advice
    /// never reads it. The shipped catalog is read off the main thread: it touches no game state. The loaded game's
    /// models are hashed on the main thread by <see cref="BaselineFrame"/>, a few milliseconds a frame, because their
    /// getters fill unsynchronized lazy caches (CardPoolModel.AllCards, ModelDb's static lists) and can run other
    /// mods' code (ModHelper.ConcatModelsFromMods).</summary>
    internal static void PrepareBaseline()
    {
        lock(baselineGate)
        {
            if(baseline is not null||building is not null) return;
            if(GameBuild.Verified) baseline=Task.Run(Load);
            else building=new CatalogBuilder(GameModels);
        }
    }
    /// <summary>Recording's undo: forgets the baseline, so a build in progress stops and a finished read is
    /// ignored.</summary>
    internal static void CancelBaseline() { lock(baselineGate) { baseline=null; building=null; } }
    internal static bool BaselinePending { get { lock(baselineGate) return building is not null; } }
    /// <summary>Main thread, each frame while Recording is on: hashes models for at most <paramref name="budget"/>.</summary>
    internal static void BaselineFrame(TimeSpan budget)
    {
        CatalogBuilder? builder;
        lock(baselineGate) builder=building;
        if(builder is not null) Advance(builder,System.Diagnostics.Stopwatch.GetTimestamp()+(long)(budget.TotalSeconds*System.Diagnostics.Stopwatch.Frequency));
    }
    static void Advance(CatalogBuilder builder,long? deadline)
    {
        Task<VanillaCatalog> result;
        try
        {
            if(!builder.Step(deadline)) return;
            result=Task.FromResult(builder.Catalog());
        }
        catch(Exception error) { result=Task.FromException<VanillaCatalog>(error); }
        lock(baselineGate) if(ReferenceEquals(building,builder)) { building=null; baseline=result; }
    }
    /// <summary>The run's content baseline: the shipped catalog on the verified build, else the loaded game's (a
    /// recorded run that starts before the frames finished it finishes it now, on the main thread). Built once; a
    /// build that failed throws its error to every recording that asks, which then is not recorded.</summary>
    public static VanillaCatalog Baseline
    {
        get {
            CatalogBuilder? builder;
            lock(baselineGate) builder=building;
            if(builder is not null) Advance(builder,null);
            Task<VanillaCatalog> task;
            lock(baselineGate) task=baseline??=BuildNow();
            return task.GetAwaiter().GetResult();
        }
    }
    static Task<VanillaCatalog> BuildNow()
    {
        try { return Task.FromResult(Build()); }
        catch(Exception error) { return Task.FromException<VanillaCatalog>(error); }
    }
    /// <summary>Test seam: replaces the baseline (a faulted task simulates a baseline that cannot be built).</summary>
    internal static void SetBaselineForTest(Task<VanillaCatalog>? value) { lock(baselineGate) { baseline=value; building=null; } }
    /// <summary>The training decision of a recording that passed the content gate: "trainable" on the verified build;
    /// "unverified" on another build, uploaded and shown but kept out of training until that build is verified.</summary>
    public static string Decision=>GameBuild.Verified?"trainable":"unverified";
    public static VanillaCatalog Load()
    {
        using var s=typeof(VanillaContent).Assembly.GetManifestResourceStream("HumanPlayRecorder.vanilla-content.json")
            ?? throw new InvalidOperationException("vanilla catalog missing");
        return JsonSerializer.Deserialize<VanillaCatalog>(s)!;
    }
}
