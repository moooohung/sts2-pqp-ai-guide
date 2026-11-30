namespace HumanPlayRecorder;

/// <summary>
/// The game constants and default arguments the compiler copied into the mod, for the start-up self-check
/// (GameDependencies). The GameConstants source generator (sts2_mods/HumanPlayRecorder.GameConstants) lists them
/// while the mod compiles, as the body of Add. A compilation without that generator, such as the live vocabulary
/// census, still compiles this declaration; Add then has no body and the list is empty, which
/// `GameDependencyCheck --gate` refuses for a built mod.
/// </summary>
static partial class GameConstants
{
    // Kind (const, or default:<parameter ordinal>), game type, member, parameter types, value compiled in, holder,
    // and the game type itself, compiled in as typeof.
    internal static readonly (string Kind, string Type, string Member, string Parameters, string Value, string Holder, Func<Type> Resolve)[] Baked = Rows();

    static (string Kind, string Type, string Member, string Parameters, string Value, string Holder, Func<Type> Resolve)[] Rows()
    {
        var rows = new List<(string Kind, string Type, string Member, string Parameters, string Value, string Holder, Func<Type> Resolve)>();
        Add(rows);
        return rows.ToArray();
    }

    static partial void Add(List<(string Kind, string Type, string Member, string Parameters, string Value, string Holder, Func<Type> Resolve)> rows);
}
