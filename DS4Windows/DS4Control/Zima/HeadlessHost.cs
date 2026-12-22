using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Management;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Interop;
using System.Windows.Threading;
using DS4Windows;
using DS4WinWPF.DS4Forms;
using NonFormTimer = System.Timers.Timer;

namespace DS4WinWPF.DS4Control.Zima
{
    /// <summary>
    /// Runs everything the WPF MainWindow normally does to keep the controller
    /// service alive, with no window and no tray icon:
    /// <list type="bullet">
    /// <item>a hidden message-only window that receives WM_DEVICECHANGE (HID
    /// device-interface notification) and feeds the shared
    /// <see cref="HotplugCoordinator"/>;</item>
    /// <item>the bounded hot-plug recovery poll when no controller is managed;</item>
    /// <item>WMI power suspend/resume handling (stop on suspend, restart on resume);</item>
    /// <item>the first service start after the startup prerequisites check;</item>
    /// <item>touchpad-swipe profile switching and the auto-profile watcher;</item>
    /// <item>the keyboard special-action hook.</item>
    /// </list>
    /// Create and <see cref="Initialize"/> it on the WPF dispatcher thread.
    /// </summary>
    internal sealed class HeadlessHost : IDisposable
    {
        private const int POWER_RESUME = 7;
        private const int POWER_SUSPEND = 4;
        private const int WM_DEVICECHANGE = 0x0219;
        private static readonly IntPtr HWND_MESSAGE = new IntPtr(-3);

        private readonly ControlService service;
        private readonly ArgumentParser parser;
        private readonly Dispatcher dispatcher;
        private readonly HotplugCoordinator hotplug;

        private HwndSource messageWindow;
        private IntPtr deviceNotification = IntPtr.Zero;
        private bool disposed;

        // Power lifecycle (same policy object the WPF window uses).
        private ManagementEventWatcher managementEvWatcher;
        private readonly object powerTransitionLock = new();
        private readonly PowerLifecyclePolicy powerLifecycle = new();
        private CancellationTokenSource powerResumeCancellation;

        // Swipe-to-switch-profile and auto profiles.
        private NonFormTimer hotkeysTimer;
        private readonly object hotkeysTimerLock = new();
        private bool hotkeysTimerEnabled;
        private bool hotkeysTimerSubscribed;
        private NonFormTimer autoProfilesTimer;
        private readonly object autoProfilesTimerLock = new();
        private bool autoProfilesTimerSubscribed;
        private int autoProfilesTimerTickActive;
        private AutoProfileHolder autoProfileHolder;
        private AutoProfileChecker autoProfileChecker;
        private bool keyboardInputStarted;

        internal HeadlessHost(ControlService service, ArgumentParser parser)
        {
            this.service = service ?? throw new ArgumentNullException(nameof(service));
            this.parser = parser ?? throw new ArgumentNullException(nameof(parser));
            dispatcher = Dispatcher.CurrentDispatcher;
            hotplug = new HotplugCoordinator(() => this.service);
        }

        /// <summary>Raised when the host cannot continue (e.g. device notification registration failed).</summary>
        internal event Action<string> FatalError;

        internal HotplugCoordinator Hotplug => hotplug;

        /// <summary>
        /// Creates the message-only window, registers for HID device
        /// notifications and hooks service events. Must run on the dispatcher thread.
        /// </summary>
        internal void Initialize()
        {
            HwndSourceParameters parameters = new("DS4ZimaHeadlessMessageWindow")
            {
                ParentWindow = HWND_MESSAGE,
                WindowStyle = 0,
                Width = 0,
                Height = 0,
            };
            messageWindow = new HwndSource(parameters);
            messageWindow.AddHook(WndProc);

            Guid hidGuid = new Guid();
            NativeMethods.HidD_GetHidGuid(ref hidGuid);
            if (!Util.RegisterNotify(messageWindow.Handle, hidGuid, ref deviceNotification))
            {
                string error = "Could not register for HID device notifications (error " +
                    Marshal.GetLastWin32Error() + "). Controller hot-plug is unavailable.";
                AppLogger.LogToGui(error, true);
                FatalError?.Invoke(error);
            }

            KeyboardSpecialActionInput.Start();
            keyboardInputStarted = true;

            autoProfileHolder = new AutoProfileHolder();
            autoProfileChecker = new AutoProfileChecker(autoProfileHolder);
            autoProfileChecker.RequestServiceChange += AutoProfileChecker_RequestServiceChange;
            autoProfileHolder.AutoProfileColl.CollectionChanged += (_, _) => CheckAutoProfileStatus();

            hotkeysTimer = new NonFormTimer { Interval = 20, AutoReset = false };
            autoProfilesTimer = new NonFormTimer { Interval = 1000, AutoReset = false };

            service.ServiceStarted += Service_ServiceStarted;
            service.RunningChanged += Service_RunningChanged;
            service.HotplugController += Service_ControllerAdded;
            service.RemovedController += Service_ControllerRemoved;
            service.ControllerSupportDetected += Service_ControllerSupportDetected;

            SetupPowerEvents();
        }

        /// <summary>
        /// Performs the first service start (what MainWindow.LateChecks does) on
        /// a worker thread. <paramref name="prerequisitesReady"/> is the result of
        /// the VIIPER / USB-IP startup check done by the app before this call.
        /// </summary>
        internal void Start(bool prerequisitesReady)
        {
            if (!prerequisitesReady)
            {
                AppLogger.LogToGui(
                    "Controller prerequisites (VIIPER / USB-IP) are not ready; the service was not started automatically.",
                    true);
                return;
            }

            if (parser.Stop)
            {
                return;
            }

            Task startTask = Task.Run(() =>
            {
                ControlService.StartupDiag("rootHub.Start begin from HeadlessHost");
                service.Start();
                ControlService.StartupDiag("rootHub.Start end from HeadlessHost");
            });
            Util.LogAssistBackgroundTask(startTask);
        }

        /// <summary>Starts or stops the service on a worker thread (pipe requests).</summary>
        internal Task StartServiceAsync() => Task.Run(() =>
        {
            if (!service.running) service.Start();
        });

        internal Task StopServiceAsync() => Task.Run(() =>
        {
            if (service.running) service.Stop(immediateUnplug: true);
        });

        internal Task RestartServiceAsync() => Task.Run(() =>
        {
            if (service.running) service.Stop(immediateUnplug: true);
            service.Start();
        });

        private IntPtr WndProc(IntPtr hwnd, int msg, IntPtr wParam, IntPtr lParam,
            ref bool handled)
        {
            if (msg == WM_DEVICECHANGE)
            {
                hotplug.HandleDeviceChange(wParam.ToInt32());
            }

            return IntPtr.Zero;
        }

        private void Service_ServiceStarted(object sender, EventArgs e)
        {
            if (Global.SwipeProfiles)
            {
                ChangeHotkeysStatus(true);
            }

            CheckAutoProfileStatus();

            if (!hotplug.HasManagedInputController())
            {
                hotplug.StartBoundedHotplugRecovery();
            }
        }

        private void Service_RunningChanged(object sender, EventArgs e)
        {
            if (!service.running)
            {
                hotplug.CancelBoundedHotplugRecovery();
            }
        }

        private void Service_ControllerAdded(ControlService sender, DS4Device device, int index)
        {
            hotplug.CancelBoundedHotplugRecovery();
        }

        // Keep an automatic enable across restarts, as the window does.
        private void Service_ControllerSupportDetected(ControllerSupportFamily family, string name,
            bool automaticallyEnabled)
        {
            if (!automaticallyEnabled) return;
            dispatcher.InvokeAsync(() =>
            {
                if (!Global.Save())
                {
                    AppLogger.LogToGui("Controller support settings could not be saved.", true);
                }

                if (family == ControllerSupportFamily.GameCube)
                {
                    service.RefreshGameCubeBluetoothSupport();
                }
            });
        }

        private void Service_ControllerRemoved(ControlService sender, DS4Device device, int index)
        {
            if (service.running && !hotplug.HasManagedInputController())
            {
                hotplug.StartBoundedHotplugRecovery();
            }
        }

        // ---- Power lifecycle (suspend / resume) --------------------------------

        private void SetupPowerEvents()
        {
            bool wmiConnected = false;
            WqlEventQuery query = new WqlEventQuery { EventClassName = "Win32_PowerManagementEvent" };
            ManagementScope scope = new ManagementScope("root\\CIMV2");

            try
            {
                scope.Connect();
            }
            catch (COMException) { }
            catch (ManagementException) { }

            if (scope.IsConnected)
            {
                wmiConnected = true;
                managementEvWatcher = new ManagementEventWatcher(scope, query);
                managementEvWatcher.EventArrived += PowerEventArrive;
                try
                {
                    managementEvWatcher.Start();
                }
                catch (ManagementException) { wmiConnected = false; }
                catch (COMException) { wmiConnected = false; }
            }

            if (!wmiConnected)
            {
                AppLogger.LogToGui(
                    "Could not connect to Windows Management Instrumentation service. Suspend support not enabled.",
                    true);
            }
        }

        private void PowerEventArrive(object sender, EventArrivedEventArgs e)
        {
            try
            {
                short evType = Convert.ToInt16(e?.NewEvent?.GetPropertyValue("EventType"));
                switch (evType)
                {
                    case POWER_RESUME:
                        HandlePowerResume();
                        break;
                    case POWER_SUSPEND:
                        HandlePowerSuspend();
                        break;
                }
            }
            catch (Exception ex)
            {
                LogPowerTransitionFailure("processing a Windows power event", ex);
            }
        }

        private void HandlePowerSuspend()
        {
            lock (powerTransitionLock)
            {
                PowerSuspendTransition transition = powerLifecycle.Suspend(service.running);
                if (!transition.Accepted)
                {
                    return;
                }

                powerResumeCancellation?.Cancel();
                powerResumeCancellation?.Dispose();
                powerResumeCancellation = null;
                DS4LightBar.shuttingdown = true;

                service.suspending = true;
                if (!transition.StopService)
                {
                    return;
                }

                try
                {
                    service.Stop(immediateUnplug: true);
                }
                catch (Exception ex)
                {
                    LogPowerTransitionFailure("stopping the controller service for suspend", ex);
                }
            }
        }

        private void HandlePowerResume()
        {
            Task resumeTask = null;
            lock (powerTransitionLock)
            {
                DS4LightBar.shuttingdown = false;
                service.suspending = false;

                PowerResumeTransition transition = powerLifecycle.Resume();
                if (!transition.Accepted || !transition.RestartService)
                {
                    return;
                }

                powerResumeCancellation?.Cancel();
                powerResumeCancellation?.Dispose();
                powerResumeCancellation = new CancellationTokenSource();
                resumeTask = ResumeServiceAfterPowerTransitionAsync(
                    transition.Generation, powerResumeCancellation.Token);
            }

            if (resumeTask != null) Util.LogAssistBackgroundTask(resumeTask);
        }

        private async Task ResumeServiceAfterPowerTransitionAsync(long generation,
            CancellationToken token)
        {
            try
            {
                // Allow the Bluetooth/HID stacks to recreate their handles after
                // hibernation before controller enumeration begins.
                await Task.Delay(5000, token).ConfigureAwait(false);
                lock (powerTransitionLock)
                {
                    if (token.IsCancellationRequested ||
                        !powerLifecycle.IsCurrent(generation) ||
                        service.suspending || service.running)
                    {
                        return;
                    }

                    service.LogDebug(DS4WinWPF.Translations.Strings.WakeupFromSuspend);
                    service.Start();
                }
            }
            catch (OperationCanceledException) when (token.IsCancellationRequested)
            {
                // A new suspend or application shutdown superseded this resume.
            }
            catch (Exception ex)
            {
                LogPowerTransitionFailure("restarting the controller service after resume", ex);
            }
        }

        private void LogPowerTransitionFailure(string operation, Exception ex)
        {
            try
            {
                service.LogDebug($"Power lifecycle error while {operation}: {ex}", true);
            }
            catch { }
        }

        // ---- Swipe profiles ----------------------------------------------------

        private void ChangeHotkeysStatus(bool state)
        {
            lock (hotkeysTimerLock)
            {
                hotkeysTimerEnabled = state;
                if (state)
                {
                    if (!hotkeysTimerSubscribed)
                    {
                        hotkeysTimer.Elapsed += HotkeysTimer_Elapsed;
                        hotkeysTimerSubscribed = true;
                    }

                    hotkeysTimer.Start();
                }
                else
                {
                    hotkeysTimer.Stop();
                    if (hotkeysTimerSubscribed)
                    {
                        hotkeysTimer.Elapsed -= HotkeysTimer_Elapsed;
                        hotkeysTimerSubscribed = false;
                    }
                }
            }
        }

        private void HotkeysTimer_Elapsed(object sender, System.Timers.ElapsedEventArgs e)
        {
            lock (hotkeysTimerLock)
            {
                if (!hotkeysTimerEnabled)
                {
                    return;
                }

                hotkeysTimer.Stop();
            }

            try
            {
                ProcessProfileSwipeHotkeys();
            }
            catch (Exception exception)
            {
                AppLogger.LogToGui(
                    $"Swipe profile switch recovered after an error: {exception.Message}", true);
            }
            finally
            {
                lock (hotkeysTimerLock)
                {
                    if (hotkeysTimerEnabled)
                    {
                        hotkeysTimer.Start();
                    }
                }
            }
        }

        private void ProcessProfileSwipeHotkeys()
        {
            if (!Global.SwipeProfiles)
            {
                return;
            }

            for (int i = 0; i < ControlService.CURRENT_DS4_CONTROLLER_LIMIT; i++)
            {
                DS4Device device = service.DS4Controllers[i];
                if (device == null || device.IsRemoving)
                {
                    continue;
                }

                string slide = service.TouchpadSlide(i);
                if (!ProfileSwipePolicy.CanSwipe(i))
                {
                    // Auto Profiles and held actions own their temporary profile.
                    continue;
                }

                bool forward;
                if (slide == "left") forward = false;
                else if (slide == "right") forward = true;
                else continue;

                string target = ComputeSwipeProfile(Global.ProfilePath[i], forward);
                if (target != null && target != Global.ProfilePath[i])
                {
                    ZimaProfiles.ApplyToController(service, i, target);
                }
            }
        }

        /// <summary>
        /// Same selection rule as the window: honour the swipe allow-list, cycle
        /// through every profile when it is empty or matches nothing.
        /// </summary>
        internal static string ComputeSwipeProfile(string current, bool forward)
        {
            string[] profiles = ZimaProfiles.List();
            if (profiles.Length == 0)
            {
                return null;
            }

            List<string> allowList = Global.SwipeProfileList;
            List<int> allowed = new();
            if (allowList != null && allowList.Count > 0)
            {
                for (int i = 0; i < profiles.Length; i++)
                {
                    if (allowList.Contains(profiles[i])) allowed.Add(i);
                }
            }

            if (allowed.Count == 0)
            {
                for (int i = 0; i < profiles.Length; i++) allowed.Add(i);
            }

            int currentIndex = Array.IndexOf(profiles, current);
            int pos = allowed.IndexOf(currentIndex);
            if (pos < 0)
            {
                if (forward)
                {
                    foreach (int idx in allowed)
                    {
                        if (idx > currentIndex) return profiles[idx];
                    }

                    return profiles[allowed[0]];
                }

                for (int k = allowed.Count - 1; k >= 0; k--)
                {
                    if (allowed[k] < currentIndex) return profiles[allowed[k]];
                }

                return profiles[allowed[allowed.Count - 1]];
            }

            pos = forward ? (pos + 1) % allowed.Count
                : (pos - 1 + allowed.Count) % allowed.Count;
            return profiles[allowed[pos]];
        }

        // ---- Auto profiles -----------------------------------------------------

        private void AutoProfileChecker_RequestServiceChange(AutoProfileChecker sender, bool state)
        {
            if (service.running == state)
            {
                return;
            }

            Task change = state ? StartServiceAsync() : StopServiceAsync();
            Util.LogAssistBackgroundTask(change);
        }

        /// <summary>A copy of the rules, read on the thread that owns them.</summary>
        internal Task<AutoProfileEntity[]> GetAutoProfilesAsync() =>
            dispatcher.InvokeAsync(() => autoProfileHolder.AutoProfileColl.ToArray()).Task;

        /// <summary>Replaces and saves the rules. False when the file could not be written.</summary>
        internal async Task<bool> SetAutoProfilesAsync(IReadOnlyList<AutoProfileEntity> rules)
        {
            bool saved = await dispatcher.InvokeAsync(() => ReplaceAutoProfiles(rules)).Task.ConfigureAwait(false);
            // With no rules left the watcher stops; run it once more so a
            // profile it switched to is reverted.
            if (saved && rules.Count == 0 && Interlocked.Exchange(ref autoProfilesTimerTickActive, 1) == 0)
            {
                try { autoProfileChecker.Process(); }
                finally { Interlocked.Exchange(ref autoProfilesTimerTickActive, 0); }
            }

            return saved;
        }

        /// <summary>
        /// Follows a renamed profile in the rules; an empty
        /// <paramref name="newName"/> (deleted) leaves that controller alone.
        /// </summary>
        internal Task RetargetAutoProfilesAsync(string oldName, string newName) =>
            dispatcher.InvokeAsync(() =>
            {
                bool changed = false;
                foreach (AutoProfileEntity rule in autoProfileHolder.AutoProfileColl)
                {
                    string[] names = rule.ProfileNames;
                    for (int i = 0; i < names.Length; i++)
                    {
                        if (!string.Equals(names[i], oldName, StringComparison.OrdinalIgnoreCase)) continue;
                        names[i] = newName;
                        changed = true;
                    }
                }

                if (changed && !SaveAutoProfiles())
                {
                    AppLogger.LogToGui("Auto profiles could not be saved.", true);
                }
            }).Task;

        private bool ReplaceAutoProfiles(IReadOnlyList<AutoProfileEntity> rules)
        {
            var list = autoProfileHolder.AutoProfileColl;
            AutoProfileEntity[] before = list.ToArray();
            void Fill(IEnumerable<AutoProfileEntity> entries)
            {
                list.Clear();
                foreach (AutoProfileEntity rule in entries) list.Add(rule);
            }

            Fill(rules);
            if (SaveAutoProfiles()) return true;
            Fill(before);
            return false;
        }

        private bool SaveAutoProfiles()
        {
            try
            {
                return autoProfileHolder.Save(Path.Combine(Global.appdatapath, "Auto Profiles.xml"));
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                return false;
            }
        }

        private void CheckAutoProfileStatus()
        {
            int pathCount = autoProfileHolder.AutoProfileColl.Count;
            bool timerEnabled = autoProfileChecker.Running;
            if (pathCount > 0 && !timerEnabled)
            {
                ChangeAutoProfilesStatus(true);
            }
            else if (pathCount == 0 && timerEnabled)
            {
                ChangeAutoProfilesStatus(false);
            }
        }

        private void ChangeAutoProfilesStatus(bool state)
        {
            lock (autoProfilesTimerLock)
            {
                autoProfileChecker.Running = state;
                if (state)
                {
                    if (!autoProfilesTimerSubscribed)
                    {
                        autoProfilesTimer.Elapsed += AutoProfilesTimer_Elapsed;
                        autoProfilesTimerSubscribed = true;
                    }

                    autoProfilesTimer.Start();
                }
                else
                {
                    autoProfilesTimer.Stop();
                    if (autoProfilesTimerSubscribed)
                    {
                        autoProfilesTimer.Elapsed -= AutoProfilesTimer_Elapsed;
                        autoProfilesTimerSubscribed = false;
                    }
                }
            }
        }

        private void AutoProfilesTimer_Elapsed(object sender, System.Timers.ElapsedEventArgs e)
        {
            if (Interlocked.Exchange(ref autoProfilesTimerTickActive, 1) != 0)
            {
                return;
            }

            try
            {
                if (autoProfileChecker.Running)
                {
                    autoProfileChecker.Process();
                }
            }
            catch (Exception ex)
            {
                AppLogger.LogToGui(
                    $"Auto-Profile watcher recovered from an error: {ex.Message}", false, true);
            }
            finally
            {
                Interlocked.Exchange(ref autoProfilesTimerTickActive, 0);
                lock (autoProfilesTimerLock)
                {
                    if (autoProfileChecker.Running && autoProfilesTimerSubscribed)
                    {
                        autoProfilesTimer.Start();
                    }
                }
            }
        }

        // ---- Shutdown ----------------------------------------------------------

        /// <summary>
        /// Stops notifications, timers and power handling. Called before the
        /// service is stopped on application exit. Safe to call twice.
        /// </summary>
        internal void PrepareForShutdown()
        {
            if (disposed)
            {
                return;
            }

            disposed = true;
            hotplug.CancelBoundedHotplugRecovery();

            service.ServiceStarted -= Service_ServiceStarted;
            service.RunningChanged -= Service_RunningChanged;
            service.HotplugController -= Service_ControllerAdded;
            service.RemovedController -= Service_ControllerRemoved;
            service.ControllerSupportDetected -= Service_ControllerSupportDetected;

            lock (powerTransitionLock)
            {
                powerLifecycle.Close();
                powerResumeCancellation?.Cancel();
                powerResumeCancellation?.Dispose();
                powerResumeCancellation = null;

                if (managementEvWatcher != null)
                {
                    try { managementEvWatcher.Stop(); }
                    catch (ManagementException) { }
                    catch (COMException) { }
                    managementEvWatcher.EventArrived -= PowerEventArrive;
                    managementEvWatcher.Dispose();
                    managementEvWatcher = null;
                }
            }

            ChangeHotkeysStatus(false);
            if (autoProfileChecker != null) ChangeAutoProfilesStatus(false);

            if (keyboardInputStarted)
            {
                keyboardInputStarted = false;
                try { KeyboardSpecialActionInput.Stop(); }
                catch (Exception) { }
            }

            if (deviceNotification != IntPtr.Zero)
            {
                try { Util.UnregisterNotify(deviceNotification); }
                catch (Exception) { }
                deviceNotification = IntPtr.Zero;
            }

            try { messageWindow?.Dispose(); }
            catch (Exception) { }
            messageWindow = null;
        }

        public void Dispose() => PrepareForShutdown();
    }
}
