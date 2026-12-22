using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Threading.Tasks;
using DS4Windows;
using Microsoft.Win32;

namespace DS4WinWPF.DS4Control.Zima
{
    /// <summary>
    /// User-facing global settings exposed over the Zima pipe as a flat
    /// key -> bool|number|string object. Each entry reads and writes through
    /// the same Global properties the WPF settings page binds to, and a
    /// successful change is persisted with <see cref="Global.Save"/>.
    /// </summary>
    internal static class ZimaSettingsMap
    {
        private enum Kind { Bool, Int, String }

        private sealed class Entry
        {
            internal Kind Kind;
            internal Func<object> Get;
            internal Func<ControlService, object, bool> Set;
            // True when the change only takes effect after the service restarts
            // (the WPF page restarts the service for these automatically).
            internal bool RestartsService;
            internal int Min = int.MinValue;
            internal int Max = int.MaxValue;
            // Saved through Global.Save() after Set. Startup registration is
            // stored outside the settings file and sets this to false.
            internal bool SaveSettings = true;
        }

        private static Entry B(Func<bool> get, Action<bool> set, bool restart = false) => new()
        {
            Kind = Kind.Bool,
            Get = () => get(),
            Set = (_, v) => { set((bool)v); return true; },
            RestartsService = restart,
        };

        private static Entry I(Func<int> get, Action<int> set, int min, int max) => new()
        {
            Kind = Kind.Int,
            Get = () => get(),
            Set = (_, v) => { set((int)v); return true; },
            Min = min,
            Max = max,
        };

        private static readonly SortedDictionary<string, Entry> Entries = new(StringComparer.Ordinal)
        {
            // Hiding / exclusive access (HidHide based). Needs a service restart.
            ["useExclusiveMode"] = B(() => Global.UseExclusiveMode, v => Global.UseExclusiveMode = v, restart: true),
            ["keepControllersHiddenOnReconnect"] = B(() => Global.KeepControllersHiddenOnReconnect,
                v => Global.KeepControllersHiddenOnReconnect = v),
            ["reclaimSteamInput"] = new Entry
            {
                Kind = Kind.Bool,
                Get = () => Global.ReclaimSteamInput,
                Set = (_, v) =>
                {
                    bool enabled = (bool)v;
                    Global.ReclaimSteamInput = enabled;
                    // Same coupling as the WPF page: reclaiming needs hiding.
                    if (enabled) Global.UseExclusiveMode = true;
                    return true;
                },
                RestartsService = true,
            },
            ["gameBarBluetoothInputRecovery"] = B(() => Global.GameBarBluetoothInputRecovery,
                v => Global.GameBarBluetoothInputRecovery = v),

            // Updates. checkForUpdates mirrors the settings page (24 h when on).
            ["checkForUpdates"] = B(() => Global.CheckWhen > 0,
                v => Global.CheckWhen = v ? (Global.CheckWhen > 0 ? Global.CheckWhen : 24) : 0),
            ["checkUpdatesEveryHours"] = I(() => Global.CheckWhen, v => Global.CheckWhen = v, 0, 24 * 365),

            // Start with Windows (registry / task, not the settings file).
            ["launchAtStartup"] = new Entry
            {
                Kind = Kind.Bool,
                Get = ReadLaunchAtStartup,
                Set = (_, v) => SetLaunchAtStartup((bool)v),
                SaveSettings = false,
            },

            // Profiles.
            ["swipeProfiles"] = B(() => Global.SwipeProfiles, v => Global.SwipeProfiles = v),
            ["autoProfileRevertDefaultProfile"] = B(() => Global.AutoProfileRevertDefaultProfile,
                v => Global.AutoProfileRevertDefaultProfile = v),
            ["profileChangedNotification"] = B(() => Global.ProfileChangedNotification,
                v => Global.ProfileChangedNotification = v),

            // Bluetooth behaviour.
            ["disconnectBtAtStop"] = B(() => Global.DCBTatStop, v => Global.DCBTatStop = v),
            ["btIdleShutdownUseGlobal"] = B(
                () => Global.DeviceOptions.BluetoothIdleShutdown.UseGlobal,
                v => Global.DeviceOptions.BluetoothIdleShutdown =
                    Global.DeviceOptions.BluetoothIdleShutdown with { UseGlobal = v }),
            ["btIdleShutdownMinutes"] = I(
                () => Global.DeviceOptions.BluetoothIdleShutdown.Minutes,
                v => Global.DeviceOptions.BluetoothIdleShutdown =
                    Global.DeviceOptions.BluetoothIdleShutdown with { Minutes = v },
                0, BluetoothIdleShutdownPreference.MaximumMinutes),
            ["quickCharge"] = B(() => Global.QuickCharge, v => Global.QuickCharge = v),
            ["flashWhenLate"] = B(() => Global.FlashWhenLate, v => Global.FlashWhenLate = v),
            ["flashWhenLateAt"] = I(() => Global.FlashWhenLateAt, v => Global.FlashWhenLateAt = v, 0, 1000),

            // Joy-Con pairing: "auto" joins L+R by itself (saved pairs first),
            // "manual" only on explicit link requests and gestures. Explicit
            // link/unlink works in both modes.
            ["joyConPairing"] = new Entry
            {
                Kind = Kind.String,
                Get = () => ZimaProtocol.JoyConPairingName(Global.DeviceOptions.JoyConDeviceOpts.AutomaticPairing),
                Set = (service, v) =>
                {
                    if (!ZimaProtocol.TryParseJoyConPairing((string)v, out bool automatic))
                    {
                        throw new ZimaException("badvalue", "'joyConPairing' must be \"auto\" or \"manual\".");
                    }

                    Global.DeviceOptions.JoyConDeviceOpts.AutomaticPairing = automatic;
                    if (automatic && service != null && service.running)
                    {
                        Util.LogAssistBackgroundTask(service.ReconcileAutomaticNintendoJoyConPairsAsync().AsTask());
                    }

                    return true;
                },
            },

            // Notifications: 0 off, 1 warnings only, 2 all.
            ["notifications"] = I(() => Global.Notifications, v => Global.Notifications = v, 0, 2),

            // Diagnostics.
            ["logRetentionDays"] = new Entry
            {
                Kind = Kind.Int,
                Get = () => Global.LogRetentionDays,
                Set = (_, v) =>
                {
                    Global.LogRetentionDays = (int)v;
                    App.ApplyLogRetention();
                    return true;
                },
                Min = 0,
                Max = 3650,
            },
            ["verboseStartupLogging"] = B(() => Global.VerboseStartupLogging, v => Global.VerboseStartupLogging = v),
            ["viiperDebugLogging"] = B(() => Global.ViiperDebugLogging, v => Global.ViiperDebugLogging = v),
        };

        internal static IEnumerable<string> Keys => Entries.Keys;

        /// <summary>Builds the flat Settings object for snapshots.</summary>
        internal static JsonObject Snapshot()
        {
            JsonObject result = new();
            foreach (KeyValuePair<string, Entry> pair in Entries)
            {
                try
                {
                    object value = pair.Value.Get();
                    result[pair.Key] = value switch
                    {
                        bool b => JsonValue.Create(b),
                        int i => JsonValue.Create(i),
                        string s => JsonValue.Create(s),
                        _ => null,
                    };
                }
                catch (Exception)
                {
                    // One unreadable setting must not break the snapshot.
                }
            }

            return result;
        }

        /// <summary>
        /// Applies <paramref name="value"/> to <paramref name="key"/>.
        /// Throws <see cref="ZimaException"/> with code badkey, badvalue or failed.
        /// </summary>
        internal static void Set(ControlService service, string key, JsonNode value)
        {
            if (key == null || !Entries.TryGetValue(key, out Entry entry))
            {
                throw new ZimaException("badkey", $"Unknown setting '{key}'.");
            }

            object typed = Coerce(entry, value, key);
            object previous = null;
            try { previous = entry.Get(); } catch (Exception) { }

            bool changed;
            try
            {
                changed = !Equals(previous, typed);
                if (!changed) return;
                if (!entry.Set(service, typed))
                {
                    throw new ZimaException("failed", $"Setting '{key}' could not be changed.");
                }
            }
            catch (ZimaException) { throw; }
            catch (Exception ex)
            {
                throw new ZimaException("failed", ex.Message);
            }

            if (entry.SaveSettings && !Global.Save())
            {
                throw new ZimaException("failed", "Settings could not be saved.");
            }

            if (entry.RestartsService && service != null && service.running)
            {
                RestartService(service);
            }
        }

        private static object Coerce(Entry entry, JsonNode node, string key)
        {
            try
            {
                switch (entry.Kind)
                {
                    case Kind.Bool:
                        if (node is JsonValue bv && bv.TryGetValue(out bool b)) return b;
                        break;
                    case Kind.Int:
                        if (node is JsonValue iv && iv.TryGetValue(out int i))
                        {
                            if (i < entry.Min || i > entry.Max)
                            {
                                throw new ZimaException("badvalue",
                                    $"'{key}' must be between {entry.Min} and {entry.Max}.");
                            }

                            return i;
                        }

                        break;
                    case Kind.String:
                        if (node is JsonValue sv && sv.TryGetValue(out string s)) return s;
                        break;
                }
            }
            catch (InvalidOperationException) { }
            catch (FormatException) { }

            throw new ZimaException("badvalue", $"Wrong value type for '{key}'.");
        }

        private static void RestartService(ControlService service)
        {
            Task restart = Task.Run(() =>
            {
                service.Stop();
                service.Start();
            });
            Util.LogAssistBackgroundTask(restart);
        }

        // Starting with Windows means starting DS4 Zima, which starts the core.
        // A per-user Run value needs no elevation.
        private const string RunKeyPath = @"Software\Microsoft\Windows\CurrentVersion\Run";
        private const string RunValueName = "DS4Zima";

        internal static string StartupCommand(string coreRoot) =>
            "\"" + Path.GetFullPath(Path.Combine(coreRoot, "..", "DS4Zima.exe")) + "\" --tray";

        private static object ReadLaunchAtStartup()
        {
            using RegistryKey key = Registry.CurrentUser.OpenSubKey(RunKeyPath);
            return string.Equals(key?.GetValue(RunValueName) as string,
                StartupCommand(ApplicationPaths.PackageRoot), StringComparison.OrdinalIgnoreCase);
        }

        private static bool SetLaunchAtStartup(bool enabled)
        {
            using RegistryKey key = Registry.CurrentUser.CreateSubKey(RunKeyPath);
            if (!enabled)
            {
                key.DeleteValue(RunValueName, throwOnMissingValue: false);
                return true;
            }

            if (!File.Exists(Path.Combine(ApplicationPaths.PackageRoot, "..", "DS4Zima.exe")))
            {
                throw new ZimaException("failed", "DS4Zima.exe was not found above the core folder.");
            }

            key.SetValue(RunValueName, StartupCommand(ApplicationPaths.PackageRoot));
            return true;
        }
    }
}
