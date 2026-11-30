using MegaCrit.Sts2.Core.TestSupport;

namespace HumanPlayRecorder;

/// <summary>Every SceneTree.ProcessFrame handler of the mod goes through here, so turning a feature off can be
/// checked to leave none (GameDependencyCheck --rollback). Harnesses (TestMode) run no Godot engine: their handlers
/// are recorded but never subscribed, and they drive the frames themselves.</summary>
internal static class ModFrame
{
    static readonly List<(Action Handler, Godot.SceneTree? Tree)> handlers = new();
    internal static IEnumerable<Action> Handlers => handlers.Select(entry => entry.Handler);

    internal static void Add(Action handler, [System.Runtime.CompilerServices.CallerArgumentExpression(nameof(handler))] string name = "")
    {
        var tree = TestMode.IsOn ? null : Godot.Engine.GetMainLoop() as Godot.SceneTree;
        if (!TestMode.IsOn && tree is null) Godot.GD.Print($"[HumanPlayRecorder] frame hook unavailable: no SceneTree for {name}");
        if (tree is not null) tree.ProcessFrame += handler;
        handlers.Add((handler, tree));
    }

    internal static void Remove(Action handler)
    {
        int index = handlers.FindIndex(entry => entry.Handler == handler);
        if (index < 0) return;
        if (handlers[index].Tree is { } tree) tree.ProcessFrame -= handler;
        handlers.RemoveAt(index);
    }
}
