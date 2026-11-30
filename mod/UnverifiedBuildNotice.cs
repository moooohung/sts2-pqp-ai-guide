using System.Runtime.CompilerServices;
using Godot;
using HumanPlayRecorder.Settings;

namespace HumanPlayRecorder;

// The main-menu notice that the running game build is not the one game-build.json was verified against. It is
// shown once per build (the builds already shown are listed in MarkerPath); the mod keeps running either way.
// This path deliberately uses only the loader, BCL and Godot: even localization must not touch RecorderMod,
// LocManager, TestMode or any game-state static fields, so it works whatever the self-check switched off.
internal static class UnverifiedBuildNotice
{
    static int scheduled;
    static int failureLogged;
    static bool shown;
    static string build = "";
    internal static string MarkerPath = Path.Combine(Edition.DataDirectory, "unverified-builds-noticed.txt");

    /// <summary>Shows the notice on the next main menu unless this build's notice was shown before. A build whose
    /// DLL cannot be read is noticed as "unidentified".</summary>
    internal static void Schedule(string? gameHash)
    {
        build = gameHash ?? "unidentified";
        if (Noticed(build) || Interlocked.Exchange(ref scheduled, 1) != 0) return;
        Safe(() => Defer(Attach));
    }

    static bool Noticed(string key)
    {
        try { return File.Exists(MarkerPath) && File.ReadAllLines(MarkerPath).Contains(key, StringComparer.Ordinal); }
        catch (Exception) { return false; } // Unreadable: show it again rather than never.
    }

    static void Remember(string key) => Safe(() => {
        Directory.CreateDirectory(Path.GetDirectoryName(MarkerPath)!);
        File.AppendAllLines(MarkerPath, [key]);
    });

    [MethodImpl(MethodImplOptions.NoInlining)]
    static void Defer(Action action) => Callable.From(() => Safe(action)).CallDeferred();

    static void Safe(Action action)
    {
        try { action(); }
        catch (Exception e)
        {
            if (Interlocked.Exchange(ref failureLogged, 1) != 0) return;
            try { Console.Error.WriteLine("[HumanPlayRecorder] unverified-build notice failed: " + e); }
            catch (Exception) { } // A broken diagnostic stream must not escape into the game.
        }
    }

    static void Attach()
    {
        Safe(() =>
        {
            if (Engine.GetMainLoop() is not SceneTree tree) return;
            tree.NodeAdded += Watch;
            Visit(tree.Root);

            void Visit(Node node)
            {
                Watch(node);
                foreach (var child in node.GetChildren()) Visit(child);
            }
            void Watch(Node node)
            {
                Safe(() =>
                {
                    // Observe an existing Godot node, never resolve/instantiate the game's type.
                    if (node.GetType().FullName != "MegaCrit.Sts2.Core.Nodes.Screens.MainMenu.NMainMenu") return;
                    if (node.IsNodeReady()) Defer(() => Show(node));
                    else node.Ready += () => Safe(() => Defer(() => Show(node)));
                });
            }
            void Show(Node menu)
            {
                Safe(() =>
                {
                    if (shown || !GodotObject.IsInstanceValid(menu) || !menu.IsInsideTree()) return;
                    AddPanel(menu);
                    shown = true;
                    tree.NodeAdded -= Watch;
                    Remember(build);
                    Console.WriteLine("[HumanPlayRecorder] unverified-build notice shown on main menu.");
                });
            }
        });
    }

    static void AddPanel(Node menu)
    {
        // LocManager sets TranslationServer's locale to the game's chosen culture.
        string language = TranslationServer.GetLocale().Replace('_', '-').ToLowerInvariant() switch
        {
            "en" => "eng", "ko" => "kor", "ja" => "jpn",
            "zh-hans" => "zhs", "zh-hant" => "zht", "de" => "deu",
            "es-419" => "esp", "es-es" => "spa", "fr" => "fra",
            "id" => "ind", "it" => "ita", "pl" => "pol", "pt-br" => "ptb",
            "ru" => "rus", "th" => "tha", "tr" => "tur", _ => "eng"
        };
        string Text(string key) => UiStrings.Get(key, language);
        var layer = new CanvasLayer { Name = "HumanPlayRecorderUnverifiedBuild", Layer = 101 };
        float width = Math.Min(680, menu.GetViewport().GetVisibleRect().Size.X - 48);
        var panel = new PanelContainer
        {
            Position = new Vector2(24, 24), CustomMinimumSize = new Vector2(width, 0)
        };
        panel.AddThemeStyleboxOverride("panel", new StyleBoxFlat
        {
            BgColor = new Color(0.07f, 0.09f, 0.13f, 0.98f),
            BorderColor = new Color(0.8f, 0.6f, 0.2f),
            BorderWidthLeft = 2, BorderWidthRight = 2, BorderWidthTop = 2, BorderWidthBottom = 2,
            ContentMarginLeft = 20, ContentMarginRight = 20, ContentMarginTop = 16, ContentMarginBottom = 16
        });
        var column = new VBoxContainer();
        column.AddThemeConstantOverride("separation", 12);
        var font = new SystemFont { FontNames = ["Noto Sans", "Malgun Gothic", "sans-serif"] };
        Label Label(string text, int size)
        {
            var label = new Label
            {
                Text = text, CustomMinimumSize = new Vector2(width - 44, 0),
                AutowrapMode = TextServer.AutowrapMode.WordSmart,
                MouseFilter = Control.MouseFilterEnum.Ignore
            };
            label.AddThemeFontOverride("font", font);
            label.AddThemeFontSizeOverride("font_size", size);
            label.AddThemeColorOverride("font_color", Colors.White);
            return label;
        }
        column.AddChild(Label(Text("unverified_build_title"), 22));
        column.AddChild(Label(Text("unverified_build_body").Replace("{verified_version}", GameBuild.Version), 18));
        var dismiss = new Button
        {
            Text = Text("unverified_build_dismiss"), CustomMinimumSize = new Vector2(100, 44)
        };
        dismiss.AddThemeFontOverride("font", font);
        dismiss.Pressed += () => Safe(() => layer.QueueFree());
        column.AddChild(dismiss);
        panel.AddChild(column);
        layer.AddChild(panel);
        menu.AddChild(layer);
    }
}
