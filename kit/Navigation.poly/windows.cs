// poly-navigation for WinUI 3 (Windows): the same three pieces as on macOS and Linux.
//
// PolyNavigator<P> — ONE back/forward history of places (a value the app defines; records
// compare by value). Call Changed() whenever something a place is made of changes; changes in
// one turn make one entry. Start() once launch has settled. Back(), Forward(), CanGoBack.
//
// PolyCardStack<R> — sub-page cards that belong to the page that opened them: Open(r, page)
// continues the session from the same page and starts a new one from another; PageChanged(page)
// closes cards of a page that is gone; Escape() closes the top card.
// PolyCards.Layer(stack, content, title, card) draws the top card over the content with ‹ and ×.
//
// PolyEscape.Step(element, () => …) adds a step to its window's Esc chain while it is loaded;
// Esc (a key nothing else took, through poly-keys) runs steps innermost (latest) first.

using System;
using System.Collections.Generic;
using System.Linq;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Poly;

public sealed class PolyNavigator<P>
{
    readonly Func<P> read;
    readonly Action<P> apply;
    readonly List<P> past = new(), ahead = new();
    P? current;
    bool hasCurrent, started, scheduled, restoring;
    public int Limit { get; set; } = 200;
    public event Action? HistoryChanged;

    public PolyNavigator(Func<P> read, Action<P> restore) { this.read = read; apply = restore; }

    public IReadOnlyList<P> Past => past;
    public IReadOnlyList<P> Ahead => ahead;
    public bool CanGoBack => past.Count > 0;
    public bool CanGoForward => ahead.Count > 0;

    public void Start() { started = true; current = read(); hasCurrent = true; }

    /// Something a place is made of changed: read it once, on the next turn of the dispatcher.
    public void Changed()
    {
        if (scheduled) { return; }
        scheduled = true;
        var queue = Microsoft.UI.Dispatching.DispatcherQueue.GetForCurrentThread();
        if (queue == null) { scheduled = false; Record(); return; }
        queue.TryEnqueue(() => { scheduled = false; Record(); });
    }

    /// Reads the place now.
    public void Record()
    {
        if (restoring) { return; }
        var now = read();
        if (hasCurrent && EqualityComparer<P>.Default.Equals(current, now)) { return; }
        if (hasCurrent && started)
        {
            past.Add(current!);
            if (past.Count > Limit) { past.RemoveRange(0, past.Count - Limit); }
            ahead.Clear();
        }
        current = now;
        hasCurrent = true;
        HistoryChanged?.Invoke();
    }

    public void Back()
    {
        if (past.Count == 0) { return; }
        var to = past[^1];
        past.RemoveAt(past.Count - 1);
        ahead.Add(hasCurrent ? current! : read());
        Restore(to);
    }

    public void Forward()
    {
        if (ahead.Count == 0) { return; }
        var to = ahead[^1];
        ahead.RemoveAt(ahead.Count - 1);
        past.Add(hasCurrent ? current! : read());
        Restore(to);
    }

    void Restore(P place)
    {
        restoring = true;
        current = place;
        hasCurrent = true;
        apply(place);
        restoring = false;
        HistoryChanged?.Invoke();
    }
}

public sealed class PolyCardStack<R>
{
    readonly List<R> cards = new();
    public string? Origin { get; private set; }
    public event Action? Changed;

    public IReadOnlyList<R> Cards => cards;
    public R? Top => cards.Count > 0 ? cards[^1] : default;
    public bool HasCards => cards.Count > 0;
    /// The card under the top one: what ‹ goes back to.
    public bool HasPrevious => cards.Count > 1;
    public R? Previous => cards.Count > 1 ? cards[^2] : default;

    /// Opens a card over `page`: the same page continues the session, another starts a new one.
    public void Open(R route, string page)
    {
        if (Origin != page || cards.Count == 0) { Origin = page; cards.Clear(); cards.Add(route); }
        else if (!EqualityComparer<R>.Default.Equals(cards[^1], route)) { cards.Add(route); }
        else { return; }
        Changed?.Invoke();
    }

    public void Back()
    {
        if (cards.Count == 0) { return; }
        cards.RemoveAt(cards.Count - 1);
        if (cards.Count == 0) { Origin = null; }
        Changed?.Invoke();
    }

    public void Close()
    {
        bool had = cards.Count > 0;
        cards.Clear();
        Origin = null;
        if (had) { Changed?.Invoke(); }
    }

    /// The page under the cards changed: cards that belonged to another page close.
    public void PageChanged(string? page) { if (cards.Count > 0 && Origin != page) { Close(); } }

    /// For an Esc chain: closes the top card. True if there was one.
    public bool Escape() { if (cards.Count == 0) { return false; } Back(); return true; }

    /// Replaces the cards (restoring a history place).
    public void Set(IEnumerable<R> routes, string? page)
    {
        cards.Clear();
        cards.AddRange(routes);
        Origin = cards.Count > 0 ? page : null;
        Changed?.Invoke();
    }
}

public static class PolyCards
{
    /// Draws the stack's top card over `content`: a header with ‹ (the previous card) and ×, then
    /// the card. Esc closes the top card; Ctrl+[ goes back a card.
    public static Grid Layer<R>(PolyCardStack<R> stack, UIElement content, Func<R, string> title, Func<R, UIElement> card)
    {
        var grid = new Grid();
        grid.Children.Add(content);
        var holder = new Grid { Margin = new Thickness(16), Visibility = Visibility.Collapsed };
        grid.Children.Add(holder);
        void Render()
        {
            holder.Children.Clear();
            if (!stack.HasCards) { holder.Visibility = Visibility.Collapsed; return; }
            holder.Visibility = Visibility.Visible;
            var top = stack.Top!;
            var header = new Grid { Padding = new Thickness(8) };
            header.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            header.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            header.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            if (stack.HasPrevious)
            {
                var back = new Button { Content = "‹ " + title(stack.Previous!), Style = (Style)Application.Current.Resources["SubtleButtonStyle"] };
                back.Click += (_, _) => stack.Back();
                header.Children.Add(back);
            }
            var name = new TextBlock { Text = title(top), FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center };
            Grid.SetColumn(name, 1);
            header.Children.Add(name);
            var close = new Button { Content = "×", HorizontalAlignment = HorizontalAlignment.Right, Style = (Style)Application.Current.Resources["SubtleButtonStyle"] };
            ToolTipService.SetToolTip(close, "Close");
            close.Click += (_, _) => stack.Close();
            Grid.SetColumn(close, 2);
            header.Children.Add(close);
            var body = new Grid();
            body.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            body.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
            body.Children.Add(header);
            var inner = card(top);
            Grid.SetRow((FrameworkElement)inner, 1);
            body.Children.Add(inner);
            holder.Children.Add(new Border
            {
                Child = body,
                CornerRadius = new CornerRadius(12),
                BorderThickness = new Thickness(1),
                Background = (Brush)Application.Current.Resources["SolidBackgroundFillColorBaseBrush"],
                BorderBrush = (Brush)Application.Current.Resources["CardStrokeColorDefaultBrush"],
            });
        }
        stack.Changed += Render;
        Render();
        PolyEscape.Step(holder, stack.Escape);
        PolyKeyRouter.Register(holder, PolyKeyScope.Card, new[]
        {
            new PolyKeyCommand("card.back", "cmd+[", "Previous card", _ => stack.Back()) { Group = "Move", When = () => stack.HasPrevious },
        });
        return grid;
    }
}

public static class PolyEscape
{
    sealed class Registered { public WeakReference<FrameworkElement> Element = null!; public long Order; public Func<bool> Step = null!; }
    static readonly List<Registered> steps = new();
    static long counter;
    static bool installed;

    /// Adds a step to the Esc chain of the element's window, while it is loaded.
    public static void Step(FrameworkElement element, Func<bool> step)
    {
        steps.Add(new Registered { Element = new(element), Order = ++counter, Step = step });
        if (installed) { return; }
        installed = true;
        PolyKeyRouter.Unhandled.Add((press, root) => press.Key == "esc" && !press.Cmd && !press.Alt && Handle(root));
    }

    /// Runs the window's Esc chain, innermost first. True when a step closed something.
    public static bool Handle(XamlRoot? root)
    {
        steps.RemoveAll(s => !s.Element.TryGetTarget(out _));
        foreach (var s in steps.OrderByDescending(s => s.Order))
        {
            if (!s.Element.TryGetTarget(out var e) || !e.IsLoaded || (root != null && e.XamlRoot != root)) { continue; }
            if (s.Step()) { PolyKeyRouter.Log("Esc → escape chain"); return true; }
        }
        return false;
    }
}
