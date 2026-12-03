// The app (WinUI): its window, the list beside the open note, and poly-verify's headless runs.
//
//   Notes.exe --snapshot shot.png --size 1000x620
//   set POLY_OPEN=note:2 history & set POLY_KEYS=esc s & Notes.exe --snapshot shot.png
//   Notes.exe --check

using System;
using System.Collections.Generic;
using System.Net.Sockets;
using System.Text;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Poly;

namespace NotesApp;

public partial class App : Application
{
    Window? window;

    public App() => InitializeComponent();

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        Tokens.Install(this);
        PolyKeyRouter.AppKeys.AddRange(new[] { ("cmd+[", "Back"), ("cmd+]", "Forward"), ("esc", "Close the card"), ("?", "These shortcuts") });
        if (PolyVerify.Run(Root, () => Store.Shared.Loaded, Checks())) { return; }
        window = new Window { Title = "Notes", Content = Root() };
        PolyKeyRouter.Attach(window);
        window.AppWindow.ResizeClient(new Windows.Graphics.SizeInt32(1000, 620));
        window.Activate();
    }

    static UIElement Root()
    {
        var store = Store.Shared;
        store.Load();
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.Children.Add(NotesList.Create());
        var page = NotePage.Create();
        Grid.SetColumn(page, 1);
        grid.Children.Add(page);
        PolyKeyRouter.Register(grid, PolyKeyScope.Page, new[]
        {
            new PolyKeyCommand("nav.back", "cmd+[", "Back", _ => store.Navigator?.Back()) { Group = "Move", When = () => store.Navigator?.CanGoBack == true },
            new PolyKeyCommand("nav.forward", "cmd+]", "Forward", _ => store.Navigator?.Forward()) { Group = "Move", When = () => store.Navigator?.CanGoForward == true },
        });
        return PolyKeyRouter.WithShortcuts(grid);
    }

    static IEnumerable<PolyCheck> Checks() => new[]
    {
        new PolyCheck("seed", "the demo notes load from the host, pinned first", () =>
        {
            var store = Store.Shared;
            store.Load();
            if (store.Error != null) { return Task.FromResult(PolyCheck.Fail(store.Error)); }
            int pinned = 0;
            while (pinned < store.Notes.Count && store.Notes[pinned].Pinned) { pinned++; }
            int all = store.Notes.FindAll(n => n.Pinned).Count;
            return Task.FromResult(store.Notes.Count == 5 && pinned == all
                ? PolyCheck.Pass($"{store.Notes.Count} notes, {pinned} pinned first")
                : PolyCheck.Fail($"{store.Notes.Count} notes; pinned not first"));
        }),
        new PolyCheck("platform", "settings, credentials and the browser loopback answer", async () =>
        {
            var settings = new PolySettings("poly-notes");
            settings.Set("check", "kept");
            if (new PolySettings("poly-notes").Get("check") != "kept") { return PolyCheck.Fail("settings did not keep a value"); }
            PolyCredentials.Save("poly-notes", "agent", "s3cret");
            if (PolyCredentials.Load("poly-notes", "agent") != "s3cret") { return PolyCheck.Fail("no secret back"); }
            PolyCredentials.Delete("poly-notes", "agent");
            using var loopback = PolyLoopback.Start("/callback");
            PolyBrowser.Open(loopback.RedirectUri + "?code=42");
            _ = Task.Run(async () =>
            {
                using var client = new TcpClient();
                await client.ConnectAsync("127.0.0.1", loopback.Port);
                await client.GetStream().WriteAsync(Encoding.ASCII.GetBytes("GET /callback?code=42 HTTP/1.1\r\nHost: x\r\n\r\n"));
                await client.GetStream().ReadAsync(new byte[1024]);
            });
            var query = await loopback.WaitAsync(TimeSpan.FromSeconds(5));
            return query.TryGetValue("code", out var code) && code == "42"
                ? PolyCheck.Pass("settings kept, secret stored and removed, loopback got code=42")
                : PolyCheck.Fail("loopback got " + string.Join(",", query.Keys));
        }),
        new PolyCheck("cards", "a note's cards close when another note opens", () =>
        {
            var store = Store.Shared;
            store.Load();
            store.Select(1);
            store.Cards.Open(NoteCard.History(1), "1");
            store.Select(2);
            return Task.FromResult(store.Cards.HasCards ? PolyCheck.Fail("still open") : PolyCheck.Pass("closed"));
        }),
    };
}
