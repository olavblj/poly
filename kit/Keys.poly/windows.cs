// poly-keys for WinUI 3 (Windows): one keyboard router, the same rules as on macOS and Linux.
//
// Elements register the keys they answer while they are loaded and visible; each press goes to
// ONE command: the most specific scope (Overlay > Card > Page > Section), then the latest
// registered; not while typing in a text box (unless InFields), not arrows while a list/slider has
// focus, not Enter/Space on a focused button, only Overlay commands while Suspended says so.
//
//     PolyKeyRouter.Register(list, PolyKeyScope.Section, new[] {
//         new PolyKeyCommand("list.down", "down", "Next note", _ => store.Move(1)) { Group = "Move" },
//         new PolyKeyCommand("list.pin", "p", "Pin", _ => store.TogglePin()) { When = () => store.Selected != null },
//     });
//     window.Content = PolyKeyRouter.WithShortcuts(page);   // the `?` list over the page
//     PolyKeyRouter.Attach(window);                         // route this window's keys
//
// Keys are written as on every platform ("down", "shift+right", "cmd+return", "esc", "1-9", "?");
// `cmd` is the primary modifier: Ctrl here. POLY_KEYS="down ?" plays keys through the router
// (after poly-verify's ready in a snapshot, else after POLY_KEYS_AFTER seconds, default 1.5).

using System;
using System.Collections.Generic;
using System.Linq;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.System;
using Windows.UI.Core;

namespace Poly;

public enum PolyKeyScope { Section, Page, Card, Overlay }

/// Theme resources that may be missing in a given WinUI version: null instead of a crash.
public static class PolyResources
{
    public static T? Get<T>(string key) where T : class =>
        Application.Current?.Resources is { } r && r.TryGetValue(key, out var v) ? v as T : null;

    /// A Border whose brushes are XAML ThemeResources, so it follows the light/dark theme of the
    /// window it is in (brushes fetched in code keep the app's theme).
    public static Border Surface() => (Border)Microsoft.UI.Xaml.Markup.XamlReader.Load(
        "<Border xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' CornerRadius='12' BorderThickness='1' " +
        "Background='{ThemeResource SolidBackgroundFillColorBaseBrush}' BorderBrush='{ThemeResource CardStrokeColorDefaultBrush}'/>");

    /// A Grid with the page background as a ThemeResource: a root that is never transparent.
    public static Grid Page() => (Grid)Microsoft.UI.Xaml.Markup.XamlReader.Load(
        "<Grid xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' Background='{ThemeResource ApplicationPageBackgroundThemeBrush}'/>");
}

/// One key press, from any source, in platform-neutral form.
public sealed record PolyKeyPress(string Key, bool Shift = false, bool Cmd = false, bool Alt = false, bool IsRepeat = false)
{
    public bool IsArrow => Key is "left" or "right" or "up" or "down";

    /// A press as POLY_KEYS writes it.
    public static PolyKeyPress? FromToken(string token)
    {
        var spec = PolyKeySpec.Parse(token);
        if (spec.Key.Length == 0 || spec.Key == "1-9") { return null; }
        var key = spec.Shift && spec.Key.Length == 1 ? spec.Key.ToUpperInvariant() : spec.Key;
        return new PolyKeyPress(key, spec.Shift || spec.Key == "?", spec.Cmd, spec.Alt);
    }
}

/// A key as commands write it.
public sealed record PolyKeySpec(string Key, bool Shift, bool Cmd, bool Alt)
{
    static readonly string[] Named = { "left", "right", "up", "down", "return", "space", "esc", "tab" };

    public static PolyKeySpec Parse(string text)
    {
        var parts = text.ToLowerInvariant().Split('+').ToList();
        if (text.EndsWith("+")) { parts = parts.Take(Math.Max(0, parts.Count - 2)).Append("+").ToList(); }
        var key = parts.LastOrDefault() ?? "";
        var mods = parts.Take(Math.Max(0, parts.Count - 1)).ToList();
        return new PolyKeySpec(key, mods.Contains("shift"),
            mods.Any(m => m is "cmd" or "command" or "ctrl" or "control"), mods.Any(m => m is "alt" or "opt" or "option"));
    }

    public IReadOnlyList<string> Caps
    {
        get
        {
            var c = new List<string>();
            if (Cmd) { c.Add("Ctrl"); }
            if (Alt) { c.Add("Alt"); }
            if (Shift) { c.Add("Shift"); }
            c.Add(Key switch
            {
                "left" => "←", "right" => "→", "up" => "↑", "down" => "↓", "return" => "Enter", "space" => "Space",
                "esc" => "Esc", "tab" => "Tab", "1-9" => "1–9", _ => Key.ToUpperInvariant(),
            });
            return c;
        }
    }

    /// Whether a press is this key: null if not, else the digit for "1-9" (0 otherwise).
    public int? Matches(PolyKeyPress p)
    {
        if (p.Cmd != Cmd || p.Alt != Alt) { return null; }
        var typed = p.Key.ToLowerInvariant();
        bool ok;
        if (Named.Contains(Key)) { ok = typed == Key && p.Shift == Shift; }
        else if (Key == "1-9") { return int.TryParse(p.Key, out var n) && n is >= 1 and <= 9 ? n : null; }
        else if (Key == "?") { ok = p.Key == "?"; }
        else if (Key == "+") { ok = p.Key is "+" or "="; }
        else if (Key == "-") { ok = p.Key is "-" or "_"; }
        else { ok = typed == Key && Key.Length == 1 && (!Shift || p.Shift); }
        return ok ? 0 : null;
    }
}

/// One key and what it does.
public sealed class PolyKeyCommand
{
    public string Id { get; }
    public string Keys { get; }
    public string Label { get; }
    public string Group { get; init; } = "Page";
    public bool Hidden { get; init; }
    public bool InFields { get; init; }
    public Func<bool> When { get; init; } = () => true;
    public Action<int> Run { get; }

    public PolyKeyCommand(string id, string keys, string label, Action<int> run) { Id = id; Keys = keys; Label = label; Run = run; }
}

/// What has focus when a key arrives.
public record struct PolyKeyContext(bool Typing = false, bool OwnsArrows = false, bool OwnsEnter = false, bool Suspended = false);

public sealed record PolyKeyEntry(PolyKeyScope Scope, long Order, PolyKeyCommand Command);

public static class PolyKeyRouter
{
    sealed class Registered
    {
        public WeakReference<FrameworkElement> Element = null!;
        public PolyKeyScope Scope;
        public long Order;
        public List<PolyKeyCommand> Commands = new();
    }

    static readonly List<Registered> registered = new();
    static long counter;

    /// Keys nothing took go to these, in order (poly-navigation answers Esc here).
    public static readonly List<Func<PolyKeyPress, XamlRoot?, bool>> Unhandled = new();
    /// While this returns true (a palette is up), only Overlay commands run.
    public static Func<bool> Suspended { get; set; } = () => false;
    /// The app's own keys (its menus), listed last in the shortcuts sheet.
    public static List<(string Keys, string Label)> AppKeys { get; } = new();
    public static List<string> GroupOrder { get; } = new() { "Move", "Page" };

    public static bool SheetShown { get; private set; }
    public static event Action<bool>? SheetChanged;

    public static void SetSheet(bool shown)
    {
        SheetShown = shown;
        SheetChanged?.Invoke(shown);
    }

    /// Registers (or replaces) an element's keys; they count while it is loaded and visible.
    public static void Register(FrameworkElement element, PolyKeyScope scope, IEnumerable<PolyKeyCommand> commands)
    {
        registered.RemoveAll(r => !r.Element.TryGetTarget(out var e) || ReferenceEquals(e, element));
        registered.Add(new Registered { Element = new(element), Scope = scope, Order = ++counter, Commands = commands.ToList() });
        PolyKeyFeed.Start();
    }

    static bool Visible(FrameworkElement e)
    {
        // In a window's tree (XamlRoot is set) and not collapsed anywhere up the tree.
        if (e.XamlRoot == null) { return false; }
        DependencyObject? d = e;
        while (d != null)
        {
            if (d is UIElement u && u.Visibility != Visibility.Visible) { return false; }
            d = VisualTreeHelper.GetParent(d);
        }
        return true;
    }

    /// The commands live in a window (its XamlRoot), best first.
    public static List<PolyKeyEntry> Live(XamlRoot? root)
    {
        registered.RemoveAll(r => !r.Element.TryGetTarget(out _));
        return registered
            .Where(r => r.Element.TryGetTarget(out var e) && Visible(e) && (root == null || e.XamlRoot == root))
            .SelectMany(r => r.Commands.Select(c => new PolyKeyEntry(r.Scope, r.Order, c)))
            .OrderByDescending(e => e.Scope).ThenByDescending(e => e.Order)
            .ToList();
    }

    /// The command a press goes to (pure). `entries` are best first.
    public static (PolyKeyEntry Entry, int Digit)? Choose(PolyKeyPress press, IEnumerable<PolyKeyEntry> entries, PolyKeyContext context)
    {
        bool enter = press.Key is "return" or "space";
        foreach (var entry in entries)
        {
            var c = entry.Command;
            if (PolyKeySpec.Parse(c.Keys).Matches(press) is not int digit) { continue; }
            if (context.Typing && !c.InFields) { continue; }
            if (context.Suspended && entry.Scope != PolyKeyScope.Overlay) { continue; }
            if (press.IsArrow && context.OwnsArrows) { continue; }
            if (enter && context.OwnsEnter) { continue; }
            if (!c.When()) { continue; }
            return (entry, digit);
        }
        return null;
    }

    static bool Logging => PolyHeadless.Env("POLY_KEYS") != null;
    public static void Log(string line) { if (Logging) { PolyVerify.Log("keys: " + line); } }

    /// Runs the command a press belongs to, else toggles the `?` sheet, else the unhandled hooks.
    public static bool Route(PolyKeyPress press, XamlRoot? root, PolyKeyContext context)
    {
        context.Suspended |= Suspended();
        if (Choose(press, Live(root), context) is var (entry, digit))
        {
            if (press.IsRepeat && !press.IsArrow) { return true; }
            entry.Command.Run(digit);
            Log($"{string.Join("+", PolyKeySpec.Parse(entry.Command.Keys).Caps)} → {entry.Command.Id}");
            return true;
        }
        if (press.Key == "?" && !context.Typing && !context.Suspended && !press.Cmd && !press.Alt)
        {
            SetSheet(!SheetShown);
            Log($"? → shortcuts {(SheetShown ? "shown" : "hidden")}");
            return true;
        }
        foreach (var hook in Unhandled.ToList()) { if (hook(press, root)) { return true; } }
        return false;
    }

    /// What has focus under a XamlRoot.
    public static PolyKeyContext ContextOf(XamlRoot? root)
    {
        var focus = root == null ? null : FocusManager.GetFocusedElement(root);
        return new PolyKeyContext(
            Typing: focus is TextBox or RichEditBox or PasswordBox or AutoSuggestBox,
            OwnsArrows: focus is ListViewBase or SelectorItem or Slider or ComboBox,
            OwnsEnter: focus is ButtonBase);
    }

    static bool Down(VirtualKey key) =>
        InputKeyboardSource.GetKeyStateForCurrentThread(key).HasFlag(CoreVirtualKeyStates.Down);

    /// A press from a WinUI key event.
    public static PolyKeyPress? PressFrom(KeyRoutedEventArgs e)
    {
        bool shift = Down(VirtualKey.Shift), ctrl = Down(VirtualKey.Control), alt = Down(VirtualKey.Menu);
        string? key = e.Key switch
        {
            VirtualKey.Left => "left", VirtualKey.Right => "right", VirtualKey.Up => "up", VirtualKey.Down => "down",
            VirtualKey.Enter => "return", VirtualKey.Space => "space", VirtualKey.Escape => "esc", VirtualKey.Tab => "tab",
            >= VirtualKey.A and <= VirtualKey.Z => ((char)('a' + (e.Key - VirtualKey.A))).ToString(),
            >= VirtualKey.Number0 and <= VirtualKey.Number9 => ((char)('0' + (e.Key - VirtualKey.Number0))).ToString(),
            (VirtualKey)191 => shift ? "?" : "/",
            (VirtualKey)219 => "[",
            (VirtualKey)221 => "]",
            (VirtualKey)187 => shift ? "+" : "=",
            (VirtualKey)189 => "-",
            _ => null,
        };
        if (key == null) { return null; }
        if (shift && key.Length == 1 && char.IsLetter(key[0])) { key = key.ToUpperInvariant(); }
        return new PolyKeyPress(key, shift, ctrl, alt, e.KeyStatus.WasKeyDown);
    }

    /// Routes a window's keys before its controls see them, so keys work wherever focus is.
    public static void Attach(Window window)
    {
        if (window.Content is not UIElement content) { return; }
        content.PreviewKeyDown += (_, e) =>
        {
            if (PressFrom(e) is not { } press) { return; }
            if (Route(press, content.XamlRoot, ContextOf(content.XamlRoot))) { e.Handled = true; }
        };
        PolyKeyFeed.Start();
    }

    /// What the sheet lists: each id and key once (the one that wins), by group, then the app's keys.
    public static List<(string Group, List<(IReadOnlyList<string> Caps, string Label)> Rows)> Listed(XamlRoot? root)
    {
        var seen = new HashSet<string>();
        var groups = new List<(string Group, List<(IReadOnlyList<string>, string)> Rows)>();
        foreach (var e in Live(root).Where(e => e.Scope != PolyKeyScope.Overlay))
        {
            var c = e.Command;
            if (c.Hidden || !c.When() || !seen.Add(c.Id) || !seen.Add("key:" + c.Keys)) { continue; }
            var group = groups.FirstOrDefault(g => g.Group == c.Group);
            if (group.Rows == null) { group = (c.Group, new()); groups.Add(group); }
            group.Rows.Add((PolyKeySpec.Parse(c.Keys).Caps, c.Label));
        }
        groups = groups.OrderBy(g => GroupOrder.IndexOf(g.Group) is var i && i >= 0 ? i : GroupOrder.Count).ThenBy(g => g.Group).ToList();
        if (AppKeys.Count > 0) { groups.Add(("App", AppKeys.Select(k => (PolyKeySpec.Parse(k.Keys).Caps, k.Label)).ToList())); }
        return groups;
    }

    /// Wraps content with the shortcuts sheet `?` opens over it.
    public static Grid WithShortcuts(UIElement content)
    {
        var grid = new Grid();
        grid.Children.Add(content);
        var holder = new Grid { HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        grid.Children.Add(holder);
        void Rebuild(bool shown)
        {
            holder.Children.Clear();
            if (shown) { holder.Children.Add(Sheet(Listed(grid.XamlRoot))); }
        }
        SheetChanged += Rebuild;
        Register(holder, PolyKeyScope.Overlay, new[]
        {
            new PolyKeyCommand("shortcuts.close", "esc", "Close shortcuts", _ => SetSheet(false)) { When = () => SheetShown },
            new PolyKeyCommand("shortcuts.toggle", "?", "Close shortcuts", _ => SetSheet(false)) { When = () => SheetShown, Hidden = true },
        });
        return grid;
    }

    static UIElement Sheet(List<(string Group, List<(IReadOnlyList<string> Caps, string Label)> Rows)> groups)
    {
        var panel = new StackPanel { Spacing = 6, Padding = new Thickness(22), Width = 480 };
        panel.Children.Add(new TextBlock { Text = "Keyboard shortcuts", FontSize = 20, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold });
        foreach (var (group, rows) in groups)
        {
            panel.Children.Add(new TextBlock { Text = group, Opacity = 0.6, Margin = new Thickness(0, 8, 0, 0) });
            foreach (var (caps, label) in rows)
            {
                var row = new Grid();
                row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                row.Children.Add(new TextBlock { Text = label });
                var keys = new TextBlock { Text = string.Join(" + ", caps), Opacity = 0.6 };
                Grid.SetColumn(keys, 1);
                row.Children.Add(keys);
                panel.Children.Add(row);
            }
        }
        var surface = PolyResources.Surface();
        surface.Child = panel;
        return surface;
    }
}

/// Plays POLY_KEYS once.
public static class PolyKeyFeed
{
    static bool started;

    public static void Start()
    {
        if (started || PolyHeadless.Env("POLY_KEYS") is not { } spec) { return; }
        started = true;
        var tokens = spec.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        var queue = Microsoft.UI.Dispatching.DispatcherQueue.GetForCurrentThread();
        double Play()
        {
            for (int i = 0; i < tokens.Length; i++)
            {
                var token = tokens[i];
                var timer = queue.CreateTimer();
                timer.Interval = TimeSpan.FromMilliseconds(400 * i + 1);
                timer.IsRepeating = false;
                timer.Tick += (t, _) => { t.Stop(); Press(token); };
                timer.Start();
            }
            return tokens.Length * 0.4;
        }
        if (PolyHeadless.Arguments.Contains("--snapshot")) { PolyVerify.OnReady.Add(Play); return; }
        double after = double.TryParse(PolyHeadless.Env("POLY_KEYS_AFTER"), out var a) ? a : 1.5;
        var start = queue.CreateTimer();
        start.Interval = TimeSpan.FromSeconds(after);
        start.IsRepeating = false;
        start.Tick += (t, _) => { t.Stop(); Play(); };
        start.Start();
    }

    /// Plays one POLY_KEYS token as if it were typed.
    public static void Press(string token)
    {
        if (token == "wait") { return; }
        if (PolyKeyPress.FromToken(token) is not { } press) { PolyKeyRouter.Log($"{token}: not a key"); return; }
        if (!PolyKeyRouter.Route(press, null, default))
        {
            var live = PolyKeyRouter.Live(null).Select(e => $"{e.Command.Keys}={e.Command.Id}");
            PolyKeyRouter.Log($"{token} → nothing took it (live: {string.Join(" ", live)})");
        }
    }
}
