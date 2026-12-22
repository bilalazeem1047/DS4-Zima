/*
DS4Windows
Copyright (C) 2026 hbashton
SPDX-License-Identifier: GPL-3.0-or-later
*/

using System;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Security.Cryptography;

namespace DS4Windows
{
    /// <summary>
    /// The pinned broker carried inside DS4Windows.dll as a gzip resource.
    /// It is written to disk only on demand, and only a copy matching the
    /// compiled SHA256 is ever left at the destination. Release packages that
    /// ship viiper.exe as a file are built without the resource.
    /// </summary>
    internal sealed class ViiperEmbeddedPayload
    {
        internal const string ResourceName = "DS4Windows.viiper.exe.gz";
        private const string RetiredPrefix = "viiper-old-";

        private readonly Func<Stream> openCompressed;
        private readonly string expectedSha256;
        private readonly Action<string, string, bool> move;

        internal static ViiperEmbeddedPayload Current { get; } = FromAssembly();

        // Tests supply a fake payload and, for a locked image, the move.
        internal ViiperEmbeddedPayload(Func<Stream> openCompressed, string expectedSha256,
            Action<string, string, bool> move = null)
        {
            this.openCompressed = openCompressed ?? throw new ArgumentNullException(nameof(openCompressed));
            this.expectedSha256 = expectedSha256 ?? throw new ArgumentNullException(nameof(expectedSha256));
            this.move = move ?? File.Move;
        }

        private static ViiperEmbeddedPayload FromAssembly()
        {
            Assembly assembly = typeof(ViiperEmbeddedPayload).Assembly;
            return assembly.GetManifestResourceInfo(ResourceName) == null ? null
                : new ViiperEmbeddedPayload(() => assembly.GetManifestResourceStream(ResourceName),
                    ViiperSetupManager.SupportedViiperSha256);
        }

        internal static string ExtractedPath(string portableRoot) =>
            Path.Combine(portableRoot, "portable-data", "VIIPER", "bin", ViiperBrokerNames.Zima);

        /// <summary>
        /// The broker a portable folder runs. With an embedded payload this is
        /// the extracted copy, restored if missing or changed. If that fails, a
        /// matching viiper.exe (beside the application, or extracted by an
        /// older version) is used instead.
        /// </summary>
        internal static string ResolveBrokerPath(string portableRoot, ViiperEmbeddedPayload payload)
        {
            string beside = Path.Combine(portableRoot, ViiperBrokerNames.Upstream);
            if (payload == null) return beside;
            string extracted = ExtractedPath(portableRoot);
            string previous = Path.Combine(Path.GetDirectoryName(extracted), ViiperBrokerNames.Upstream);
            try
            {
                payload.EnsureAt(extracted);
                // Left by an older version; a running image stays.
                TryDelete(previous);
                return extracted;
            }
            catch (Exception error) when (error is IOException or UnauthorizedAccessException or InvalidDataException)
            {
                NLog.LogManager.GetCurrentClassLogger().Warn(error, "The embedded VIIPER could not be extracted.");
                if (payload.Matches(beside)) return beside;
                return payload.Matches(previous) ? previous : extracted;
            }
        }

        internal Stream OpenDecompressed() =>
            new GZipStream(openCompressed(), CompressionMode.Decompress);

        internal bool Matches(string path)
        {
            try
            {
                using FileStream image = new(path, FileMode.Open, FileAccess.Read,
                    FileShare.Read | FileShare.Delete);
                return image.Length <= ViiperPayloadProvider.MaximumPayloadBytes &&
                    string.Equals(Convert.ToHexString(SHA256.HashData(image)), expectedSha256,
                        StringComparison.OrdinalIgnoreCase);
            }
            catch (IOException) { return false; }
            catch (UnauthorizedAccessException) { return false; }
        }

        /// <summary>
        /// Writes the payload to <paramref name="destination"/> unless a
        /// matching file is already there (running or not).
        /// </summary>
        internal void EnsureAt(string destination)
        {
            PortableLabContext.ValidateNoReparsePoints(destination);
            if (Matches(destination)) return;
            string directory = Path.GetDirectoryName(destination);
            Directory.CreateDirectory(directory);
            RemoveRetired(directory, Path.GetFileName(destination));
            string temporary = Path.Combine(directory, ".viiper-" + Guid.NewGuid().ToString("N") + ".tmp");
            try
            {
                using (Stream source = OpenDecompressed())
                using (FileStream output = new(temporary, FileMode.CreateNew, FileAccess.Write, FileShare.None))
                {
                    byte[] buffer = new byte[64 * 1024];
                    long total = 0;
                    int count;
                    while ((count = source.Read(buffer, 0, buffer.Length)) != 0)
                    {
                        total += count;
                        if (total > ViiperPayloadProvider.MaximumPayloadBytes)
                            throw new InvalidDataException("The embedded VIIPER exceeds the size limit.");
                        output.Write(buffer, 0, count);
                    }
                    output.Flush(flushToDisk: true);
                }
                if (!Matches(temporary))
                    throw new InvalidDataException("The embedded VIIPER does not match the compiled SHA256.");
                Commit(temporary, destination);
            }
            finally { TryDelete(temporary); }
        }

        private void Commit(string temporary, string destination)
        {
            try
            {
                move(temporary, destination, true);
                return;
            }
            catch (Exception error) when (error is IOException or UnauthorizedAccessException)
            {
                // Another instance may have written the same image already.
                if (Matches(destination)) return;
                if (!File.Exists(destination)) throw;
            }

            // A running image cannot be overwritten, but Windows allows it to
            // be renamed. It keeps its file name so it is still recognized as
            // a broker; the folder is removed on a later extraction.
            string retired = Path.Combine(Path.GetDirectoryName(destination),
                RetiredPrefix + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(retired);
            move(destination, Path.Combine(retired, Path.GetFileName(destination)), false);
            move(temporary, destination, false);
        }

        private static void RemoveRetired(string directory, string fileName)
        {
            foreach (string retired in Directory.GetDirectories(directory, RetiredPrefix + "*"))
            {
                TryDelete(Path.Combine(retired, fileName));
                try { Directory.Delete(retired, recursive: false); }
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
            }
        }

        private static void TryDelete(string path)
        {
            try { File.Delete(path); }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        }
    }
}
