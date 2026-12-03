// The list of notes, pinned first (WinUI). ↑ ↓ (j k) move, p pins.

using System.Linq;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Poly;

namespace NotesApp;

public static class NotesList
{
    public static FrameworkElement Create()
    {
        var store = Store.Shared;
        var list = new ListView { Width = 260, SelectionMode = ListViewSelectionMode.Single };
        bool filling = false;
        void Fill()
        {
            filling = true;
            list.Items.Clear();
            Note? previous = null;
            foreach (var note in store.Notes)
            {
                if (previous == null || previous.Pinned != note.Pinned)
                {
                    list.Items.Add(new ListViewItem
                    {
                        Content = new TextBlock { Text = note.Pinned ? "Pinned" : "Notes", Opacity = 0.6, FontSize = Tokens.Fonts.CaptionSize },
                        IsHitTestVisible = false, IsTabStop = false,
                    });
                }
                var column = new StackPanel { Spacing = 2, Padding = new Thickness(0, 4, 0, 4) };
                column.Children.Add(new TextBlock { Text = note.Title, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold });
                column.Children.Add(new TextBlock { Text = note.Body, Opacity = 0.65, TextTrimming = TextTrimming.CharacterEllipsis });
                var item = new ListViewItem { Content = column, Tag = note.Id };
                list.Items.Add(item);
                if (note.Id == store.Selected) { list.SelectedItem = item; }
                previous = note;
            }
            filling = false;
        }
        Fill();
        store.Changed += Fill;
        list.SelectionChanged += (_, _) =>
        {
            if (!filling && list.SelectedItem is ListViewItem { Tag: long id }) { store.Select(id); }
        };
        PolyKeyRouter.Register(list, PolyKeyScope.Section, new[]
        {
            new PolyKeyCommand("list.down", "down", "Next note", _ => store.MoveBy(1)) { Group = "Move" },
            new PolyKeyCommand("list.up", "up", "Previous note", _ => store.MoveBy(-1)) { Group = "Move" },
            new PolyKeyCommand("list.j", "j", "Next note", _ => store.MoveBy(1)) { Group = "Move", Hidden = true },
            new PolyKeyCommand("list.k", "k", "Previous note", _ => store.MoveBy(-1)) { Group = "Move", Hidden = true },
            new PolyKeyCommand("list.pin", "p", "Pin or unpin", _ => store.TogglePin()) { When = () => store.Selected != null },
        });
        return list;
    }
}
