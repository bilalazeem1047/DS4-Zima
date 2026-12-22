using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Pipes;
using System.Linq;
using System.Security.AccessControl;
using System.Security.Principal;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Threading;
using System.Threading.Channels;
using System.Threading.Tasks;
using DS4Windows;

namespace DS4WinWPF.DS4Control.Zima
{
    /// <summary>
    /// DS4 Zima named-pipe server (docs/zima/api.md, protocol v1).
    ///
    /// Threading rules: controller, mapping and report threads never touch the
    /// pipe. Service events only enqueue small items; a dedicated pump thread
    /// turns them into JSON and hands them to the connected session through
    /// bounded channels (DropOldest), so a slow or stalled client can lose
    /// stale events but can never block the input path.
    /// </summary>
    internal sealed class ZimaPipeServer : IDisposable
    {
        private const int LogRingCapacity = 500;
        private const int MaxLineChars = 16 * 1024 * 1024;
        private const int InputIntervalMs = 17;      // <= 60 Hz
        private const int DiffIntervalMs = 250;      // controllers event: max 4/s
        private const int LinkIntervalMs = 2000;
        private const int InputHeartbeatMs = 1000;
        private static readonly TimeSpan ExitGrace = TimeSpan.FromSeconds(5);

        private readonly ControlService service;
        private readonly HeadlessHost host;
        private readonly bool exitWithUi;
        private readonly Action requestExit;
        private readonly CancellationTokenSource cts = new();

        private readonly object sessionLock = new();
        private Session active;
        private Timer exitTimer;
        private bool disposed;

        private readonly ConcurrentQueue<LogLine> pendingLogs = new();
        private readonly Queue<LogLine> logRing = new();
        private readonly object logRingLock = new();
        private readonly ManualResetEventSlim clientReady = new(false);

        private readonly Queue<DateTime>[] drops;
        private readonly object dropLock = new();
        private volatile bool runningDirty;
        private volatile bool profilesDirty;
        private volatile bool controllersDirty;

        private string lastControllers = string.Empty;
        private string lastSlots = string.Empty;
        private string lastProfiles = string.Empty;
        private string lastSupport = string.Empty;
        private readonly string[] lastInputKey = new string[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly string[] lastGyro = new string[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly long[] lastInputSent = new long[Global.MAX_DS4_CONTROLLER_COUNT];

        private Thread acceptThread;
        private Thread pumpThread;

        private readonly record struct LogLine(DateTime Time, bool Warning, string Message);

        internal ZimaPipeServer(ControlService service, HeadlessHost host,
            bool exitWithUi, Action requestExit)
        {
            this.service = service ?? throw new ArgumentNullException(nameof(service));
            this.host = host ?? throw new ArgumentNullException(nameof(host));
            this.exitWithUi = exitWithUi;
            this.requestExit = requestExit;
            drops = new Queue<DateTime>[Global.MAX_DS4_CONTROLLER_COUNT];
            for (int i = 0; i < drops.Length; i++) drops[i] = new Queue<DateTime>();
        }

        // ---- Lifecycle ---------------------------------------------------------

        internal void Start()
        {
            service.Debug += OnServiceLog;
            AppLogger.GuiLog += OnGuiLog;
            service.RunningChanged += OnRunningChanged;
            service.RemovedController += OnControllerRemoved;
            service.NintendoJoyConTopologyChanged += OnJoyConTopologyChanged;
            service.JoyConGesture += OnJoyConGesture;

            acceptThread = new Thread(() => AcceptLoopAsync().GetAwaiter().GetResult())
            {
                IsBackground = true,
                Name = "Zima pipe accept",
            };
            pumpThread = new Thread(PumpLoop)
            {
                IsBackground = true,
                Priority = ThreadPriority.BelowNormal,
                Name = "Zima pipe pump",
            };
            acceptThread.Start();
            pumpThread.Start();
        }

        public void Dispose()
        {
            if (disposed) return;
            disposed = true;
            service.Debug -= OnServiceLog;
            AppLogger.GuiLog -= OnGuiLog;
            service.RunningChanged -= OnRunningChanged;
            service.RemovedController -= OnControllerRemoved;
            service.NintendoJoyConTopologyChanged -= OnJoyConTopologyChanged;
            service.JoyConGesture -= OnJoyConGesture;
            try { cts.Cancel(); } catch (ObjectDisposedException) { }
            Session current;
            lock (sessionLock)
            {
                current = active;
                exitTimer?.Dispose();
                exitTimer = null;
            }

            current?.Close();
            clientReady.Set();
        }

        // ---- Service event hooks (never block) --------------------------------

        private void OnServiceLog(object sender, DebugEventArgs e) => EnqueueLog(e);
        private void OnGuiLog(object sender, DebugEventArgs e) => EnqueueLog(e);

        private void EnqueueLog(DebugEventArgs e)
        {
            if (e == null || e.Temporary || string.IsNullOrEmpty(e.Data)) return;
            pendingLogs.Enqueue(new LogLine(e.Time, e.Warning, e.Data));
            if (pendingLogs.Count > 4096)
            {
                pendingLogs.TryDequeue(out _);
            }
        }

        private void OnRunningChanged(object sender, EventArgs e) => runningDirty = true;

        // The pump emits a fresh `controllers` event on its next pass.
        private void OnJoyConTopologyChanged(object sender, EventArgs e) => controllersDirty = true;

        private void OnJoyConGesture(string kind, int[] indices)
        {
            controllersDirty = true;
            Session s = Volatile.Read(ref active);
            if (s != null && s.Handshaken)
            {
                s.Enqueue(s.Events, ZimaProtocol.BuildJoyConGesture(kind, indices).ToJsonString());
            }
        }

        private void OnControllerRemoved(ControlService sender, DS4Device device, int index)
        {
            if ((uint)index >= (uint)drops.Length) return;
            lock (dropLock)
            {
                drops[index].Enqueue(DateTime.UtcNow);
            }
        }

        // ---- Accept loop -------------------------------------------------------

        private static NamedPipeServerStream CreatePipe(bool first)
        {
            SecurityIdentifier user = WindowsIdentity.GetCurrent().User ??
                throw new InvalidOperationException("The current Windows account SID is unavailable.");
            PipeSecurity security = new();
            // Only the current user; nobody else (not even Everyone/Users) is granted access.
            security.AddAccessRule(new PipeAccessRule(user, PipeAccessRights.FullControl,
                AccessControlType.Allow));
            security.SetOwner(user);
            PipeOptions options = PipeOptions.Asynchronous |
                (first ? PipeOptions.FirstPipeInstance : PipeOptions.None);
            return NamedPipeServerStreamAcl.Create(ZimaProtocol.PipeName, PipeDirection.InOut,
                NamedPipeServerStream.MaxAllowedServerInstances, PipeTransmissionMode.Byte,
                options, 64 * 1024, 64 * 1024, security);
        }

        private async Task AcceptLoopAsync()
        {
            bool first = true;
            while (!cts.IsCancellationRequested)
            {
                NamedPipeServerStream pipe = null;
                try
                {
                    pipe = CreatePipe(first);
                    first = false;
                    await pipe.WaitForConnectionAsync(cts.Token).ConfigureAwait(false);
                }
                catch (OperationCanceledException)
                {
                    pipe?.Dispose();
                    break;
                }
                catch (Exception ex)
                {
                    pipe?.Dispose();
                    AppLogger.LogToGui("Zima pipe server error: " + ex.Message, true);
                    try { await Task.Delay(1000, cts.Token).ConfigureAwait(false); }
                    catch (OperationCanceledException) { break; }
                    continue;
                }

                HandleConnection(pipe);
            }
        }

        private void HandleConnection(NamedPipeServerStream pipe)
        {
            Session session = null;
            lock (sessionLock)
            {
                if (active == null)
                {
                    session = new Session(pipe);
                    active = session;
                    exitTimer?.Dispose();
                    exitTimer = null;
                }
            }

            if (session == null)
            {
                _ = RejectBusyAsync(pipe);
                return;
            }

            _ = RunSessionAsync(session);
        }

        private static async Task RejectBusyAsync(NamedPipeServerStream pipe)
        {
            try
            {
                using (pipe)
                {
                    byte[] bytes = Encoding.UTF8.GetBytes("{\"t\":\"busy\"}\n");
                    using CancellationTokenSource timeout = new(TimeSpan.FromSeconds(2));
                    await pipe.WriteAsync(bytes, timeout.Token).ConfigureAwait(false);
                    await pipe.FlushAsync(timeout.Token).ConfigureAwait(false);
                }
            }
            catch (Exception)
            {
                // The rejected client went away; nothing else to do.
            }
        }

        // ---- Session -----------------------------------------------------------

        private sealed class Session
        {
            internal readonly NamedPipeServerStream Pipe;
            internal readonly CancellationTokenSource Cts = new();
            internal readonly SemaphoreSlim Wake = new(0);
            // Replies are small and driven by client requests; never dropped.
            internal readonly Channel<string> Replies = Channel.CreateUnbounded<string>(
                new UnboundedChannelOptions { SingleReader = true });
            // Events: bounded, oldest dropped so producers never wait.
            internal readonly Channel<string> Events = Channel.CreateBounded<string>(
                new BoundedChannelOptions(256) { FullMode = BoundedChannelFullMode.DropOldest, SingleReader = true });
            internal readonly Channel<string> Inputs = Channel.CreateBounded<string>(
                new BoundedChannelOptions(64) { FullMode = BoundedChannelFullMode.DropOldest, SingleReader = true });
            internal readonly bool[] Subscribed = new bool[Global.MAX_DS4_CONTROLLER_COUNT];
            internal volatile bool Handshaken;
            private int closed;

            internal Session(NamedPipeServerStream pipe) { Pipe = pipe; }

            internal bool IsSubscribed(int index) =>
                (uint)index < (uint)Subscribed.Length && Volatile.Read(ref Subscribed[index]);

            internal void SetSubscribed(int index, bool value) =>
                Volatile.Write(ref Subscribed[index], value);

            internal void Enqueue(Channel<string> channel, string message)
            {
                if (Volatile.Read(ref closed) != 0) return;
                channel.Writer.TryWrite(message);
                try { Wake.Release(); }
                catch (ObjectDisposedException) { }
            }

            internal void Close()
            {
                if (Interlocked.Exchange(ref closed, 1) != 0) return;
                try { Cts.Cancel(); } catch (ObjectDisposedException) { }
                try { Pipe.Dispose(); } catch (Exception) { }
            }
        }

        private async Task RunSessionAsync(Session session)
        {
            Task writer = Task.Run(() => WriterLoopAsync(session));
            try
            {
                await ReaderLoopAsync(session).ConfigureAwait(false);
            }
            catch (Exception ex) when (ex is IOException or ObjectDisposedException or OperationCanceledException)
            {
                // Client disconnected.
            }
            catch (Exception ex)
            {
                AppLogger.LogToGui("Zima pipe session failed: " + ex, true);
            }
            finally
            {
                session.Close();
                try { await writer.ConfigureAwait(false); } catch (Exception) { }
                OnSessionEnded(session);
            }
        }

        private void OnSessionEnded(Session session)
        {
            lock (sessionLock)
            {
                if (!ReferenceEquals(active, session)) return;
                active = null;
                clientReady.Reset();
                if (exitWithUi && !disposed)
                {
                    exitTimer?.Dispose();
                    exitTimer = new Timer(_ =>
                    {
                        lock (sessionLock)
                        {
                            if (active != null || disposed) return;
                        }

                        requestExit?.Invoke();
                    }, null, ExitGrace, Timeout.InfiniteTimeSpan);
                }
            }
        }

        private async Task WriterLoopAsync(Session s)
        {
            CancellationToken ct = s.Cts.Token;
            try
            {
                using StreamWriter writer = new(s.Pipe, new UTF8Encoding(false), 4096, leaveOpen: true)
                {
                    NewLine = "\n",
                    AutoFlush = false,
                };
                while (!ct.IsCancellationRequested)
                {
                    await s.Wake.WaitAsync(ct).ConfigureAwait(false);
                    // Replies first, then events, then the (droppable) input stream.
                    while (s.Replies.Reader.TryRead(out string msg) ||
                           s.Events.Reader.TryRead(out msg) ||
                           s.Inputs.Reader.TryRead(out msg))
                    {
                        await writer.WriteLineAsync(msg.AsMemory(), ct).ConfigureAwait(false);
                        await writer.FlushAsync(ct).ConfigureAwait(false);
                    }
                }
            }
            catch (Exception ex) when (ex is IOException or ObjectDisposedException or OperationCanceledException)
            {
                // Pipe closed; the reader loop ends the session.
            }
            finally
            {
                s.Close();
            }
        }

        private async Task ReaderLoopAsync(Session s)
        {
            CancellationToken ct = s.Cts.Token;
            using StreamReader reader = new(s.Pipe, new UTF8Encoding(false), false, 4096, leaveOpen: true);
            while (!ct.IsCancellationRequested)
            {
                string line = await reader.ReadLineAsync(ct).ConfigureAwait(false);
                if (line == null) break;
                if (line.Length == 0) continue;
                if (line.Length > MaxLineChars) break;
                await HandleLineAsync(s, line).ConfigureAwait(false);
            }
        }

        // ---- Request handling --------------------------------------------------

        private static string Str(JsonNode node)
        {
            return node is JsonValue v && v.TryGetValue(out string s) ? s : null;
        }

        private static bool TryInt(JsonNode node, out int value)
        {
            value = 0;
            return node is JsonValue v && v.TryGetValue(out value);
        }

        private async Task HandleLineAsync(Session s, string line)
        {
            JsonObject request;
            try
            {
                request = JsonNode.Parse(line) as JsonObject;
            }
            catch (JsonException)
            {
                request = null;
            }

            if (request == null)
            {
                Reply(s, ZimaProtocol.Err(null, "badjson", "Request is not a JSON object."));
                return;
            }

            string type = Str(request["t"]);
            uint? id = null;
            if (request["id"] is JsonValue idValue && idValue.TryGetValue(out long rawId) &&
                rawId >= 0 && rawId <= uint.MaxValue)
            {
                id = (uint)rawId;
            }

            if (type == null)
            {
                Reply(s, ZimaProtocol.Err(id, "badrequest", "Missing message type."));
                return;
            }

            if (!id.HasValue)
            {
                Reply(s, ZimaProtocol.Err(null, "badrequest", "Missing request id."));
                return;
            }

            try
            {
                if (!s.Handshaken && type != "hello")
                {
                    throw new ZimaException("nohello", "Send hello first.");
                }

                JsonObject extra = await DispatchAsync(s, type, request).ConfigureAwait(false);
                Reply(s, ZimaProtocol.Ok(id.Value, extra));
                if (type == "hello")
                {
                    s.Handshaken = true;
                    SendInitialState(s);
                    clientReady.Set();
                }
            }
            catch (ZimaException ex)
            {
                Reply(s, ex.Candidates != null
                    ? ZimaProtocol.ErrWithCandidates(id, ex.Code, ex.Message, ex.Candidates)
                    : ZimaProtocol.Err(id, ex.Code, ex.Message));
            }
            catch (Exception ex)
            {
                AppLogger.LogToGui($"Zima request '{type}' failed: {ex}", true);
                Reply(s, ZimaProtocol.Err(id, "failed", ex.Message));
            }
        }

        private void Reply(Session s, JsonObject message) =>
            s.Enqueue(s.Replies, message.ToJsonString());

        private int RequireIndex(JsonObject request)
        {
            if (!TryInt(request["index"], out int index) ||
                index < 0 || index >= ControlService.CURRENT_DS4_CONTROLLER_LIMIT)
            {
                throw new ZimaException("badindex", "Controller index out of range.");
            }

            return index;
        }

        private DS4Device RequireDevice(int index)
        {
            DS4Device device = service.DS4Controllers[index];
            if (device == null || device.IsRemoving)
            {
                throw new ZimaException("notfound", "No controller at that index.");
            }

            return device;
        }

        private static string RequireString(JsonObject request, string key)
        {
            string value = Str(request[key]);
            if (string.IsNullOrEmpty(value))
            {
                throw new ZimaException("badrequest", $"Missing '{key}'.");
            }

            return value;
        }

        private async Task<JsonObject> DispatchAsync(Session s, string type, JsonObject request)
        {
            switch (type)
            {
                case "hello":
                {
                    if (!TryInt(request["proto"], out int proto) || proto != ZimaProtocol.ProtocolVersion)
                    {
                        throw new ZimaException("proto",
                            $"Unsupported protocol; this core speaks {ZimaProtocol.ProtocolVersion}.");
                    }

                    return new JsonObject
                    {
                        ["proto"] = ZimaProtocol.ProtocolVersion,
                        ["core"] = ZimaProtocol.CoreVersion(),
                    };
                }

                case "ping":
                    return null;

                case "shutdown":
                    // The app is quitting or restarting the core. The exit is
                    // queued on the dispatcher, so the reply is sent first.
                    requestExit?.Invoke();
                    return null;

                case "start":
                    await host.StartServiceAsync().ConfigureAwait(false);
                    return new JsonObject { ["running"] = service.running };
                case "stop":
                    await host.StopServiceAsync().ConfigureAwait(false);
                    return new JsonObject { ["running"] = service.running };
                case "restart":
                    await host.RestartServiceAsync().ConfigureAwait(false);
                    return new JsonObject { ["running"] = service.running };

                case "subscribeInput":
                    s.SetSubscribed(RequireIndex(request), true);
                    return null;
                case "unsubscribeInput":
                    s.SetSubscribed(RequireIndex(request), false);
                    return null;

                case "setProfile":
                {
                    int index = RequireIndex(request);
                    string profile = RequireString(request, "profile");
                    await Task.Run(() => ZimaProfiles.ApplyToController(service, index, profile)).ConfigureAwait(false);
                    return null;
                }

                case "profile.list":
                {
                    JsonArray list = new();
                    foreach (string name in await Task.Run(ZimaProfiles.List).ConfigureAwait(false)) list.Add(name);
                    return new JsonObject { ["profiles"] = list };
                }

                case "profile.get":
                {
                    string name = RequireString(request, "name");
                    string xml = await Task.Run(() => ZimaProfiles.Get(name)).ConfigureAwait(false);
                    return new JsonObject { ["xml"] = xml };
                }

                case "profile.put":
                {
                    string name = RequireString(request, "name");
                    string xml = RequireString(request, "xml");
                    await Task.Run(() => ZimaProfiles.Put(service, name, xml)).ConfigureAwait(false);
                    profilesDirty = true;
                    return null;
                }

                case "profile.create":
                {
                    string name = RequireString(request, "name");
                    await Task.Run(() => ZimaProfiles.Create(name)).ConfigureAwait(false);
                    profilesDirty = true;
                    return null;
                }

                case "profile.duplicate":
                {
                    string name = RequireString(request, "name");
                    string newName = RequireString(request, "newName");
                    await Task.Run(() => ZimaProfiles.Duplicate(name, newName)).ConfigureAwait(false);
                    profilesDirty = true;
                    return null;
                }

                case "profile.rename":
                {
                    string name = RequireString(request, "name");
                    string newName = RequireString(request, "newName");
                    await Task.Run(() => ZimaProfiles.Rename(service, name, newName)).ConfigureAwait(false);
                    await host.RetargetAutoProfilesAsync(name, ZimaProfiles.NormalizeNew(newName)).ConfigureAwait(false);
                    profilesDirty = true;
                    return null;
                }

                case "profile.delete":
                {
                    string name = RequireString(request, "name");
                    await Task.Run(() => ZimaProfiles.Delete(service, name)).ConfigureAwait(false);
                    await host.RetargetAutoProfilesAsync(name, string.Empty).ConfigureAwait(false);
                    profilesDirty = true;
                    return null;
                }

                case "lightbar.set":
                {
                    string profile = RequireString(request, "profile");
                    if (!ZimaProtocol.TryParseColor(Str(request["color"]), out DS4Color color))
                    {
                        throw new ZimaException("badvalue", "'color' must be #RRGGBB.");
                    }

                    await Task.Run(() => ZimaProfiles.SetLightbarColor(service, profile, color)).ConfigureAwait(false);
                    controllersDirty = true;
                    return null;
                }

                case "autoProfile.get":
                    return await AutoRulesAsync().ConfigureAwait(false);

                case "autoProfile.set":
                {
                    var rules = ZimaProtocol.ParseAutoRules(request["rules"]) ??
                        throw new ZimaException("badrequest", "'rules' is not a list of valid rules.");
                    if (!await host.SetAutoProfilesAsync(rules).ConfigureAwait(false))
                    {
                        throw new ZimaException("readonly", "The auto profiles could not be saved.");
                    }

                    return await AutoRulesAsync().ConfigureAwait(false);
                }

                case "slot.set":
                    return await Task.Run(() => SetSlot(request)).ConfigureAwait(false);

                case "settings.set":
                {
                    string key = RequireString(request, "key");
                    JsonNode value = request["value"];
                    await Task.Run(() => ZimaSettingsMap.Set(service, key, value)).ConfigureAwait(false);
                    return new JsonObject { ["settings"] = ZimaSettingsMap.Snapshot() };
                }

                case "deviceSupport.get":
                    return new JsonObject { ["families"] = ZimaDeviceSupport.BuildSupport(Global.DeviceOptions) };

                case "deviceSupport.set":
                {
                    string familyName = RequireString(request, "family");
                    if (!ZimaDeviceSupport.TryParseFamily(familyName, out ControllerSupportFamily family))
                    {
                        throw new ZimaException("badvalue", $"Unknown controller family '{familyName}'.");
                    }

                    if (request["enabled"] is not JsonValue enabledValue || !enabledValue.TryGetValue(out bool enabled))
                    {
                        throw new ZimaException("badrequest", "Missing 'enabled'.");
                    }

                    await Task.Run(() => SetDeviceSupport(family, enabled)).ConfigureAwait(false);
                    controllersDirty = true;
                    return new JsonObject { ["families"] = ZimaDeviceSupport.BuildSupport(Global.DeviceOptions) };
                }

                case "controller.disconnect":
                {
                    DS4Device device = RequireDevice(RequireIndex(request));
                    DisconnectController(device);
                    return null;
                }

                case "controller.identify":
                {
                    int index = RequireIndex(request);
                    DS4Device device = RequireDevice(index);
                    Identify(index, device);
                    return null;
                }

                case "gyro.calibrate":
                {
                    if (!TryInt(request["slot"], out int slot) ||
                        slot < 0 || slot >= ControlService.CURRENT_DS4_CONTROLLER_LIMIT)
                    {
                        throw new ZimaException("badindex", "Controller index out of range.");
                    }

                    RequireDevice(slot);
                    foreach (DS4Device target in GyroTargets(slot))
                    {
                        target.ResetContinuousGyroCalibration();
                    }

                    controllersDirty = true;
                    return null;
                }

                case "joycon.link":
                {
                    int index = RequireIndex(request);
                    int? partner = null;
                    if (request["partner"] != null)
                    {
                        if (!TryInt(request["partner"], out int partnerIndex) ||
                            partnerIndex < 0 || partnerIndex >= ControlService.CURRENT_DS4_CONTROLLER_LIMIT)
                        {
                            throw new ZimaException("badindex", "Partner index out of range.");
                        }

                        partner = partnerIndex;
                    }

                    JoyConRequestResult result = await service.LinkJoyConRequestAsync(index, partner).ConfigureAwait(false);
                    controllersDirty = true;
                    ThrowIfFailed(result);
                    return null;
                }

                case "joycon.unlink":
                {
                    JoyConRequestResult result = await service.UnlinkJoyConRequestAsync(RequireIndex(request)).ConfigureAwait(false);
                    controllersDirty = true;
                    ThrowIfFailed(result);
                    return null;
                }

                case "joycon.setHold":
                {
                    int index = RequireIndex(request);
                    string hold = RequireString(request, "hold");
                    if (!ZimaProtocol.TryParseHold(hold, out _))
                    {
                        throw new ZimaException("badvalue", "'hold' must be Vertical or Horizontal.");
                    }

                    JoyConRequestResult result = await Task.Run(() => service.SetJoyConHold(index, hold)).ConfigureAwait(false);
                    controllersDirty = true;
                    ThrowIfFailed(result);
                    return null;
                }

                case "log.export":
                {
                    string path = RequireString(request, "path");
                    await Task.Run(() => ExportLog(path)).ConfigureAwait(false);
                    return null;
                }

                default:
                    throw new ZimaException("unknown", $"Unknown message type '{type}'.");
            }
        }

        private async Task<JsonObject> AutoRulesAsync()
        {
            JsonArray rules = new();
            foreach (AutoProfileEntity rule in await host.GetAutoProfilesAsync().ConfigureAwait(false))
            {
                rules.Add(ZimaProtocol.BuildAutoRule(rule));
            }

            return new JsonObject { ["rules"] = rules };
        }

        private void SetDeviceSupport(ControllerSupportFamily family, bool enabled)
        {
            Global.DeviceOptions.SetManualSupport(family, enabled);
            if (!Global.Save())
            {
                throw new ZimaException("failed", "Settings could not be saved.");
            }

            // Pick up an already connected controller without replugging it.
            if (enabled && service.running)
            {
                service.RefreshGameCubeBluetoothSupport();
                host.Hotplug.QueueHotplugScan(queueBehindActiveScan: true);
            }
        }

        private static void ThrowIfFailed(JoyConRequestResult result)
        {
            if (!result.Succeeded) throw new ZimaException(result.Code, result.Message, result.Candidates);
        }

        private static void DisconnectController(DS4Device device)
        {
            // Same rule as CompositeDeviceModel.RequestDisconnect.
            if (!device.Synced || device.Charging)
            {
                throw new ZimaException("unsupported", "The controller cannot be disconnected right now.");
            }

            if (device.ConnectionType == ConnectionType.BT)
            {
                device.queueEvent(() => device.DisconnectBT(callRemoval: true));
            }
            else if (device.ConnectionType == ConnectionType.SONYWA)
            {
                device.DisconnectDongle();
            }
            else
            {
                throw new ZimaException("unsupported", "Only wireless controllers can be disconnected.");
            }
        }

        // The controller at the index, plus the other Joy-Con of a joined pair.
        private List<DS4Device> GyroTargets(int index)
        {
            List<DS4Device> targets = new();
            DS4Device device = service.DS4Controllers[index];
            if (device == null || device.IsRemoving) return targets;
            if (device is DS4Windows.InputDevices.JoyConDevice { ProfileConnection: { } connection } &&
                LegacyJoyConProfileUiActions.TryResetGyroCalibration(connection, targets.Add))
            {
                return targets;
            }

            targets.Add(device);
            int partner = device.JointDeviceSlotNumber;
            if ((uint)partner < (uint)service.DS4Controllers.Length &&
                service.DS4Controllers[partner] is { } other && !ReferenceEquals(other, device))
            {
                targets.Add(other);
            }

            return targets;
        }

        private void Identify(int index, DS4Device device)
        {
            Task flash = Task.Run(async () =>
            {
                // Joy-Cons also blink their player lights, then restore them.
                Task lights = service.FlashJoyConPlayerLightsAsync(device);
                service.setRumble(0xFF, 0xFF, index);
                await Task.Delay(300).ConfigureAwait(false);
                service.setRumble(0, 0, index);
                if (lights != null) await lights.ConfigureAwait(false);
            });
            Util.LogAssistBackgroundTask(flash);
        }

        private void ExportLog(string path)
        {
            if (!Path.IsPathFullyQualified(path))
            {
                throw new ZimaException("badpath", "Log export needs an absolute path.");
            }

            string text;
            try
            {
                NLog.LogManager.Flush(TimeSpan.FromSeconds(2));
                string logFile = Path.Combine(App.LogDirectory, "ds4windows_log.txt");
                using FileStream stream = new(logFile, FileMode.Open, FileAccess.Read,
                    FileShare.ReadWrite | FileShare.Delete);
                using StreamReader reader = new(stream, Encoding.UTF8);
                text = reader.ReadToEnd();
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                // Fall back to the in-memory tail the UI already shows.
                text = string.Join("\n", SnapshotLogRing().Select(l =>
                    $"{l.Time:o}|{ZimaProtocol.LevelName(l.Warning).ToUpperInvariant()}|{l.Message}"));
            }

            try
            {
                File.WriteAllText(path, text, new UTF8Encoding(false));
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                throw new ZimaException("io", ex.Message);
            }
        }

        private JsonObject SetSlot(JsonObject request)
        {
            if (!TryInt(request["slot"], out int slotNumber))
            {
                throw new ZimaException("badrequest", "Missing 'slot'.");
            }

            OutSlotDevice[] slots = service.OutputslotMan.OutputSlots;
            if (slotNumber < 1 || slotNumber > slots.Length)
            {
                throw new ZimaException("badslot", "Slot out of range.");
            }

            string typeName = RequireString(request, "type");
            if (!ZimaProtocol.TryParseOutputType(typeName, out OutContType outputType))
            {
                throw new ZimaException("badvalue", $"Unknown output type '{typeName}'.");
            }

            bool permanent = request["permanent"] is JsonValue pv && pv.TryGetValue(out bool p) && p;
            OutSlotDevice slot = slots[slotNumber - 1];
            bool bound = slot.CurrentInputBound == OutSlotDevice.InputBound.Bound;
            bool attached = slot.CurrentAttachedStatus == OutSlotDevice.AttachedStatus.Attached;
            System.Windows.Threading.Dispatcher dispatcher = service.EventDispatcher;

            if (outputType == OutContType.None)
            {
                if (slot.CurrentReserveStatus == OutSlotDevice.ReserveStatus.Permanent)
                {
                    slot.CurrentReserveStatus = OutSlotDevice.ReserveStatus.Dynamic;
                }

                if (attached && !bound && dispatcher != null)
                {
                    dispatcher.BeginInvoke((Action)(() => service.DetachUnboundOutDev(slot)));
                }
            }
            else if (bound)
            {
                // A slot following a controller keeps its type; only the
                // reservation (permanent or dynamic) can change.
                if (outputType != slot.CurrentType)
                {
                    throw new ZimaException("busy",
                        "The slot is in use by a controller; unplug it to change its type.");
                }

                slot.CurrentReserveStatus = permanent
                    ? OutSlotDevice.ReserveStatus.Permanent
                    : OutSlotDevice.ReserveStatus.Dynamic;
            }
            else
            {
                slot.CurrentType = outputType;
                slot.CurrentReserveStatus = permanent
                    ? OutSlotDevice.ReserveStatus.Permanent
                    : OutSlotDevice.ReserveStatus.Dynamic;
                if (permanent)
                {
                    slot.PermanentType = outputType;
                }

                if (!attached && dispatcher != null)
                {
                    OutContType plug = outputType;
                    dispatcher.BeginInvoke((Action)(() => service.AttachUnboundOutDev(slot, plug)));
                }
            }

            try
            {
                OutputSlotPersist.WriteConfig(service.OutputslotMan);
            }
            catch (Exception ex)
            {
                AppLogger.LogToGui("Could not save output slots: " + ex.Message, true);
            }

            return null;
        }

        // ---- State builders ----------------------------------------------------

        private JsonObject BuildController(int index, DS4Device d, NintendoJoyConCandidate[] joyConCandidates)
        {
            OutSlotDevice[] slots = service.OutputslotMan.OutputSlots;
            int? outputSlot = null;
            string outputType = "None";
            for (int i = 0; i < slots.Length; i++)
            {
                OutSlotDevice slot = slots[i];
                if (slot.CurrentInputBound == OutSlotDevice.InputBound.Bound && slot.InputIndex == index)
                {
                    outputSlot = i + 1;
                    outputType = ZimaProtocol.OutputTypeName(slot.CurrentType);
                    break;
                }
            }

            string profile = Global.useTempProfile[index]
                ? Global.tempprofilename[index]
                : Global.ProfilePath[index];
            string color = null;
            if (d.DeviceType is DS4Windows.InputDevices.InputDeviceType.DS4 or
                DS4Windows.InputDevices.InputDeviceType.DualSense)
            {
                DS4Color c = d.LightBarColor;
                color = ZimaProtocol.ColorHex(c.red, c.green, c.blue);
            }

            JsonObject obj = new()
            {
                ["index"] = index,
                ["mac"] = d.MacAddress ?? string.Empty,
                ["name"] = d.DisplayName ?? string.Empty,
                ["kind"] = ZimaProtocol.KindFor(d.DeviceType),
                ["conn"] = ZimaProtocol.ConnectionName(d.ConnectionType),
                ["battery"] = Math.Clamp(d.Battery, 0, 100),
                ["charging"] = d.Charging,
                ["profile"] = profile ?? string.Empty,
                ["outputSlot"] = outputSlot.HasValue ? JsonValue.Create(outputSlot.Value) : null,
                ["outputType"] = outputType,
                ["exclusive"] = d.IsHidExclusive,
                ["color"] = color,
                ["pairedWith"] = null,
            };

            JoyConLinkView joyCon = service.DescribeJoyCon(index, d, joyConCandidates);
            if (joyCon != null)
            {
                if (joyCon.Linked && !joyCon.Owner)
                {
                    // The owner carries the pair's profile and virtual pad.
                    obj["profile"] = string.Empty;
                }

                obj["joyCon"] = ZimaProtocol.BuildJoyCon(joyCon);
            }

            return obj;
        }

        private JsonArray BuildControllers()
        {
            JsonArray array = new();
            DS4Device[] devices = service.DS4Controllers;
            NintendoJoyConCandidate[] joyConCandidates;
            try { joyConCandidates = service.GetNintendoJoyConPairCandidates(); }
            catch (Exception) { joyConCandidates = Array.Empty<NintendoJoyConCandidate>(); }
            for (int i = 0; i < ControlService.CURRENT_DS4_CONTROLLER_LIMIT && i < devices.Length; i++)
            {
                DS4Device device = Volatile.Read(ref devices[i]);
                if (device == null || device.IsRemoving) continue;
                try
                {
                    array.Add(BuildController(i, device, joyConCandidates));
                }
                catch (Exception)
                {
                    // A controller mid-removal can throw; it reappears in the next diff.
                }
            }

            return array;
        }

        private JsonArray BuildSlots()
        {
            JsonArray array = new();
            foreach (OutSlotDevice slot in service.OutputslotMan.OutputSlots)
            {
                bool attached = slot.CurrentAttachedStatus == OutSlotDevice.AttachedStatus.Attached;
                bool bound = slot.CurrentInputBound == OutSlotDevice.InputBound.Bound;
                array.Add(new JsonObject
                {
                    ["slot"] = slot.Index + 1,
                    ["type"] = attached ? ZimaProtocol.OutputTypeName(slot.CurrentType) : "Empty",
                    ["permanent"] = slot.CurrentReserveStatus == OutSlotDevice.ReserveStatus.Permanent,
                    ["inputIndex"] = bound ? JsonValue.Create(slot.InputIndex) : null,
                });
            }

            return array;
        }

        private static JsonArray BuildProfiles()
        {
            JsonArray array = new();
            foreach (string name in ZimaProfiles.List()) array.Add(name);
            return array;
        }

        private static JsonObject LogToJson(LogLine line)
        {
            JsonObject obj = ZimaProtocol.BuildLog(line.Time, line.Warning, line.Message);
            return obj;
        }

        private LogLine[] SnapshotLogRing()
        {
            lock (logRingLock) return logRing.ToArray();
        }

        private void SendInitialState(Session s)
        {
            JsonArray controllers = BuildControllers();
            JsonArray slots = BuildSlots();
            JsonArray profiles = BuildProfiles();
            JsonArray blocked = ZimaDeviceSupport.BuildBlocked(service.GetBlockedControllers());
            JsonObject support = ZimaDeviceSupport.BuildSupport(Global.DeviceOptions);
            lastControllers = controllers.ToJsonString() + blocked.ToJsonString();
            lastSupport = support.ToJsonString();
            lastSlots = slots.ToJsonString();
            lastProfiles = profiles.ToJsonString();
            runningDirty = false;
            Array.Clear(lastGyro);

            JsonObject snapshot = new()
            {
                ["t"] = "snapshot",
                ["controllers"] = controllers,
                ["blockedDevices"] = blocked,
                ["deviceSupport"] = support,
                ["slots"] = slots,
                ["profiles"] = profiles,
                ["settings"] = ZimaSettingsMap.Snapshot(),
                ["running"] = service.running,
            };
            s.Enqueue(s.Events, snapshot.ToJsonString());

            JsonArray lines = new();
            foreach (LogLine line in SnapshotLogRing())
            {
                JsonObject entry = LogToJson(line);
                entry.Remove("t");
                lines.Add(entry);
            }

            s.Enqueue(s.Events, new JsonObject { ["t"] = "logbatch", ["lines"] = lines }.ToJsonString());
        }

        // ---- Pump thread -------------------------------------------------------

        private void PumpLoop()
        {
            Stopwatch clock = Stopwatch.StartNew();
            long nextDiff = 0;
            long nextLink = LinkIntervalMs;
            while (!cts.IsCancellationRequested)
            {
                try
                {
                    DrainLogs();
                    Session s = Volatile.Read(ref active);
                    if (s == null || !s.Handshaken)
                    {
                        clientReady.Wait(200);
                        continue;
                    }

                    long now = clock.ElapsedMilliseconds;
                    SampleInputs(s, now);
                    if (now >= nextDiff || profilesDirty || controllersDirty)
                    {
                        controllersDirty = false;
                        nextDiff = now + DiffIntervalMs;
                        PublishChanges(s);
                        PublishGyroCalibration(s);
                    }

                    if (now >= nextLink)
                    {
                        nextLink = now + LinkIntervalMs;
                        PublishLinks(s);
                    }
                }
                catch (Exception ex)
                {
                    AppLogger.LogToGui("Zima pump error: " + ex.Message, true);
                    Thread.Sleep(250);
                }

                Thread.Sleep(InputIntervalMs);
            }
        }

        private void DrainLogs()
        {
            Session s = Volatile.Read(ref active);
            bool live = s != null && s.Handshaken;
            while (pendingLogs.TryDequeue(out LogLine line))
            {
                lock (logRingLock)
                {
                    logRing.Enqueue(line);
                    while (logRing.Count > LogRingCapacity) logRing.Dequeue();
                }

                if (live)
                {
                    s.Enqueue(s.Events, LogToJson(line).ToJsonString());
                }
            }
        }

        private void SampleInputs(Session s, long now)
        {
            for (int i = 0; i < ControlService.CURRENT_DS4_CONTROLLER_LIMIT && i < s.Subscribed.Length; i++)
            {
                if (!s.IsSubscribed(i)) continue;
                DS4Device device = service.DS4Controllers[i];
                if (device == null || device.IsRemoving) continue;

                DS4State state = service.getDS4State(i);
                if (state == null) continue;

                JsonObject message = ZimaProtocol.BuildInput(i, state, device.DeviceType);
                // Send on change; otherwise a 1 Hz heartbeat so the UI sees a live stream.
                string key = message.ToJsonString();
                if (key == lastInputKey[i] && now - lastInputSent[i] < InputHeartbeatMs) continue;
                lastInputKey[i] = key;
                lastInputSent[i] = now;
                s.Enqueue(s.Inputs, key);
            }
        }

        private void PublishChanges(Session s)
        {
            if (runningDirty)
            {
                // Running state is only carried by snapshots; resend a full one.
                SendInitialState(s);
                return;
            }

            JsonArray controllers = BuildControllers();
            JsonArray blocked = ZimaDeviceSupport.BuildBlocked(service.GetBlockedControllers());
            string controllersText = controllers.ToJsonString() + blocked.ToJsonString();
            if (controllersText != lastControllers)
            {
                lastControllers = controllersText;
                s.Enqueue(s.Events, new JsonObject
                {
                    ["t"] = "controllers",
                    ["controllers"] = controllers,
                    ["blockedDevices"] = blocked,
                }.ToJsonString());
            }

            JsonObject support = ZimaDeviceSupport.BuildSupport(Global.DeviceOptions);
            string supportText = support.ToJsonString();
            if (supportText != lastSupport)
            {
                lastSupport = supportText;
                s.Enqueue(s.Events, new JsonObject { ["t"] = "deviceSupport", ["families"] = support }.ToJsonString());
            }

            JsonArray slots = BuildSlots();
            string slotsText = slots.ToJsonString();
            if (slotsText != lastSlots)
            {
                lastSlots = slotsText;
                s.Enqueue(s.Events, new JsonObject { ["t"] = "slots", ["slots"] = slots }.ToJsonString());
            }

            profilesDirty = false;
            JsonArray profiles = BuildProfiles();
            string profilesText = profiles.ToJsonString();
            if (profilesText != lastProfiles)
            {
                lastProfiles = profilesText;
                s.Enqueue(s.Events, new JsonObject { ["t"] = "profiles", ["profiles"] = profiles }.ToJsonString());
            }
        }

        private void PublishGyroCalibration(Session s)
        {
            for (int i = 0; i < ControlService.CURRENT_DS4_CONTROLLER_LIMIT && i < lastGyro.Length; i++)
            {
                List<DS4Device> targets = GyroTargets(i);
                if (targets.Count == 0)
                {
                    lastGyro[i] = null;
                    continue;
                }

                JsonObject message = ZimaProtocol.BuildGyroCalibration(i,
                    ZimaProtocol.CombineGyroCalibration(targets.Select(t => t.GyroCalibrationStatus)));
                string text = message.ToJsonString();
                // A controller that was never calibrated by hand says nothing.
                if (text == lastGyro[i] || (lastGyro[i] == null && (string)message["state"] == "idle")) continue;
                lastGyro[i] = text;
                s.Enqueue(s.Events, text);
            }
        }

        private void PublishLinks(Session s)
        {
            DateTime cutoff = DateTime.UtcNow - TimeSpan.FromHours(1);
            for (int i = 0; i < ControlService.CURRENT_DS4_CONTROLLER_LIMIT; i++)
            {
                DS4Device device = service.DS4Controllers[i];
                if (device == null || device.IsRemoving) continue;

                int dropCount;
                lock (dropLock)
                {
                    Queue<DateTime> queue = drops[i];
                    while (queue.Count > 0 && queue.Peek() < cutoff) queue.Dequeue();
                    dropCount = queue.Count;
                }

                s.Enqueue(s.Events, new JsonObject
                {
                    ["t"] = "link",
                    ["index"] = i,
                    ["latencyMs"] = Math.Round(device.Latency, 2),
                    ["dropsLastHour"] = dropCount,
                }.ToJsonString());
            }
        }
    }
}
