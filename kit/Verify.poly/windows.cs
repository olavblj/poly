// poly-verify for WinUI 3 (Windows): the same contract as on macOS and Linux.
//
// Call it first thing in App.OnLaunched; it returns true when it took over the launch:
//
//     if (PolyVerify.Run(() => new RootView(), () => Store.Shared.Loaded, Checks())) return;
//
// App.exe --snapshot OUT.png [--size 1440x900] [--wait 10] [--appearance light|dark] draws the
// root in a window of that client size, waits until ready, plays POLY_KEYS, captures with
// RenderTargetBitmap, exits 0 (3 if never ready, 1 if no image or a fault, 4 if still running
// --wait + 120 s later; --check gives up after 5 minutes). The window is shown while it
// renders (WinUI draws nothing for a hidden window); CI runners have a desktop for it.
// App.exe --check [NAME|list] runs checks: "ok NAME: …" / "FAIL NAME: …", exit 1 on a failure.
// Output goes to the console the app was started from (or to redirected stdout), so run it as
// `Start-Process -Wait -NoNewWindow -RedirectStandardOutput out.txt` or from cmd/PowerShell.
//
// Headless runs (those two, or POLY_HEADLESS=1): PolyHeadless.DataDirectory(app) is a throwaway
// folder, PolyHeadless.CreateHttpClient() refuses requests unless POLY_ALLOW_NETWORK=1, and
// helper processes inherit POLY_HEADLESS. POLY_OPEN tokens: PolyOpen.Value("note").

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net.Http;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Graphics.Imaging;
using Windows.Storage.Streams;

namespace Poly;

public static class PolyHeadless
{
    public static readonly string[] Arguments = Environment.GetCommandLineArgs();

    public static string? Env(string key)
    {
        var v = Environment.GetEnvironmentVariable(key);
        return string.IsNullOrEmpty(v) ? null : v;
    }

    public static string? ValueAfter(string flag)
    {
        int i = Array.IndexOf(Arguments, flag);
        return i >= 0 && i + 1 < Arguments.Length && !Arguments[i + 1].StartsWith("--") ? Arguments[i + 1] : null;
    }

    /// A --snapshot or --check run, or POLY_HEADLESS=1.
    public static bool Active =>
        Arguments.Contains("--snapshot") || Arguments.Contains("--check") || Env("POLY_HEADLESS") == "1";

    public static bool NetworkAllowed => !Active || Env("POLY_ALLOW_NETWORK") == "1";

    /// %LOCALAPPDATA%\APP, or a throwaway folder in headless runs.
    public static string DataDirectory(string app)
    {
        var dir = Active
            ? Path.Combine(Path.GetTempPath(), $"poly-headless-{Environment.ProcessId}", app)
            : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), app);
        Directory.CreateDirectory(dir);
        return dir;
    }

    sealed class DenyNetwork : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken token) =>
            throw new HttpRequestException($"no network in a headless run: {request.RequestUri}");
    }

    /// An HttpClient that works normally, and refuses every request in headless runs.
    public static HttpClient CreateHttpClient() => NetworkAllowed ? new HttpClient() : new HttpClient(new DenyNetwork());
}

/// POLY_OPEN, split into tokens: "settings tab:plan" is [settings, tab=plan].
public static class PolyOpen
{
    public sealed record Token(string Name, string? Value);

    public static IReadOnlyList<Token> Parse(string text) =>
        text.Split(new[] { ' ', '\n' }, StringSplitOptions.RemoveEmptyEntries)
            .Select(t => t.IndexOf(':') is var i and >= 0 ? new Token(t[..i], t[(i + 1)..]) : new Token(t, null))
            .ToList();

    public static IReadOnlyList<Token> Tokens => Parse(PolyHeadless.Env("POLY_OPEN") ?? "");
    public static bool Has(string name) => Tokens.Any(t => t.Name == name);
    public static string? Value(string name) => Tokens.FirstOrDefault(t => t.Name == name)?.Value;
}

/// A named assertion about the app's state, run with `App.exe --check NAME`.
public sealed class PolyCheck
{
    public sealed record Outcome(bool Ok, string Message);
    public static Outcome Pass(string message) => new(true, message);
    public static Outcome Fail(string message) => new(false, message);

    public string Name { get; }
    public string Summary { get; }
    public Func<Task<Outcome>> Run { get; }

    public PolyCheck(string name, string summary, Func<Task<Outcome>> run) { Name = name; Summary = summary; Run = run; }
}

public static class PolyVerify
{
    /// Run once the page is ready in a snapshot, before the capture; each returns the seconds its
    /// work takes (poly-keys plays POLY_KEYS here).
    public static readonly List<Func<double>> OnReady = new();

    [DllImport("kernel32.dll")] static extern bool AttachConsole(int processId);
    static bool consoleReady;

    /// Writes a line to stdout as UTF-8. Never throws: a headless run that cannot log must still
    /// reach its exit code.
    public static void Log(string line)
    {
        try
        {
            if (!consoleReady)
            {
                consoleReady = true;
                var utf8 = new System.Text.UTF8Encoding(false);
                if (Console.IsOutputRedirected)
                {
                    // Redirected to a file or pipe: there is no console whose code page could be
                    // set (Console.OutputEncoding would throw), so write UTF-8 to the handle.
                    Console.SetOut(new StreamWriter(Console.OpenStandardOutput(), utf8) { AutoFlush = true });
                }
                else
                {
                    // A WinUI app has no console of its own: write to the one it was started from.
                    AttachConsole(-1);
                    try { Console.OutputEncoding = utf8; } catch (IOException) { }
                }
            }
            Console.Out.WriteLine(line);
            Console.Out.Flush();
        }
        catch (Exception) { }
    }

    /// Runs a headless task to its end: a fault is logged and exits 1, and a run that is still
    /// going after `limit` exits 4, so CI never waits on a window-less process.
    static void Guard(Func<Task> work, TimeSpan limit)
    {
        _ = Task.Run(async () =>
        {
            await Task.Delay(limit);
            Log($"poly-verify: still running after {limit.TotalSeconds:0}s; giving up");
            Environment.Exit(4);
        });
        _ = work().ContinueWith(t =>
        {
            if (t.Exception is { } e) { Log($"poly-verify: {e.InnerException ?? e}"); Environment.Exit(1); }
        }, TaskScheduler.Default);
    }

    /// Handles --check and --snapshot runs (true: the app must not open its own window).
    public static bool Run(Func<UIElement> root, Func<bool> ready, IEnumerable<PolyCheck> checks)
    {
        if (PolyHeadless.Active && Application.Current != null)
        {
            // A headless run reports a crash instead of dying with a bare exit code.
            Application.Current.UnhandledException += (_, e) =>
            {
                Log($"unhandled exception: {e.Exception}");
                Environment.Exit(1);
            };
        }
        if (PolyHeadless.Arguments.Contains("--check")) { var list = checks.ToList(); Guard(() => RunChecks(list, PolyHeadless.ValueAfter("--check")), TimeSpan.FromMinutes(5)); return true; }
        if (!PolyHeadless.Arguments.Contains("--snapshot")) { return false; }
        var output = PolyHeadless.ValueAfter("--snapshot");
        if (output == null) { Log("usage: --snapshot OUT.png [--size WxH] [--wait SECONDS] [--appearance light|dark]"); Environment.Exit(2); }
        var size = (PolyHeadless.ValueAfter("--size") ?? "1440x900").Split('x');
        int w = int.TryParse(size[0], out var pw) ? pw : 1440, h = size.Length > 1 && int.TryParse(size[1], out var ph) ? ph : 900;
        double wait = double.TryParse(PolyHeadless.ValueAfter("--wait"), out var pwait) ? pwait : 10;
        // The page background is a ThemeResource on a host grid: RenderTargetBitmap leaves a
        // transparent window background out, and the host follows the requested theme.
        var host = PolyResources.Page();
        host.Children.Add(root());
        var look = PolyHeadless.ValueAfter("--appearance") ?? PolyHeadless.Env("POLY_APPEARANCE");
        if (look != null) { host.RequestedTheme = look == "dark" ? ElementTheme.Dark : ElementTheme.Light; }
        // Keys and checks need a laid-out tree (an element counts as visible once it is in one).
        var loaded = new TaskCompletionSource();
        host.Loaded += (_, _) => loaded.TrySetResult();
        var window = new Window { Title = "poly snapshot", Content = host };
        window.AppWindow.ResizeClient(new Windows.Graphics.SizeInt32(w, h));
        window.Activate();
        Guard(() => Snapshot(window, output!, wait, ready, loaded.Task), TimeSpan.FromSeconds(wait + 120));
        return true;
    }

    static async Task Snapshot(Window window, string output, double wait, Func<bool> ready, Task loaded)
    {
        var deadline = DateTime.UtcNow.AddSeconds(wait);
        await Task.WhenAny(loaded, Task.Delay(TimeSpan.FromSeconds(wait)));
        await Task.WhenAny(NextFrame(), Task.Delay(1000));
        while (!ready() && DateTime.UtcNow < deadline) { await Task.Delay(50); }
        bool wasReady = ready();
        if (!wasReady) { Log($"poly-verify: not ready after {wait}s (--wait); drawing anyway"); }
        double busy = OnReady.Select(f => f()).DefaultIfEmpty(0).Max();
        await Task.Delay(TimeSpan.FromSeconds(busy + 0.6));
        try
        {
            var bitmap = new RenderTargetBitmap();
            await bitmap.RenderAsync(window.Content);
            var pixels = (await bitmap.GetPixelsAsync()).ToArray();
            using var stream = new InMemoryRandomAccessStream();
            var encoder = await BitmapEncoder.CreateAsync(BitmapEncoder.PngEncoderId, stream);
            encoder.SetPixelData(BitmapPixelFormat.Bgra8, BitmapAlphaMode.Premultiplied,
                (uint)bitmap.PixelWidth, (uint)bitmap.PixelHeight, 96, 96, pixels);
            await encoder.FlushAsync();
            var bytes = new byte[stream.Size];
            using (var reader = new DataReader(stream.GetInputStreamAt(0)))
            {
                await reader.LoadAsync((uint)stream.Size);
                reader.ReadBytes(bytes);
            }
            File.WriteAllBytes(Path.GetFullPath(output), bytes);
            Log(output);
            Environment.Exit(wasReady ? 0 : 3);
        }
        catch (Exception e)
        {
            Log($"snapshot failed: {e.Message}");
            Environment.Exit(1);
        }
    }

    /// Resolves after the next frame is drawn.
    static Task NextFrame()
    {
        var frame = new TaskCompletionSource();
        EventHandler<object>? h = null;
        h = (_, _) => { Microsoft.UI.Xaml.Media.CompositionTarget.Rendering -= h; frame.TrySetResult(); };
        Microsoft.UI.Xaml.Media.CompositionTarget.Rendering += h;
        return frame.Task;
    }

    static async Task RunChecks(List<PolyCheck> checks, string? name)
    {
        if (name == "list" || (name == null && checks.Count == 0))
        {
            foreach (var c in checks) { Log($"{c.Name}\t{c.Summary}"); }
            if (checks.Count == 0) { Log("no checks registered"); }
            Environment.Exit(0);
        }
        var selected = checks.Where(c => name == null || c.Name == name).ToList();
        if (selected.Count == 0) { Log($"unknown check {name}; available: {string.Join(", ", checks.Select(c => c.Name))}"); Environment.Exit(2); }
        bool failed = false;
        foreach (var check in selected)
        {
            PolyCheck.Outcome outcome;
            try { outcome = await check.Run(); } catch (Exception e) { outcome = PolyCheck.Fail("error: " + e.Message); }
            Log($"{(outcome.Ok ? "ok" : "FAIL")} {check.Name}: {outcome.Message}");
            failed |= !outcome.Ok;
        }
        Environment.Exit(failed ? 1 : 0);
    }
}
