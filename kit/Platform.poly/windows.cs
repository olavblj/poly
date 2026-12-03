// poly-platform for Windows: the services an app needs from the system, behind the same small
// API on every platform.
//
//   var settings = new PolySettings("poly-notes");     // %LOCALAPPDATA%\poly-notes\settings.json
//   settings.Set("selected", "2"); settings.Get("selected");
//   PolyCredentials.Save("my-app", "me", token);       // Windows Credential Manager
//   PolyCredentials.Load("my-app", "me"); PolyCredentials.Delete("my-app", "me");
//   PolyBrowser.Open(url);                             // the default browser
//   using var loopback = PolyLoopback.Start("/callback");   // an OAuth-style redirect on 127.0.0.1
//   var query = await loopback.WaitAsync(TimeSpan.FromMinutes(2));
//
// Headless runs (poly-verify) keep settings in a throwaway folder, secrets in memory (the
// person's Credential Manager is never touched) and print "browser: URL" instead of opening it.

using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Threading.Tasks;

namespace Poly;

public sealed class PolySettings
{
    readonly string path;
    readonly Dictionary<string, string> values;

    public PolySettings(string app)
    {
        path = Path.Combine(PolyHeadless.DataDirectory(app), "settings.json");
        try { values = JsonSerializer.Deserialize<Dictionary<string, string>>(File.ReadAllText(path)) ?? new(); }
        catch (Exception) { values = new(); }
    }

    public string? Get(string key) => values.TryGetValue(key, out var v) ? v : null;
    public void Set(string key, string value) { values[key] = value; Save(); }
    public void Remove(string key) { if (values.Remove(key)) { Save(); } }
    void Save() => File.WriteAllText(path, JsonSerializer.Serialize(values));
}

public static class PolyCredentials
{
    static readonly Dictionary<string, string> memory = new();

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Credential
    {
        public uint Flags, Type;
        public string TargetName, Comment;
        public System.Runtime.InteropServices.ComTypes.FILETIME LastWritten;
        public uint CredentialBlobSize;
        public IntPtr CredentialBlob;
        public uint Persist, AttributeCount;
        public IntPtr Attributes;
        public string? TargetAlias, UserName;
    }

    const uint Generic = 1, LocalMachine = 2, NotFound = 1168;
    [DllImport("advapi32.dll", EntryPoint = "CredWriteW", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool CredWrite(ref Credential credential, uint flags);
    [DllImport("advapi32.dll", EntryPoint = "CredReadW", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool CredRead(string target, uint type, uint flags, out IntPtr credential);
    [DllImport("advapi32.dll", EntryPoint = "CredDeleteW", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool CredDelete(string target, uint type, uint flags);
    [DllImport("advapi32.dll")]
    static extern void CredFree(IntPtr buffer);

    static string Target(string service, string account) => $"{service}/{account}";

    public static void Save(string service, string account, string secret)
    {
        if (PolyHeadless.Active) { memory[Target(service, account)] = secret; return; }
        var blob = Encoding.Unicode.GetBytes(secret);
        var handle = Marshal.AllocHGlobal(blob.Length);
        try
        {
            Marshal.Copy(blob, 0, handle, blob.Length);
            var c = new Credential
            {
                Type = Generic, TargetName = Target(service, account), Comment = "", UserName = account,
                CredentialBlob = handle, CredentialBlobSize = (uint)blob.Length, Persist = LocalMachine,
            };
            if (!CredWrite(ref c, 0)) { throw new Win32Exception(Marshal.GetLastWin32Error()); }
        }
        finally { Marshal.FreeHGlobal(handle); }
    }

    public static string? Load(string service, string account)
    {
        if (PolyHeadless.Active) { return memory.TryGetValue(Target(service, account), out var s) ? s : null; }
        if (!CredRead(Target(service, account), Generic, 0, out var pointer))
        {
            int error = Marshal.GetLastWin32Error();
            if (error == NotFound) { return null; }
            throw new Win32Exception(error);
        }
        try
        {
            var c = Marshal.PtrToStructure<Credential>(pointer);
            return Marshal.PtrToStringUni(c.CredentialBlob, (int)c.CredentialBlobSize / 2);
        }
        finally { CredFree(pointer); }
    }

    public static void Delete(string service, string account)
    {
        if (PolyHeadless.Active) { memory.Remove(Target(service, account)); return; }
        if (!CredDelete(Target(service, account), Generic, 0) && Marshal.GetLastWin32Error() is var e && e != NotFound)
        {
            throw new Win32Exception(e);
        }
    }
}

public static class PolyBrowser
{
    /// Opens a URL in the default browser (headless runs print it instead).
    public static void Open(string url)
    {
        if (PolyHeadless.Active) { PolyVerify.Log("browser: " + url); return; }
        Process.Start(new ProcessStartInfo(url) { UseShellExecute = true });
    }
}

/// A one-shot HTTP listener on 127.0.0.1 for a browser redirect.
public sealed class PolyLoopback : IDisposable
{
    readonly TcpListener listener;
    public string Path { get; }
    public int Port => ((IPEndPoint)listener.LocalEndpoint).Port;
    public string RedirectUri => $"http://127.0.0.1:{Port}{Path}";

    PolyLoopback(string path)
    {
        Path = path;
        listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
    }

    public static PolyLoopback Start(string path) => new(path);

    /// Waits for the redirect and returns its query parameters.
    public async Task<Dictionary<string, string>> WaitAsync(TimeSpan timeout)
    {
        var deadline = DateTime.UtcNow + timeout;
        while (true)
        {
            var accept = listener.AcceptTcpClientAsync();
            var left = deadline - DateTime.UtcNow;
            if (left <= TimeSpan.Zero || await Task.WhenAny(accept, Task.Delay(left)) != accept)
            {
                throw new TimeoutException("timed out waiting for the browser");
            }
            using var client = await accept;
            var stream = client.GetStream();
            var buffer = new byte[8192];
            int n = await stream.ReadAsync(buffer);
            var request = Encoding.UTF8.GetString(buffer, 0, n);
            var target = request.Split(' ').Length > 1 ? request.Split(' ')[1] : "";
            var parts = target.Split('?', 2);
            bool ok = parts[0] == Path;
            var body = ok ? "You can close this window and go back to the app." : "Not found";
            var answer = $"HTTP/1.1 {(ok ? "200 OK" : "404 Not Found")}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {Encoding.UTF8.GetByteCount(body)}\r\nConnection: close\r\n\r\n{body}";
            await stream.WriteAsync(Encoding.UTF8.GetBytes(answer));
            if (!ok) { continue; }
            var query = new Dictionary<string, string>();
            foreach (var pair in (parts.Length > 1 ? parts[1] : "").Split('&', StringSplitOptions.RemoveEmptyEntries))
            {
                var kv = pair.Split('=', 2);
                query[Uri.UnescapeDataString(kv[0].Replace('+', ' '))] = kv.Length > 1 ? Uri.UnescapeDataString(kv[1].Replace('+', ' ')) : "";
            }
            return query;
        }
    }

    public void Dispose() => listener.Stop();
}
