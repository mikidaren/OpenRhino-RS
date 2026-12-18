using System.Diagnostics;
using System.Net;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Text.Json;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;

static class Control
{
    static readonly object Sync = new();
    static void Log(object info) { lock (Sync) { Console.WriteLine(JsonSerializer.Serialize(info)); Console.Out.Flush(); } }
    [DllImport("kernel32.dll")] static extern uint WTSGetActiveConsoleSessionId();
    const string Marker = "tomo3d-webview2-host-control";
    [STAThread]
    static int Main()
    {
        if (!OperatingSystem.IsWindows() || Environment.GetEnvironmentVariable("RUNNER_ENVIRONMENT") != "github-hosted"
            || Environment.GetEnvironmentVariable("GITHUB_REF") != "refs/heads/validation/716-windows-ipc-453544b19fa9")
            throw new InvalidOperationException("Isolated hosted validation job only");
        var own = Process.GetCurrentProcess();
        Log(new { step = "process", pid = own.Id, session = own.SessionId, interactive = Environment.UserInteractive, consoleSession = WTSGetActiveConsoleSessionId() });
        using var deadline = new System.Threading.Timer(_ => { Log(new { step = "deadline" }); Environment.Exit(2); }, null, 45000, -1);
        Application.EnableVisualStyles();
        using var window = new Form { Text = Marker, Width = 640, Height = 480 };
        using var view = new WebView2 { Dock = DockStyle.Fill };
        window.Controls.Add(view);
        int result = 1;
        window.Shown += async (_, _) =>
        {
            var phase = "hwnd";
            try
            {
                Log(new { step = phase, form = window.Handle.ToInt64(), control = view.Handle.ToInt64() });
                phase = "runtime";
                Log(new { step = phase, browserVersion = CoreWebView2Environment.GetAvailableBrowserVersionString() });
                phase = "environment";
                using var server = new TcpListener(IPAddress.Loopback, 0);
                server.Start();
                int port = ((IPEndPoint)server.LocalEndpoint).Port;
                server.Stop();
                string profile = Path.Combine(Environment.GetEnvironmentVariable("RUNNER_TEMP")!, "tomo-host-" + Guid.NewGuid().ToString("N"));
                var options = new CoreWebView2EnvironmentOptions("--remote-debugging-address=127.0.0.1 --remote-debugging-port=" + port);
                var env = await CoreWebView2Environment.CreateAsync(null, profile, options);
                Log(new { step = phase, env.BrowserVersionString, port });
                phase = "initialize";
                await view.EnsureCoreWebView2Async(env);
                uint webPid = view.CoreWebView2.BrowserProcessId;
                using var web = Process.GetProcessById((int)webPid);
                Log(new { step = phase, webPid, browserSession = web.SessionId });
                phase = "navigate";
                var nav = new TaskCompletionSource<CoreWebView2NavigationCompletedEventArgs>(TaskCreationOptions.RunContinuationsAsynchronously);
                view.CoreWebView2.NavigationCompleted += (_, ev) => nav.TrySetResult(ev);
                view.CoreWebView2.NavigateToString("<!doctype html><meta charset='utf-8'><p id='proof'>" + Marker + "</p>");
                var eventArgs = await nav.Task;
                if (!eventArgs.IsSuccess) throw new InvalidOperationException(eventArgs.WebErrorStatus.ToString());
                var dom = await view.CoreWebView2.ExecuteScriptAsync("document.querySelector('#proof')?.textContent");
                if (JsonSerializer.Deserialize<string>(dom) != Marker) throw new InvalidOperationException("DOM marker mismatch");
                Log(new { step = "dom", marker = Marker, status = "pass" });
                phase = "loopback-cdp";
                using var http = new HttpClient(new HttpClientHandler { AllowAutoRedirect = false, UseProxy = false }) { Timeout = TimeSpan.FromSeconds(2) };
                Exception? discoveryError = null;
                for (int attempt = 0; attempt < 8; attempt++)
                {
                    try
                    {
                        string json = await http.GetStringAsync("http://127.0.0.1:" + port + "/json/version");
                        using var document = JsonDocument.Parse(json);
                        string? browser = document.RootElement.GetProperty("Browser").GetString();
                        if (string.IsNullOrWhiteSpace(browser)) throw new InvalidOperationException("CDP browser identity missing");
                        Log(new { step = phase, browser, status = "pass" });
                        result = 0;
                        discoveryError = null;
                        break;
                    }
                    catch (Exception e) { discoveryError = e; await Task.Delay(250); }
                }
                if (discoveryError != null) throw new InvalidOperationException("DOM passed but loopback CDP did not answer", discoveryError);
            }
            catch (Exception e) { Log(new { step = phase, status = "fail", hresult = e.HResult, error = e.ToString() }); }
            finally { window.Close(); }
        };
        Application.Run(window);
        Log(new { step = "complete", result });
        return result;
    }
}
