/*
DS4Windows
Copyright (C) 2026 hbashton
SPDX-License-Identifier: GPL-3.0-or-later
*/

using System;
using System.Diagnostics;
using System.IO;
using System.Linq;

namespace DS4Windows
{
    /// <summary>
    /// The names a VIIPER broker runs under. DS4 Zima extracts its copy as
    /// DS4ZimaViiper.exe; viiper.exe is what other packages and older
    /// folders use, and is still recognized.
    /// </summary>
    internal static class ViiperBrokerNames
    {
        internal const string Zima = "DS4ZimaViiper.exe";
        internal const string Upstream = "viiper.exe";

        internal static bool IsBrokerFileName(string path)
        {
            string name = Path.GetFileName(path);
            return string.Equals(name, Upstream, StringComparison.OrdinalIgnoreCase) ||
                string.Equals(name, Zima, StringComparison.OrdinalIgnoreCase);
        }

        internal static bool IsBrokerProcessName(string processName) =>
            string.Equals(processName, "viiper", StringComparison.OrdinalIgnoreCase) ||
            string.Equals(processName, "DS4ZimaViiper", StringComparison.OrdinalIgnoreCase);

        internal static Process[] GetBrokerProcesses() =>
            Process.GetProcessesByName("viiper")
                .Concat(Process.GetProcessesByName("DS4ZimaViiper")).ToArray();
    }
}
