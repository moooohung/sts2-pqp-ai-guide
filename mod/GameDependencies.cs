using System.Reflection;
using System.Reflection.Emit;
using System.Reflection.Metadata;
using System.Reflection.Metadata.Ecma335;
using System.Reflection.PortableExecutable;
using System.Text.RegularExpressions;

namespace HumanPlayRecorder;

/// <summary>Marks a string parameter whose argument names a game member the method reads by reflection. The start-up
/// self-check takes every literal passed to it, looks it up as a member of <see cref="Kind"/> on <see cref="Type"/>
/// (or the static type of the parameter named <see cref="On"/> at that call) and, with <see cref="As"/>, requires
/// its type to fit the method's generic argument of that name; a failure is charged to the calling method.</summary>
/// <summary>Marks a helper that takes typeof(T) and a member name only to compare them with the members code calls
/// (AiLeastHarm's command tables). The name is never looked up, so an absent one is not a dependency: on a build
/// without that member it simply never matches.</summary>
[AttributeUsage(AttributeTargets.Method)]
internal sealed class GameNameMatchOnlyAttribute : Attribute;

[AttributeUsage(AttributeTargets.Parameter)]
internal sealed class GameMemberAttribute(MemberTypes kind) : Attribute
{
    public MemberTypes Kind { get; } = kind;
    public Type? Type { get; init; }
    public string? On { get; init; }
    public string? As { get; init; }
}

/// <summary>
/// The start-up self-check. It reads this assembly's own IL and resolves, in the game assembly actually loaded,
/// every type, method and field the code references, with the runtime's own binder (so a changed signature fails
/// exactly as the JIT would fail), every member it looks up by name through reflection (Harmony patch targets,
/// private fields), and every type its method signatures and locals use. A failed reference is charged to the
/// methods that hold it; a feature (<see cref="GameFeature"/>) fails when any method reachable from its entry
/// points holds one. Reachability follows calls, delegates, reflection by name of this assembly's own methods and
/// the static constructors of the fields read; it stops at another feature's entry point, which is only ever called
/// behind that feature's own switch or an exception boundary.
/// </summary>
public static class GameDependencies
{
    public sealed record Failure(string Member, bool Game, string Error);

    public sealed class Report
    {
        readonly Analysis analysis;
        internal Report(Analysis analysis, TimeSpan elapsed) { this.analysis = analysis; Elapsed = elapsed; }
        public TimeSpan Elapsed { get; }
        /// <summary>Distinct references resolved against the loaded game and runtime.</summary>
        public int Checked => analysis.DependencyCount;
        /// <summary>Of those, the ones naming a game (sts2) type or member.</summary>
        public int GameMembers => analysis.GameDependencyCount;
        public IReadOnlyList<Failure> Failures => analysis.Failures;
        /// <summary>Failed members reachable from the feature's entry points, each with one call path to it.</summary>
        public IReadOnlyList<string> FailuresOf(GameFeature feature) => analysis.FeatureFailures(feature);
        /// <summary>Game (sts2) members reachable from the feature's entry points.</summary>
        public IReadOnlyList<string> GameMembersOf(GameFeature feature) => analysis.FeatureGameMembers(feature);
        /// <summary>Failed members reachable from one method of this assembly (a Harmony patch method).</summary>
        public IReadOnlyList<string> FailuresOf(MethodBase method) =>
            method.Module == typeof(GameDependencies).Module ? analysis.MethodFailures(method.MetadataToken) : [];
        /// <summary>True when an optional part (<see cref="Optional"/>) can run on the loaded game.</summary>
        public bool Usable(MethodBase method) => FailuresOf(method).Count == 0;
        /// <summary>Entry points that name no method of this assembly (a renamed method left in the table).</summary>
        public IReadOnlyList<string> UnknownEntries => analysis.UnknownEntries;
    }

    static readonly object gate = new();
    static Report? current;
    /// <summary>The check of the loaded game, run once per process.</summary>
    public static Report Current { get { lock (gate) return current ??= Check(); } }

    public static Report Check()
    {
        var watch = System.Diagnostics.Stopwatch.StartNew();
        var analysis = new Analysis(typeof(GameDependencies).Assembly);
        return new Report(analysis, watch.Elapsed);
    }

    /// <summary>Each feature's entry points: the methods its installer and the other features call into.</summary>
    internal static readonly (GameFeature Feature, string Type, string[] Methods)[] Entries = [
        (GameFeature.Recording, "HumanPlayRecorder.RecorderMod", ["InstallRecording"]),
        (GameFeature.MainMenu, "HumanPlayRecorder.FirstLaunchNotice", ["Install"]),
        (GameFeature.MainMenu, "HumanPlayRecorder.SavedAiRunGuard", ["Install"]),
        (GameFeature.ReplayBrowser, "HumanPlayRecorder.ReplayLinks", ["AddMenuButton", "DebugPreview"]),
        (GameFeature.Settings, "HumanPlayRecorder.Settings.ModSettingsUi", ["Install"]),
        (GameFeature.OriginalRules, "HumanPlayRecorder.VanillaGuard.ContentPools", ["Install"]),
        (GameFeature.Recommendations, "HumanPlayRecorder.RecorderMod", ["InstallAdvisorIntegration"]),
        (GameFeature.CombatAdvice, "HumanPlayRecorder.Ai.GameOptionAdapters", ["Combat", "CombatWithMasks"]),
        (GameFeature.MapAdvice, "HumanPlayRecorder.Ai.GameOptionAdapters", ["Map"]),
        (GameFeature.EventAdvice, "HumanPlayRecorder.Ai.GameOptionAdapters", ["Events"]),
        (GameFeature.EventAdvice, "HumanPlayRecorder.Ai.LiveObservation", ["EventRows"]),
        (GameFeature.RestSiteAdvice, "HumanPlayRecorder.Ai.GameOptionAdapters", ["Rest"]),
        (GameFeature.RestSiteAdvice, "HumanPlayRecorder.Ai.LiveObservation", ["RestRows"]),
        (GameFeature.ShopAdvice, "HumanPlayRecorder.Ai.GameOptionAdapters", ["Shop"]),
        (GameFeature.TreasureAdvice, "HumanPlayRecorder.Ai.GameOptionAdapters", ["Treasure", "TreasureVote"]),
        (GameFeature.TreasureAdvice, "HumanPlayRecorder.Ai.LiveObservation", ["TreasureRows"]),
        (GameFeature.CardRewardAdvice, "HumanPlayRecorder.Ai.GameOptionAdapters", ["CardReward", "Bundles", "Cards"]),
        (GameFeature.RewardsAdvice, "HumanPlayRecorder.Ai.GameOptionAdapters", ["Rewards", "PotionReward", "RelicReward"]),
        (GameFeature.RewardsAdvice, "HumanPlayRecorder.Ai.LiveObservation", ["RewardRows"]),
        (GameFeature.CardSelectionAdvice, "HumanPlayRecorder.Ai.LiveObservation",
            ["SelectionOptions", "CurrentSelectionOptions", "SelectionRows"]),
        (GameFeature.AiTeammates, "HumanPlayRecorder.MultiplayerAi", ["Install"]),
        // What the advisor's frame calls for AI seats, only while AiTeammates is on (RecorderMod.AdvisorFrame).
        (GameFeature.AiTeammates, "HumanPlayRecorder.RecorderMod", ["AiPresenceFrame", "AiFallbackFrame",
            "AiProtocolFrame", "AiDispatchReady", "AiTryPrepare", "AiClearPresence", "AiPublished", "AiOptions", "AiScreenOptions", "AiParent"]),
        (GameFeature.MultiplayerRecording, "HumanPlayRecorder.RecorderMod", ["InstallMultiplayerRecording"]),
    ];

    /// <summary>Other features' entries that a feature calls itself and is charged for. An AI teammate acts on every
    /// screen with that screen's legal options (its timed fallback), but not with the screen's advice: a screen whose
    /// observation is broken refuses the AI seat's advice and the fallback acts.</summary>
    internal static readonly (GameFeature Feature, string Type, string[] Methods)[] Calls = [
        (GameFeature.AiTeammates, "HumanPlayRecorder.Ai.GameOptionAdapters", ["Combat", "CombatWithMasks", "Map",
            "Events", "Rest", "Shop", "Treasure", "TreasureVote", "CardReward", "Bundles", "Cards", "Rewards",
            "PotionReward", "RelicReward"]),
        (GameFeature.AiTeammates, "HumanPlayRecorder.Ai.LiveObservation", ["SelectionOptions"]),
    ];

    /// <summary>Optional parts of a feature: a failure inside one is not charged to its callers, which ask
    /// <see cref="Report.Usable"/> and run without it. Each is [MethodImpl(NoInlining)], so a caller never
    /// compiles its body.</summary>
    internal static readonly (string Type, string[] Methods)[] Optional = [
        // The upgraded card a smith or upgrade screen previews: without it rest-site and card-selection advice see
        // the card as it is.
        ("HumanPlayRecorder.Ai.UpgradePreviews", ["Upgraded"]),
    ];

    static readonly Dictionary<short, OpCode> Codes = typeof(OpCodes)
        .GetFields(BindingFlags.Public | BindingFlags.Static)
        .Select(field => (OpCode)field.GetValue(null)!)
        .ToDictionary(code => code.Value);
    static readonly Dictionary<short, OperandType> Operands = Codes.ToDictionary(pair => pair.Key, pair => pair.Value.OperandType);

    /// <summary>The methods a loaded method's IL calls, as the runtime binds them.</summary>
    internal static IEnumerable<MethodBase> CalledMethods(MethodBase method)
    {
        byte[] il = method.GetMethodBody()?.GetILAsByteArray() ?? [];
        Type[]? typeArgs = method.DeclaringType is { IsGenericType: true } type ? type.GetGenericArguments() : null;
        Type[]? methodArgs = method.IsGenericMethod ? method.GetGenericArguments() : null;
        for (int at = 0; at < il.Length;) {
            short code = il[at++];
            if (code == 0xFE) code = unchecked((short)(0xFE00 | il[at++]));
            var operand = Operands[code];
            if (operand == OperandType.InlineMethod) {
                MethodBase? called = null;
                try { called = method.Module.ResolveMethod(BitConverter.ToInt32(il, at), typeArgs, methodArgs); }
                catch (Exception) { } // A member this build lacks: the self-check reports it.
                if (called is not null) yield return called;
            }
            at += operand switch {
                OperandType.InlineNone => 0,
                OperandType.ShortInlineBrTarget or OperandType.ShortInlineI or OperandType.ShortInlineVar => 1,
                OperandType.InlineVar => 2,
                OperandType.InlineI8 or OperandType.InlineR => 8,
                OperandType.InlineSwitch => 4 + 4 * BitConverter.ToInt32(il, at),
                _ => 4,
            };
        }
    }

    /// <summary>Why a game constant or default argument the compiler copied into the mod (GameConstants.Baked) no
    /// longer matches the loaded game; null when it does.</summary>
    internal static string? BakedMismatch((string Kind, string Type, string Member, string Parameters, string Value, string Holder, Func<Type> Resolve) entry)
    {
        const BindingFlags all = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;
        Type type;
        try { type = entry.Resolve(); }
        catch (Exception error) when (error is TypeLoadException or MissingMemberException) { return "type not found"; }
        object? now;
        if (entry.Kind == "const") {
            var field = type.GetField(entry.Member, all);
            var decimalConstant = field?.GetCustomAttribute<System.Runtime.CompilerServices.DecimalConstantAttribute>();
            if (field is null || !field.IsLiteral && decimalConstant is null) return "constant not found";
            now = field.IsLiteral ? field.GetRawConstantValue() : decimalConstant!.Value;
        } else {
            int ordinal = int.Parse(entry.Kind["default:".Length..], System.Globalization.CultureInfo.InvariantCulture);
            var candidates = entry.Member == ".ctor" ? type.GetConstructors(all).Cast<MethodBase>() : type.GetMethods(all).Where(m => m.Name == entry.Member);
            var method = candidates.FirstOrDefault(m => string.Join(",", m.GetParameters().Select(p => ParameterTypeName(p.ParameterType))) == entry.Parameters);
            // The call itself then fails the check as a missing member; its default is not a second failure.
            if (method is null) return null;
            var parameter = method.GetParameters()[ordinal];
            if (!parameter.HasDefaultValue) return "the parameter has no default";
            now = parameter.RawDefaultValue;
        }
        string value = now switch {
            null => "null",
            string text => "\"" + text,
            _ => Convert.ToString(now, System.Globalization.CultureInfo.InvariantCulture) ?? "",
        };
        return value == entry.Value ? null : "the game now has " + value;
    }
    static string ParameterTypeName(Type type) =>
        type.IsByRef ? ParameterTypeName(type.GetElementType()!) :
        type.IsArray ? ParameterTypeName(type.GetElementType()!) + "[]" :
        type.IsGenericParameter ? type.Name :
        type.IsGenericType ? type.GetGenericTypeDefinition().FullName! : type.FullName ?? type.Name;

    internal sealed class Analysis
    {
        // A whole member name (a string that only starts one, like "<" + name + ">k__BackingField", is not).
        static readonly Regex MemberName = new(@"\A(?:[A-Za-z_][A-Za-z0-9_`]*|<[A-Za-z0-9_]+>[A-Za-z0-9_]+)\z", RegexOptions.CultureInvariant);

        readonly MetadataReader md;
        readonly Module module;
        // Methods of this assembly, by token.
        readonly Dictionary<int, (int Type, string Name, bool Abstract)> methods = new();
        readonly Dictionary<int, (string Name, int Cctor, int[] Methods, bool Generic, bool BeforeFieldInit)> types = new();
        readonly Dictionary<(string Type, string Name), List<int>> byName = new();
        readonly Dictionary<int, HashSet<int>> edges = new();
        // Dependencies: description, game flag, failure index (-1 when it resolved).
        readonly List<(string Name, bool Game, int Failure)> dependencies = new();
        readonly Dictionary<string, int> dependencyIndex = new(StringComparer.Ordinal);
        readonly Dictionary<int, HashSet<int>> uses = new();
        readonly List<Failure> failures = new();
        readonly Dictionary<GameFeature, int[]> entries = new();
        readonly HashSet<int> boundaries = new();
        readonly Dictionary<GameFeature, HashSet<int>> crossings = new();
        readonly List<string> unknown = new();

        internal IReadOnlyList<Failure> Failures => failures;
        internal int DependencyCount => dependencies.Count;
        internal int GameDependencyCount => dependencies.Count(d => d.Game);
        internal IReadOnlyList<string> UnknownEntries => unknown;

        internal Analysis(Assembly assembly)
        {
            module = assembly.ManifestModule;
            using var pe = new PEReader(new MemoryStream(File.ReadAllBytes(assembly.Location)));
            md = pe.GetMetadataReader();
            foreach (var handle in md.TypeDefinitions) Declare(handle);
            foreach (var handle in md.TypeDefinitions) LoadType(handle);
            foreach (var (token, method) in methods) Scan(pe, token, method.Type);
            Attributes();
            CheckBaked();
            foreach (var (feature, type, names) in Entries)
                foreach (string name in names) {
                    if (!byName.TryGetValue((type, name), out var found)) { unknown.Add(type + "::" + name); continue; }
                    entries[feature] = [.. entries.GetValueOrDefault(feature, []), .. found];
                    boundaries.UnionWith(found);
                }
            foreach (var (feature, type, names) in Calls)
                foreach (string name in names) {
                    if (!byName.TryGetValue((type, name), out var found)) { unknown.Add(type + "::" + name); continue; }
                    if (!crossings.TryGetValue(feature, out var cross)) crossings[feature] = cross = new();
                    cross.UnionWith(found);
                }
            foreach (var (type, names) in Optional)
                foreach (string name in names) {
                    if (!byName.TryGetValue((type, name), out var found)) { unknown.Add(type + "::" + name); continue; }
                    boundaries.UnionWith(found);
                }
        }

        void Declare(TypeDefinitionHandle handle)
        {
            var type = md.GetTypeDefinition(handle);
            int token = MetadataTokens.GetToken(handle);
            string name = TypeName(handle);
            int cctor = 0;
            var own = new List<int>();
            foreach (var methodHandle in type.GetMethods()) {
                var method = md.GetMethodDefinition(methodHandle);
                int methodToken = MetadataTokens.GetToken(methodHandle);
                string methodName = md.GetString(method.Name);
                if (methodName == ".cctor") cctor = methodToken;
                methods[methodToken] = (token, methodName, (method.Attributes & MethodAttributes.Abstract) != 0);
                own.Add(methodToken);
                if (!byName.TryGetValue((name, methodName), out var list)) byName[(name, methodName)] = list = new();
                list.Add(methodToken);
            }
            bool generic = type.GetGenericParameters().Count > 0;
            types[token] = (name, cctor, own.ToArray(), generic, (type.Attributes & TypeAttributes.BeforeFieldInit) != 0);
        }

        string TypeName(TypeDefinitionHandle handle)
        {
            var type = md.GetTypeDefinition(handle);
            string name = md.GetString(type.Name);
            var declaring = type.GetDeclaringType();
            if (!declaring.IsNil) return TypeName(declaring) + "+" + name;
            string space = md.GetString(type.Namespace);
            return space.Length == 0 ? name : space + "." + name;
        }

        // A type of this assembly that does not load (its base or an interface is gone) fails every method in it.
        void LoadType(TypeDefinitionHandle handle)
        {
            int token = MetadataTokens.GetToken(handle);
            if (types[token].Name == "<Module>") return;
            try { module.ResolveType(token); }
            catch (Exception error) {
                int failure = Fail("type " + types[token].Name, false, error);
                foreach (int method in types[token].Methods) Use(method, failure);
            }
        }

        int Fail(string member, bool game, Exception error)
        {
            string message = error is TargetInvocationException { InnerException: { } inner } ? inner.Message : error.Message;
            failures.Add(new(member, game, error.GetType().Name + ": " + message));
            return failures.Count - 1;
        }

        void Use(int method, int failure)
        {
            string key = "failure#" + failure;
            if (!dependencyIndex.TryGetValue(key, out int index)) {
                dependencies.Add((failures[failure].Member, failures[failure].Game, failure));
                dependencyIndex[key] = index = dependencies.Count - 1;
            }
            Uses(method).Add(index);
        }
        HashSet<int> Uses(int method) => uses.TryGetValue(method, out var set) ? set : uses[method] = new();
        void Edge(int from, int to) { if (!edges.TryGetValue(from, out var set)) edges[from] = set = new(); set.Add(to); }

        void Scan(PEReader pe, int token, int typeToken)
        {
            var definition = md.GetMethodDefinition(MetadataTokens.MethodDefinitionHandle(token & 0xFFFFFF));
            Type[]? typeContext = null, methodContext = null;
            bool contextLoaded = false;
            (Type[]?, Type[]?) Context()
            {
                if (contextLoaded) return (typeContext, methodContext);
                contextLoaded = true;
                try {
                    if (types[typeToken].Generic) typeContext = module.ResolveType(typeToken).GetGenericArguments();
                    if (definition.GetGenericParameters().Count > 0) methodContext = module.ResolveMethod(token)!.GetGenericArguments();
                } catch (Exception) { } // Its type load failure is already charged to this method.
                return (typeContext, methodContext);
            }
            var names = new Names(md);
            try { definition.DecodeSignature(names, null); } catch (BadImageFormatException) { }
            if (definition.RelativeVirtualAddress == 0) { ResolveTypeRefs(token, names); return; }
            var body = pe.GetMethodBody(definition.RelativeVirtualAddress);
            if (!body.LocalSignature.IsNil)
                try { md.GetStandaloneSignature(body.LocalSignature).DecodeLocalSignature(names, null); }
                catch (BadImageFormatException) { }
            ResolveTypeRefs(token, names);
            var il = body.GetILReader();
            var code = new List<Instruction>();
            var starts = new Dictionary<int, int>();
            while (il.RemainingBytes > 0) {
                int start = il.Offset;
                short op = il.ReadByte();
                if (op == 0xFE) op = unchecked((short)(0xFE00 | il.ReadByte()));
                int operand = 0, target = -1;
                int? literal = op >= OpCodes.Ldc_I4_M1.Value && op <= OpCodes.Ldc_I4_8.Value ? op - OpCodes.Ldc_I4_0.Value : null;
                string? text = null;
                switch (Operands[op]) {
                    case OperandType.InlineNone: break;
                    case OperandType.ShortInlineI: literal = op == OpCodes.Ldc_I4_S.Value ? (sbyte)il.ReadByte() : il.ReadByte(); break;
                    case OperandType.ShortInlineBrTarget: { int jump = (sbyte)il.ReadByte(); target = il.Offset + jump; break; }
                    case OperandType.ShortInlineVar: il.Offset += 1; break;
                    case OperandType.InlineVar: il.Offset += 2; break;
                    case OperandType.InlineI: literal = il.ReadInt32(); break;
                    case OperandType.InlineBrTarget: { int jump = il.ReadInt32(); target = il.Offset + jump; break; }
                    case OperandType.ShortInlineR: il.Offset += 4; break;
                    case OperandType.InlineI8: case OperandType.InlineR: il.Offset += 8; break;
                    case OperandType.InlineSwitch: { int targets = il.ReadInt32(); il.Offset += 4 * targets; break; }
                    case OperandType.InlineString:
                        text = md.GetUserString(MetadataTokens.UserStringHandle(il.ReadInt32() & 0xFFFFFF)); break;
                    default: operand = il.ReadInt32(); break;
                }
                starts[start] = code.Count;
                code.Add(new(op, operand, literal, text, target));
            }
            var results = new Dictionary<int, Type>();
            for (int at = 0; at < code.Count; at++) {
                var instruction = code[at];
                if (instruction.Operand != 0 && Operands[instruction.Op] != OperandType.InlineSig) Reference(token, instruction.Operand, Context);
                if (instruction.Text is { } name && MemberName.IsMatch(name)) {
                    LookUp(token, code, at, name, results, Context);
                    ThroughHelper(token, code, starts, at, name, Context);
                }
            }
        }

        readonly record struct Instruction(short Op, int Operand, int? Literal, string? Text, int Target);

        // A literal name handed to one of this assembly's methods whose parameter is a [GameMember]: the string is
        // followed along the evaluation stack (falling through, taking unconditional branches) to the call that
        // takes it, so the argument it becomes is known exactly; that member is then checked as the method reads it.
        void ThroughHelper(int method, List<Instruction> code, Dictionary<int, int> starts, int at, string name,
            Func<(Type[]?, Type[]?)> context)
        {
            int depth = 0;
            for (int next = at + 1, steps = 0; next < code.Count && steps < 256; steps++) {
                var instruction = code[next];
                var op = Codes[instruction.Op];
                if (op.FlowControl is FlowControl.Return or FlowControl.Throw) return;
                int pops, pushes;
                MethodBase? callee = null;
                bool instance = false;
                if (op.StackBehaviourPop == StackBehaviour.Varpop || op.StackBehaviourPush == StackBehaviour.Varpush) {
                    if (op != OpCodes.Call && op != OpCodes.Callvirt && op != OpCodes.Newobj) return;
                    try {
                        var (typeArgs, methodArgs) = context();
                        callee = module.ResolveMethod(instruction.Operand, typeArgs, methodArgs);
                    } catch (Exception) { return; } // A missing member is a dependency of its own.
                    if (callee is null) return;
                    instance = op != OpCodes.Newobj && !callee.IsStatic;
                    pops = callee.GetParameters().Length + (instance ? 1 : 0);
                    pushes = op == OpCodes.Newobj || callee is MethodInfo { ReturnType: var returns } && returns != typeof(void) ? 1 : 0;
                } else {
                    pops = Pops(op.StackBehaviourPop);
                    pushes = op.StackBehaviourPush switch { StackBehaviour.Push0 => 0, StackBehaviour.Push1_push1 => 2, _ => 1 };
                }
                if (pops > depth) {
                    if (callee is null || callee.Module != module) return;
                    int argument = pops - 1 - depth - (instance ? 1 : 0);
                    if (argument >= 0 && callee.GetParameters()[argument].GetCustomAttribute<GameMemberAttribute>() is { } member)
                        CheckMember(method, callee, member, name);
                    return;
                }
                depth += pushes - pops;
                if (op.FlowControl == FlowControl.Branch) {
                    if (op == OpCodes.Leave || op == OpCodes.Leave_S || !starts.TryGetValue(instruction.Target, out next)) return;
                }
                else next++;
            }
        }

        static int Pops(StackBehaviour behaviour) => behaviour switch {
            StackBehaviour.Pop0 => 0,
            StackBehaviour.Pop1 or StackBehaviour.Popi or StackBehaviour.Popref => 1,
            StackBehaviour.Popi_popi_popi or StackBehaviour.Popref_popi_popi or StackBehaviour.Popref_popi_popi8 or
                StackBehaviour.Popref_popi_popr4 or StackBehaviour.Popref_popi_popr8 or StackBehaviour.Popref_popi_popref or
                StackBehaviour.Popref_popi_pop1 => 3,
            _ => 2,
        };

        void CheckMember(int method, MethodBase helper, GameMemberAttribute member, string name)
        {
            var parameters = helper.GetParameters();
            Type? on = member.Type ?? parameters.FirstOrDefault(parameter => parameter.Name == member.On)?.ParameterType;
            Type? expected = null;
            if (member.As is { } generic && helper is MethodInfo { IsGenericMethod: true } info) {
                int position = Array.FindIndex(info.GetGenericMethodDefinition().GetGenericArguments(), argument => argument.Name == generic);
                if (position >= 0) expected = info.GetGenericArguments()[position];
            }
            if (on is null) { unknown.Add($"[GameMember] on {helper.DeclaringType?.Name}.{helper.Name} names no type"); return; }
            // Generic code handing the name on: it is checked where a literal enters.
            if (on.ContainsGenericParameters || expected?.ContainsGenericParameters == true) return;
            string kind = member.Kind.ToString().ToLowerInvariant();
            string description = $"{on.FullName}::{name} ({kind}{(expected is null ? "" : " read as " + expected.Name)}, " +
                $"by name through {helper.DeclaringType?.Name}.{helper.Name})";
            if (!dependencyIndex.TryGetValue(description, out int dependency)) {
                Exception? error = null;
                try {
                    Type? found = member.Kind switch {
                        MemberTypes.Property => HarmonyLib.AccessTools.Property(on, name)?.PropertyType,
                        MemberTypes.Field => HarmonyLib.AccessTools.Field(on, name)?.FieldType,
                        _ => throw new NotSupportedException($"[GameMember] kind {member.Kind}"),
                    };
                    if (found is null) error = new MissingMemberException(on.FullName, name);
                    else if (expected is not null && !expected.IsAssignableFrom(found))
                        error = new InvalidCastException($"{name} is {found.FullName}, read as {expected.FullName}");
                } catch (Exception lookup) { error = lookup; }
                bool game = on.Assembly.GetName().Name == "sts2";
                dependencies.Add((description, game, error is null ? -1 : Fail(description, game, error)));
                dependencyIndex[description] = dependency = dependencies.Count - 1;
            }
            Uses(method).Add(dependency);
        }

        // A member looked up by a literal name: typeof(T) (or the Type an earlier lookup returned, AccessTools.Inner)
        // and the name, then the arguments a lookup API takes (null, flags, a literal Type[]), then the API. A lookup on
        // this assembly's own type is a call edge (Harmony patch methods); an AccessTools or Type lookup on any other
        // type runs here exactly as the code will run it, so a missing member, a wrong kind or signature, or an
        // ambiguous name fails the self-check as it would fail the game; any other use only needs the name to exist.
        void LookUp(int method, List<Instruction> code, int at, string name, Dictionary<int, Type> results, Func<(Type[]?, Type[]?)> context)
        {
            Type? type = null;
            if (at >= 2 && code[at - 2].Op == OpCodes.Ldtoken.Value && (code[at - 2].Operand >> 24) is 0x01 or 0x02 or 0x1B &&
                code[at - 1].Op == OpCodes.Call.Value && IsGetTypeFromHandle(code[at - 1].Operand)) {
                int typeToken = code[at - 2].Operand;
                if ((typeToken >> 24) == 0x02) { ByName(method, typeToken, name); return; }
                try {
                    var (typeArgs, methodArgs) = context();
                    type = module.ResolveType(typeToken, typeArgs, methodArgs);
                } catch (Exception) { return; } // The type itself is a dependency of its own.
                if (type.Assembly == typeof(GameDependencies).Assembly) return;
            }
            else if (at >= 1) results.TryGetValue(at - 1, out type);
            var arguments = new List<object?>();
            if (type is not null) arguments.Add(type);
            arguments.Add(name);
            int next = at + 1;
            for (; next < code.Count; next++) {
                var instruction = code[next];
                if (instruction.Op == OpCodes.Ldnull.Value) arguments.Add(null);
                else if (instruction.Literal is { } count && next + 1 < code.Count && code[next + 1].Op == OpCodes.Newarr.Value &&
                    Describe(code[next + 1].Operand, new Names(md)) == "System.Type") {
                    var array = new Type?[count];
                    next += 2;
                    // dup, ldc index, ldtoken T, call GetTypeFromHandle, stelem.ref per element.
                    for (; next + 4 < code.Count && code[next].Op == OpCodes.Dup.Value; next += 5) {
                        if (code[next + 1].Literal is not { } index || index < 0 || index >= count ||
                            code[next + 2].Op != OpCodes.Ldtoken.Value) return;
                        try {
                            var (typeArgs, methodArgs) = context();
                            array[index] = module.ResolveType(code[next + 2].Operand, typeArgs, methodArgs);
                        } catch (Exception) { return; }
                    }
                    next--;
                    if (array.Any(element => element is null)) return;
                    arguments.Add(array.Cast<Type>().ToArray());
                }
                else if (instruction.Literal is { } flags) arguments.Add(flags);
                else if (instruction.Op == OpCodes.Ldsfld.Value &&
                    Describe(instruction.Operand, new Names(md)).StartsWith("System.Type::EmptyTypes", StringComparison.Ordinal))
                    arguments.Add(Type.EmptyTypes);
                else break;
            }
            MethodBase? api = null;
            if (next < code.Count && (code[next].Op == OpCodes.Call.Value || code[next].Op == OpCodes.Callvirt.Value) &&
                (code[next].Operand >> 24) is 0x06 or 0x0A or 0x2B)
                try {
                    var (typeArgs, methodArgs) = context();
                    api = module.ResolveMethod(code[next].Operand, typeArgs, methodArgs);
                } catch (Exception) { } // A missing API is a dependency of its own.
            if (api?.IsDefined(typeof(GameNameMatchOnlyAttribute), false) == true) return;
            bool accessTools = api is MethodInfo { IsStatic: true } && api.DeclaringType?.FullName == "HarmonyLib.AccessTools";
            bool reflection = api is MethodInfo { IsStatic: false } && api.DeclaringType == typeof(Type) && type is not null;
            var parameters = api?.GetParameters() ?? [];
            if ((!accessTools && !reflection) || arguments.Count - (reflection ? 1 : 0) != parameters.Length) {
                if (type is not null) NameExists(method, type, name);
                return;
            }
            object? target = null;
            if (reflection) { target = arguments[0]; arguments.RemoveAt(0); }
            for (int index = 0; index < parameters.Length; index++)
                if (arguments[index] is int value && parameters[index].ParameterType.IsEnum)
                    arguments[index] = Enum.ToObject(parameters[index].ParameterType, value);
            string owner = type?.FullName ?? string.Join(",", api!.IsGenericMethod ? api.GetGenericArguments().Select(t => t.FullName) : []);
            string description = $"{owner}::{name} ({api!.DeclaringType!.Name}.{api.Name}({string.Join(", ", parameters.Select(p => p.ParameterType.Name))}))";
            if (!dependencyIndex.TryGetValue(description, out int dependency)) {
                int failure = -1;
                bool game = type?.Assembly.GetName().Name == "sts2" ||
                    api.IsGenericMethod && api.GetGenericArguments().Any(t => t.Assembly.GetName().Name == "sts2");
                try {
                    var result = api.Invoke(target, arguments.ToArray());
                    if (result is null) failure = Fail(description, game, new MissingMemberException(owner, name));
                    else if (result is Type found) lookedUp[description] = found;
                } catch (Exception error) { failure = Fail(description, game, error); }
                dependencies.Add((description, game, failure));
                dependencyIndex[description] = dependency = dependencies.Count - 1;
            }
            if (lookedUp.TryGetValue(description, out var resultType)) results[next] = resultType;
            Uses(method).Add(dependency);
        }
        readonly Dictionary<string, Type> lookedUp = new(StringComparer.Ordinal);

        // A game attribute's constructor runs when the game or Harmony reads the attributes (the mod loader reads
        // ReleaseBootstrap's): charged to the method it decorates, or to every method of the type it decorates.
        void Attributes()
        {
            void Charge(CustomAttributeHandleCollection attributes, IEnumerable<int> holders)
            {
                foreach (var handle in attributes) {
                    var constructor = md.GetCustomAttribute(handle).Constructor;
                    if (constructor.Kind != HandleKind.MemberReference) continue;
                    foreach (int holder in holders) Dependency(holder, MetadataTokens.GetToken(constructor), () => (null, null));
                }
            }
            foreach (var handle in md.TypeDefinitions) {
                var type = md.GetTypeDefinition(handle);
                Charge(type.GetCustomAttributes(), types[MetadataTokens.GetToken(handle)].Methods);
                foreach (var method in type.GetMethods())
                    Charge(md.GetMethodDefinition(method).GetCustomAttributes(), [MetadataTokens.GetToken(method)]);
            }
        }

        // Game constants and default arguments the compiler copied into this assembly (GameConstants, generated at
        // build time), compared with the loaded game and charged to the methods that hold them.
        void CheckBaked()
        {
            foreach (var entry in GameConstants.Baked) {
                string description = entry.Kind == "const"
                    ? $"{entry.Type}.{entry.Member} = {entry.Value} (compiled in)"
                    : $"{entry.Type}::{entry.Member}({entry.Parameters}) parameter {entry.Kind["default:".Length..]} default = {entry.Value} (compiled in)";
                if (!dependencyIndex.TryGetValue(description, out int dependency)) {
                    string? error = BakedMismatch(entry);
                    int failure = error is null ? -1 : Fail(description, true, new MissingMemberException(error));
                    dependencies.Add((description, true, failure));
                    dependencyIndex[description] = dependency = dependencies.Count - 1;
                }
                int split = entry.Holder.LastIndexOf("::", StringComparison.Ordinal);
                if (byName.TryGetValue((entry.Holder[..split], entry.Holder[(split + 2)..]), out var holders))
                    foreach (int holder in holders) Uses(holder).Add(dependency);
                else unknown.Add("compiled-in constant holder " + entry.Holder);
            }
        }

        bool IsGetTypeFromHandle(int token) =>
            (token >> 24) == 0x0A &&
            md.GetString(md.GetMemberReference(MetadataTokens.MemberReferenceHandle(token & 0xFFFFFF)).Name) == "GetTypeFromHandle";

        void ResolveTypeRefs(int method, Names names)
        {
            foreach (var handle in names.Refs) {
                int token = MetadataTokens.GetToken(handle);
                Dependency(method, token, () => (null, null));
            }
            names.Refs.Clear();
        }

        void Reference(int method, int token, Func<(Type[]?, Type[]?)> context)
        {
            switch (token >> 24) {
                case 0x06: Call(method, token); break;
                case 0x04: {
                    var field = md.GetFieldDefinition(MetadataTokens.FieldDefinitionHandle(token & 0xFFFFFF));
                    int type = MetadataTokens.GetToken(field.GetDeclaringType());
                    if (types[type].Cctor != 0) Edge(method, types[type].Cctor);
                    // The field's declared type loads with it.
                    var names = new Names(md);
                    try { field.DecodeSignature(names, null); } catch (BadImageFormatException) { }
                    ResolveTypeRefs(method, names);
                    break;
                }
                case 0x02: OwnType(method, token); break;
                case 0x0A: {
                    var reference = md.GetMemberReference(MetadataTokens.MemberReferenceHandle(token & 0xFFFFFF));
                    if (reference.Parent.Kind == HandleKind.TypeDefinition) {
                        ByName(method, MetadataTokens.GetToken(reference.Parent), md.GetString(reference.Name));
                        return;
                    }
                    if (reference.Parent.Kind == HandleKind.TypeSpecification && OwnGeneric((TypeSpecificationHandle)reference.Parent) is int own)
                        ByName(method, own, md.GetString(reference.Name));
                    Dependency(method, token, context);
                    break;
                }
                case 0x2B: {
                    var spec = md.GetMethodSpecification(MetadataTokens.MethodSpecificationHandle(token & 0xFFFFFF));
                    var names = new Names(md);
                    try { spec.DecodeSignature(names, null); } catch (BadImageFormatException) { }
                    foreach (int own in names.Defs) OwnType(method, own);
                    if (spec.Method.Kind == HandleKind.MethodDefinition) {
                        Call(method, MetadataTokens.GetToken(spec.Method));
                        if (names.Refs.Count == 0) return;
                    }
                    else Reference(method, MetadataTokens.GetToken(spec.Method), context);
                    Dependency(method, token, context);
                    break;
                }
                case 0x01: Dependency(method, token, context); break;
                case 0x1B: {
                    var names = new Names(md);
                    try { md.GetTypeSpecification(MetadataTokens.TypeSpecificationHandle(token & 0xFFFFFF)).DecodeSignature(names, null); }
                    catch (BadImageFormatException) { }
                    foreach (int own in names.Defs) OwnType(method, own);
                    if (names.Refs.Count != 0) Dependency(method, token, context);
                    break;
                }
            }
        }

        int? OwnGeneric(TypeSpecificationHandle handle)
        {
            var reader = md.GetBlobReader(md.GetTypeSpecification(handle).Signature);
            if (reader.ReadSignatureTypeCode() != SignatureTypeCode.GenericTypeInstance) return null;
            reader.ReadSignatureTypeCode();
            var generic = reader.ReadTypeHandle();
            return generic.Kind == HandleKind.TypeDefinition ? MetadataTokens.GetToken(generic) : null;
        }

        void Call(int method, int target)
        {
            Edge(method, target);
            var callee = methods[target];
            var type = types[callee.Type];
            // Constructing one of this assembly's types runs what the runtime calls on it (OwnType: its overrides,
            // an iterator's MoveNext) and its static constructor; so does any static call into a type whose static
            // constructor is not beforefieldinit.
            if (callee.Name == ".ctor") OwnType(method, callee.Type);
            if (type.Cctor != 0 && (callee.Name == ".ctor" || !type.BeforeFieldInit)) Edge(method, type.Cctor);
            // An interface or abstract method of this assembly runs one of its implementations here.
            if (callee.Abstract)
                foreach (var (other, info) in methods)
                    if (info.Name == callee.Name && !info.Abstract) Edge(method, other);
        }

        // Making or naming one of this assembly's types runs what the runtime calls on it: its overrides and
        // interface methods (state machines' MoveNext, iterators, Godot callbacks).
        void OwnType(int method, int type)
        {
            foreach (int member in types[type].Methods) {
                var definition = md.GetMethodDefinition(MetadataTokens.MethodDefinitionHandle(member & 0xFFFFFF));
                if ((definition.Attributes & MethodAttributes.Virtual) != 0 && !methods[member].Abstract) Edge(method, member);
            }
        }

        void ByName(int method, int type, string name)
        {
            foreach (int target in types[type].Methods)
                if (methods[target].Name == name) Call(method, target);
        }

        void NameExists(int method, Type type, string name)
        {
            string description = (type.FullName ?? type.Name) + "::" + name + " (by name)";
            if (!dependencyIndex.TryGetValue(description, out int index)) {
                bool found = false;
                for (var current = type; current is not null && !found; current = current.BaseType)
                    found = current.GetMember(name, MemberTypes.All, BindingFlags.Public | BindingFlags.NonPublic |
                        BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly).Length > 0;
                found = found || type.GetInterfaces().Any(i => i.GetMember(name).Length > 0);
                bool game = type.Assembly.GetName().Name == "sts2";
                int failure = found ? -1 : Fail(description, game, new MissingMemberException(type.FullName, name));
                dependencies.Add((description, game, failure));
                dependencyIndex[description] = index = dependencies.Count - 1;
            }
            Uses(method).Add(index);
        }

        void Dependency(int method, int token, Func<(Type[]?, Type[]?)> context)
        {
            string key = "token#" + token;
            bool generic = (types[methods[method].Type].Generic ||
                md.GetMethodDefinition(MetadataTokens.MethodDefinitionHandle(method & 0xFFFFFF)).GetGenericParameters().Count > 0) &&
                (token >> 24) is 0x0A or 0x1B or 0x2B;
            if (generic) key += "@" + method;
            if (!dependencyIndex.TryGetValue(key, out int index)) {
                var names = new Names(md);
                string description = Describe(token, names);
                int failure = -1;
                try {
                    var (typeArgs, methodArgs) = generic ? context() : (null, null);
                    if ((token >> 24) is 0x01 or 0x1B) module.ResolveType(token, typeArgs, methodArgs);
                    else module.ResolveMember(token, typeArgs, methodArgs);
                } catch (Exception error) { failure = Fail(description, names.Game, error); }
                dependencies.Add((description, names.Game, failure));
                dependencyIndex[key] = index = dependencies.Count - 1;
            }
            Uses(method).Add(index);
        }

        string Describe(int token, Names names)
        {
            try {
                switch (token >> 24) {
                    case 0x01: return names.GetTypeFromReference(md, MetadataTokens.TypeReferenceHandle(token & 0xFFFFFF), 0);
                    case 0x1B: return md.GetTypeSpecification(MetadataTokens.TypeSpecificationHandle(token & 0xFFFFFF)).DecodeSignature(names, null);
                    case 0x2B: {
                        var spec = md.GetMethodSpecification(MetadataTokens.MethodSpecificationHandle(token & 0xFFFFFF));
                        return Describe(MetadataTokens.GetToken(spec.Method), names) +
                            "<" + string.Join(", ", spec.DecodeSignature(names, null)) + ">";
                    }
                    case 0x06: {
                        var method = md.GetMethodDefinition(MetadataTokens.MethodDefinitionHandle(token & 0xFFFFFF));
                        return types[MetadataTokens.GetToken(method.GetDeclaringType())].Name + "::" + md.GetString(method.Name);
                    }
                    case 0x0A: {
                        var reference = md.GetMemberReference(MetadataTokens.MemberReferenceHandle(token & 0xFFFFFF));
                        string parent = reference.Parent.Kind switch {
                            HandleKind.TypeReference => names.GetTypeFromReference(md, (TypeReferenceHandle)reference.Parent, 0),
                            HandleKind.TypeSpecification => md.GetTypeSpecification((TypeSpecificationHandle)reference.Parent).DecodeSignature(names, null),
                            HandleKind.TypeDefinition => types[MetadataTokens.GetToken(reference.Parent)].Name,
                            _ => "?"
                        };
                        string name = md.GetString(reference.Name);
                        if (reference.GetKind() == MemberReferenceKind.Field)
                            return parent + "::" + name + " : " + reference.DecodeFieldSignature(names, null);
                        var signature = reference.DecodeMethodSignature(names, null);
                        return parent + "::" + name + "(" + string.Join(", ", signature.ParameterTypes) + ") : " + signature.ReturnType;
                    }
                }
            } catch (BadImageFormatException) { }
            return "token 0x" + token.ToString("X8");
        }

        // Breadth-first from the feature's entries; another feature's entry or an optional part is a boundary,
        // except the entries the feature calls itself (Calls). Returns each reached method's predecessor so a
        // failure can be shown with its call path.
        Dictionary<int, int> Reach(IEnumerable<int> from, HashSet<int>? cross = null)
        {
            var start = from.ToHashSet();
            var parent = start.ToDictionary(method => method, _ => 0);
            var queue = new Queue<int>(start);
            while (queue.TryDequeue(out int method)) {
                if (!edges.TryGetValue(method, out var next)) continue;
                foreach (int target in next) {
                    if (parent.ContainsKey(target) ||
                        boundaries.Contains(target) && !start.Contains(target) && cross?.Contains(target) != true) continue;
                    parent[target] = method;
                    queue.Enqueue(target);
                }
            }
            return parent;
        }

        string MethodName(int token) => types[methods[token].Type].Name + "::" + methods[token].Name;

        IReadOnlyList<string> Failed(Dictionary<int, int> reached)
        {
            var result = new SortedDictionary<string, string>(StringComparer.Ordinal);
            foreach (var (method, _) in reached) {
                if (!uses.TryGetValue(method, out var used)) continue;
                foreach (int index in used) {
                    int failure = dependencies[index].Failure;
                    if (failure < 0 || result.ContainsKey(failures[failure].Member)) continue;
                    var path = new List<string>();
                    for (int at = method; at != 0 && path.Count < 12; at = reached[at]) path.Add(MethodName(at));
                    path.Reverse();
                    result[failures[failure].Member] = failures[failure].Member + " [" + failures[failure].Error +
                        "] via " + string.Join(" -> ", path);
                }
            }
            return result.Values.ToArray();
        }

        internal IReadOnlyList<string> FeatureFailures(GameFeature feature) =>
            entries.TryGetValue(feature, out var from) ? Failed(Reach(from, crossings.GetValueOrDefault(feature))) : [];

        // Every patch method is checked before it is applied (GamePatcher), many of them more than once.
        readonly System.Collections.Concurrent.ConcurrentDictionary<int, IReadOnlyList<string>> methodFailures = new();
        internal IReadOnlyList<string> MethodFailures(int token) =>
            methods.ContainsKey(token) ? methodFailures.GetOrAdd(token, method => Failed(Reach([method]))) : [];

        internal IReadOnlyList<string> FeatureGameMembers(GameFeature feature)
        {
            if (!entries.TryGetValue(feature, out var from)) return [];
            var result = new SortedSet<string>(StringComparer.Ordinal);
            foreach (var (method, _) in Reach(from, crossings.GetValueOrDefault(feature)))
                if (uses.TryGetValue(method, out var used))
                    foreach (int index in used)
                        if (dependencies[index].Game) result.Add(dependencies[index].Name);
            return result.ToArray();
        }
    }

    /// <summary>Signature names; records the TypeRefs a signature names, this assembly's TypeDefs, and whether
    /// any TypeRef belongs to the game assembly.</summary>
    internal sealed class Names(MetadataReader md) : ISignatureTypeProvider<string, object?>
    {
        public bool Game;
        public readonly List<TypeReferenceHandle> Refs = new();
        public readonly List<int> Defs = new();
        public string GetPrimitiveType(PrimitiveTypeCode typeCode) => typeCode.ToString();
        public string GetTypeFromDefinition(MetadataReader reader, TypeDefinitionHandle handle, byte rawTypeKind)
        {
            Defs.Add(MetadataTokens.GetToken(handle));
            var type = md.GetTypeDefinition(handle);
            return md.GetString(type.Name);
        }
        public string GetTypeFromReference(MetadataReader reader, TypeReferenceHandle handle, byte rawTypeKind)
        {
            Refs.Add(handle);
            var type = md.GetTypeReference(handle);
            string name = md.GetString(type.Name), space = md.GetString(type.Namespace);
            switch (type.ResolutionScope.Kind) {
                case HandleKind.TypeReference:
                    return GetTypeFromReference(reader, (TypeReferenceHandle)type.ResolutionScope, 0) + "+" + name;
                case HandleKind.AssemblyReference:
                    if (md.GetString(md.GetAssemblyReference((AssemblyReferenceHandle)type.ResolutionScope).Name) == "sts2") Game = true;
                    break;
            }
            return space.Length == 0 ? name : space + "." + name;
        }
        public string GetTypeFromSpecification(MetadataReader reader, object? context, TypeSpecificationHandle handle, byte rawTypeKind) =>
            md.GetTypeSpecification(handle).DecodeSignature(this, context);
        public string GetSZArrayType(string elementType) => elementType + "[]";
        public string GetArrayType(string elementType, ArrayShape shape) => elementType + "[" + new string(',', shape.Rank - 1) + "]";
        public string GetByReferenceType(string elementType) => elementType + "&";
        public string GetPointerType(string elementType) => elementType + "*";
        public string GetGenericInstantiation(string genericType, System.Collections.Immutable.ImmutableArray<string> typeArguments) =>
            genericType + "<" + string.Join(", ", typeArguments) + ">";
        public string GetGenericTypeParameter(object? genericContext, int index) => "!" + index;
        public string GetGenericMethodParameter(object? genericContext, int index) => "!!" + index;
        public string GetFunctionPointerType(MethodSignature<string> signature) => "method " + signature.ReturnType;
        public string GetModifiedType(string modifier, string unmodifiedType, bool isRequired) => unmodifiedType;
        public string GetPinnedType(string elementType) => elementType;
    }
}
