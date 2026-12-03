// The notes and where the person is (WinUI). Notes come from the Rust host over JSON lines.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Poly;

namespace NotesApp;

public sealed record Note(long Id, string Title, string Body, bool Pinned, List<string> Edits);

public sealed record NoteCard(string Kind, long Id)
{
    public static NoteCard History(long id) => new("history", id);
    public static NoteCard Share(long id) => new("share", id);
    public string Title => Kind == "history" ? "History" : "Share";
}

/// Everything back and forward restore.
public sealed class Place : IEquatable<Place>
{
    public long? Selected { get; init; }
    public IReadOnlyList<NoteCard> Cards { get; init; } = Array.Empty<NoteCard>();
    public bool Equals(Place? other) => other != null && Selected == other.Selected && Cards.SequenceEqual(other.Cards);
    public override bool Equals(object? obj) => Equals(obj as Place);
    public override int GetHashCode() => HashCode.Combine(Selected, Cards.Count);
}

/// One running notes-host: a request line out, an answer line back.
sealed class NotesHost
{
    readonly Process process;
    static readonly JsonSerializerOptions Options = new() { PropertyNameCaseInsensitive = true };

    public NotesHost()
    {
        var host = Path.Combine(AppContext.BaseDirectory, "notes-host.exe");
        var start = new ProcessStartInfo(host)
        {
            RedirectStandardInput = true, RedirectStandardOutput = true, UseShellExecute = false, CreateNoWindow = true,
        };
        start.ArgumentList.Add("--data");
        start.ArgumentList.Add(PolyHeadless.DataDirectory("poly-notes"));
        process = Process.Start(start) ?? throw new InvalidOperationException("cannot start " + host);
    }

    public List<Note> Ask(object request)
    {
        process.StandardInput.WriteLine(JsonSerializer.Serialize(request));
        process.StandardInput.Flush();
        var line = process.StandardOutput.ReadLine() ?? throw new InvalidOperationException("the host stopped");
        var answer = JsonNode.Parse(line)!;
        if (answer["ok"]?.GetValue<bool>() != true) { throw new InvalidOperationException(answer["error"]?.GetValue<string>() ?? "host error"); }
        return answer["notes"].Deserialize<List<Note>>(Options) ?? new();
    }
}

public sealed class Store
{
    public static Store Shared { get; } = new();

    NotesHost? host;
    public List<Note> Notes { get; private set; } = new();
    public long? Selected { get; private set; }
    public bool Loaded { get; private set; }
    public string? Error { get; private set; }
    public PolyCardStack<NoteCard> Cards { get; } = new();
    public PolyNavigator<Place>? Navigator { get; private set; }
    public event Action? Changed;

    public Note? Note => Notes.FirstOrDefault(n => n.Id == Selected);

    /// Starts the host, reads the notes and applies POLY_OPEN (`note:ID`, `history`, `share`).
    public void Load()
    {
        if (Loaded) { return; }
        try { host = new NotesHost(); Notes = host.Ask(new { op = "list" }); }
        catch (Exception e) { Error = e.Message; }
        var remembered = new PolySettings("poly-notes").Get("selected");
        Selected = long.TryParse(PolyOpen.Value("note") ?? remembered, out var id) ? id : Notes.FirstOrDefault()?.Id;
        if (Selected is long open)
        {
            if (PolyOpen.Has("history")) { Cards.Open(NoteCard.History(open), open.ToString()); }
            if (PolyOpen.Has("share")) { Cards.Open(NoteCard.Share(open), open.ToString()); }
        }
        Loaded = true;
        Navigator = new PolyNavigator<Place>(() => Place, SetPlace);
        Navigator.Start();
        Cards.Changed += () => Navigator.Changed();
        Changed?.Invoke();
    }

    public Place Place => new() { Selected = Selected, Cards = Cards.Cards.ToList() };

    void SetPlace(Place place)
    {
        Selected = place.Selected;
        Cards.Set(place.Cards, place.Selected?.ToString());
        Changed?.Invoke();
    }

    public void Select(long? id)
    {
        if (Selected == id) { return; }
        Selected = id;
        if (id is long value) { new PolySettings("poly-notes").Set("selected", value.ToString()); }
        Cards.PageChanged(id?.ToString());
        Navigator?.Changed();
        Changed?.Invoke();
    }

    /// Moves the selection through the list (pinned first, as the host orders it).
    public void MoveBy(int delta)
    {
        if (Notes.Count == 0) { return; }
        int at = Notes.FindIndex(n => n.Id == Selected);
        int next = at < 0 ? 0 : Math.Clamp(at + delta, 0, Notes.Count - 1);
        Select(Notes[next].Id);
    }

    public void TogglePin()
    {
        if (Selected is not long id || host == null) { return; }
        try { Notes = host.Ask(new { op = "pin", id }); } catch (Exception e) { Error = e.Message; }
        Changed?.Invoke();
    }
}
