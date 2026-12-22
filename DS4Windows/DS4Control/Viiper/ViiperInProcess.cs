/*
DS4Windows
Copyright (C) 2026 hbashton
SPDX-License-Identifier: GPL-3.0-or-later
*/

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Threading;

namespace DS4Windows
{
    /// <summary>
    /// DS4 Zima runs VIIPER inside the core: DS4ZimaViiper.dll, built from the
    /// pinned VIIPER source (extras/viiper-inproc). Other builds run viiper.exe.
    /// The TCP API and USB/IP server are the same either way.
    /// </summary>
    internal static class ViiperInProcess
    {
        internal const string LibraryName = "DS4ZimaViiper.dll";

        internal static bool Enabled { get; } = typeof(ViiperInProcess).Assembly
            .GetCustomAttributes<AssemblyMetadataAttribute>()
            .Any(a => a.Key == "ViiperInProcess" && a.Value == "true");

        internal static string LibraryPath => Path.Combine(AppContext.BaseDirectory, LibraryName);

        // Go libraries cannot be unloaded, so it is loaded once per process.
        private static readonly Lazy<NativeViiperLibrary> library =
            new(() => new NativeViiperLibrary(LibraryPath));

        /// <summary>
        /// The server stopped by itself after it was ready. The core has no
        /// controller output without it and should exit; the UI restarts it.
        /// </summary>
        internal static event Action<string> Fatal;

        internal static void ReportFatal(string message) => Fatal?.Invoke(message);

        internal static InProcessViiperHost CreateHost() =>
            new(() => library.Value, LibraryPath, new PortableBrokerProcessHost(), ReportFatal);
    }

    /// <summary>The exports of DS4ZimaViiper.dll.</summary>
    internal interface IViiperLibrary
    {
        int Start(string argumentsJson);
        int Stop(int timeoutMilliseconds);
        /// <summary>-1 while running, otherwise how the server ended.</summary>
        int Status();
        /// <summary>Blocks until the server ends.</summary>
        int Wait();
        string LastError();
    }

    internal sealed class NativeViiperLibrary : IViiperLibrary
    {
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate void LogCallback(int level, IntPtr utf8);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate void SetLogExport(LogCallback callback);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate int StartExport([MarshalAs(UnmanagedType.LPUTF8Str)] string argumentsJson);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate int StopExport(int timeoutMilliseconds);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate int StatusExport();
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate int LastErrorExport(byte[] buffer, int size);

        private readonly StartExport start;
        private readonly StopExport stop;
        private readonly StatusExport status, wait;
        private readonly LastErrorExport lastError;
        private readonly LogCallback log; // kept alive for the library

        internal NativeViiperLibrary(string path)
        {
            IntPtr module = NativeLibrary.Load(path);
            T Export<T>(string name) where T : Delegate =>
                Marshal.GetDelegateForFunctionPointer<T>(NativeLibrary.GetExport(module, name));
            start = Export<StartExport>("ViiperStart");
            stop = Export<StopExport>("ViiperStop");
            status = Export<StatusExport>("ViiperStatus");
            wait = Export<StatusExport>("ViiperWait");
            lastError = Export<LastErrorExport>("ViiperLastError");
            log = WriteLog;
            Export<SetLogExport>("ViiperSetLog")(log);
        }

        private static void WriteLog(int level, IntPtr utf8)
        {
            try
            {
                string message = "VIIPER: " + Marshal.PtrToStringUTF8(utf8);
                NLog.Logger logger = NLog.LogManager.GetCurrentClassLogger();
                if (level >= 8) logger.Error(message);
                else logger.Warn(message);
            }
            catch { } // An exception must not unwind into Go.
        }

        public int Start(string argumentsJson) => start(argumentsJson);
        public int Stop(int timeoutMilliseconds) => stop(timeoutMilliseconds);
        public int Status() => status();
        public int Wait() => wait();

        public string LastError()
        {
            byte[] buffer = new byte[2048];
            int count = lastError(buffer, buffer.Length);
            return Encoding.UTF8.GetString(buffer, 0, Math.Clamp(count, 0, buffer.Length));
        }
    }

    /// <summary>
    /// The portable broker's "process" host when VIIPER is a library: the
    /// server's identity is this process plus the library's path. Real VIIPER
    /// processes are still listed, so another broker is still refused.
    /// </summary>
    internal sealed class InProcessViiperHost : IPortableBrokerProcessHost
    {
        private readonly Func<IViiperLibrary> load;
        private readonly string libraryPath;
        private readonly IPortableBrokerProcessHost processes;
        private readonly Action<string> fatal;
        private Session session;

        internal InProcessViiperHost(Func<IViiperLibrary> load, string libraryPath,
            IPortableBrokerProcessHost processes, Action<string> fatal)
        {
            this.load = load;
            this.libraryPath = libraryPath;
            this.processes = processes;
            this.fatal = fatal;
        }

        public IReadOnlyList<PortableBrokerProcessIdentity> Snapshot()
        {
            var result = new List<PortableBrokerProcessIdentity>(processes.Snapshot());
            if (session is { IsRunning: true } running)
                result.Add(new(running.ProcessId, running.StartTimeUtcTicks, libraryPath));
            return result;
        }

        public IReadOnlyList<string> ReadArguments(PortableBrokerProcessIdentity identity) =>
            processes.ReadArguments(identity);

        public void StopForRepair(PortableBrokerProcessIdentity identity, int timeoutMilliseconds) =>
            processes.StopForRepair(identity, timeoutMilliseconds);

        public IPortableBrokerProcess Start(ProcessStartInfo startInfo)
        {
            IViiperLibrary library;
            try { library = load(); }
            catch (Exception error) when (error is DllNotFoundException or BadImageFormatException or
                                          EntryPointNotFoundException)
            {
                throw new PortableBrokerStartupException("VIIPER could not be loaded from " + libraryPath + ".", error);
            }
            int result = library.Start(JsonSerializer.Serialize(startInfo.ArgumentList.ToArray()));
            if (result != 0)
                throw new PortableBrokerStartupException("VIIPER did not start: " + library.LastError());
            using Process current = Process.GetCurrentProcess();
            session = new Session(library, current.Id, current.StartTime.ToUniversalTime().Ticks, fatal);
            return session;
        }

        private sealed class Session : IPortableBrokerProcess
        {
            private readonly IViiperLibrary library;
            private readonly Action<string> fatal;
            private volatile bool stopping;

            internal Session(IViiperLibrary library, int processId, long startTimeUtcTicks, Action<string> fatal)
            {
                this.library = library;
                this.fatal = fatal;
                ProcessId = processId;
                StartTimeUtcTicks = startTimeUtcTicks;
            }

            public int ProcessId { get; }
            public long StartTimeUtcTicks { get; }
            public bool IsRunning => library.Status() == -1;
            public bool IdentityMatches => true;
            public int? ExitCode => library.Status() is var status && status >= 0 ? status : null;

            public void MarkReady()
            {
                new Thread(() =>
                {
                    int code = library.Wait();
                    if (!stopping)
                        fatal($"VIIPER stopped unexpectedly (code {code}). {library.LastError()}".TrimEnd());
                }) { IsBackground = true, Name = "VIIPER watch" }.Start();
            }

            public void StopAndWait(int timeoutMilliseconds)
            {
                stopping = true;
                if (library.Stop(timeoutMilliseconds) != 0)
                    throw new PortableBrokerStartupException("VIIPER did not stop in time.");
            }

            public void Dispose() { }
        }
    }
}
