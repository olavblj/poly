// The open note and its cards (WinUI): h History, s Share, Esc closes, Ctrl+[ goes back a card.

using System;
using System.Linq;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Poly;

namespace NotesApp;

public static class NotePage
{
    static void Open(Func<long, NoteCard> card)
    {
        if (Store.Shared.Selected is long id) { Store.Shared.Cards.Open(card(id), id.ToString()); }
    }

    public static FrameworkElement Create()
    {
        var store = Store.Shared;
        var page = new StackPanel { Spacing = Tokens.Space.L, Padding = new Thickness(Tokens.Space.Xl) };
        void Fill()
        {
            page.Children.Clear();
            if (store.Error != null) { page.Children.Add(new TextBlock { Text = "Could not read the notes: " + store.Error }); return; }
            if (store.Note is not { } note) { page.Children.Add(new TextBlock { Text = "No note selected" }); return; }
            page.Children.Add(new TextBlock { Text = note.Title, FontSize = Tokens.Fonts.TitleSize, FontWeight = Tokens.Fonts.TitleWeight });
            page.Children.Add(new TextBlock { Text = note.Body, FontSize = Tokens.Fonts.BodySize, TextWrapping = TextWrapping.Wrap });
            var buttons = new StackPanel { Orientation = Orientation.Horizontal, Spacing = Tokens.Space.M };
            var history = new Button { Content = "History" };
            history.Click += (_, _) => Open(NoteCard.History);
            var share = new Button { Content = "Share" };
            share.Click += (_, _) => Open(NoteCard.Share);
            buttons.Children.Add(history);
            buttons.Children.Add(share);
            page.Children.Add(buttons);
            page.Children.Add(new TextBlock { Text = "h history · s share · p pin · ? shortcuts", Opacity = 0.6 });
        }
        Fill();
        store.Changed += Fill;
        PolyKeyRouter.Register(page, PolyKeyScope.Page, new[]
        {
            new PolyKeyCommand("note.history", "h", "History", _ => Open(NoteCard.History)),
            new PolyKeyCommand("note.share", "s", "Share", _ => Open(NoteCard.Share)),
        });
        return PolyCards.Layer(store.Cards, page, c => c.Title, Card);
    }

    static UIElement Card(NoteCard card)
    {
        var note = Store.Shared.Notes.FirstOrDefault(n => n.Id == card.Id);
        var panel = new StackPanel { Spacing = Tokens.Space.M, Padding = new Thickness(Tokens.Space.L) };
        if (card.Kind == "history")
        {
            foreach (var (edit, i) in (note?.Edits ?? new()).Select((e, i) => (e, i)))
            {
                panel.Children.Add(new TextBlock { Text = (i == 0 ? "● " : "○ ") + edit });
            }
        }
        else
        {
            panel.Children.Add(new TextBlock { Text = $"Share “{note?.Title}”", FontWeight = Microsoft.UI.Text.FontWeights.SemiBold });
            panel.Children.Add(new TextBlock { Text = "Copy a link, or send it to a contact.", Opacity = 0.65 });
        }
        return panel;
    }
}
