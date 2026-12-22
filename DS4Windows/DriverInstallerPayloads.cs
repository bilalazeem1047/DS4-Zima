/*
DS4Windows
Copyright (C) 2026 hbashton
SPDX-License-Identifier: GPL-3.0-or-later
*/

using System;
using System.IO;
using System.Net.Http;
using System.Security.Cryptography;
using System.Threading;
using System.Threading.Tasks;

namespace DS4Windows;

/// <summary>An optional driver setup program, pinned to one official release asset.</summary>
internal sealed record DriverInstallerPayload(string FileName, string Url, string Sha256);

/// <summary>
/// Provides the HidHide and FakerInput setup programs. A verified copy in the
/// package's extras folder is used when the package ships one; otherwise the
/// pinned release asset is downloaded into a new temporary folder. Nothing is
/// ever run from here without matching the compiled SHA256. USB/IP follows the
/// same rule inside install-viiper-backend.ps1.
/// </summary>
internal static class DriverInstallerPayloads
{
    internal const long MaximumBytes = 64L * 1024 * 1024;

    internal static readonly DriverInstallerPayload HidHide = new(
        "HidHide_1.5.230_x64.exe",
        "https://github.com/nefarius/HidHide/releases/download/v1.5.230.0/HidHide_1.5.230_x64.exe",
        "F4BBBCB82E6258641B887C74BC81C4C5F66E4AA811808DFC304347687B7605F6");

    internal static readonly DriverInstallerPayload FakerInputX64 = new(
        "FakerInput_0.1.0_x64.msi",
        "https://github.com/Ryochan7/FakerInput/releases/download/v0.1.0/FakerInput_0.1.0_x64.msi",
        "30CF218B624740A91BE4FCCA3ADFB4550BA8CC8F31AC9625FE39D238E64D13EA");

    internal static readonly DriverInstallerPayload FakerInputX86 = new(
        "FakerInput_0.1.0_x86.msi",
        "https://github.com/Ryochan7/FakerInput/releases/download/v0.1.0/FakerInput_0.1.0_x86.msi",
        "0C0A01EEF8C57C9B3DB917131995A10ADB3599CC643D2F27AD28D9511B96DEC1");

    private static readonly HttpClient ProductionClient = new() { Timeout = TimeSpan.FromMinutes(5) };

    /// <summary>
    /// A verified setup program. Writing and replacement stay denied until
    /// disposal, which also removes a downloaded copy.
    /// </summary>
    internal sealed class Lease : IDisposable
    {
        private readonly FileStream pin;
        private readonly string downloadDirectory;

        internal Lease(FileStream pin, string downloadDirectory)
        {
            this.pin = pin;
            this.downloadDirectory = downloadDirectory;
        }

        internal string Path => pin.Name;

        public void Dispose()
        {
            pin.Dispose();
            Remove(downloadDirectory);
        }
    }

    internal static async Task<Lease> AcquireAsync(DriverInstallerPayload payload,
        string packageRoot, Action downloading = null, HttpClient client = null,
        string temporaryRoot = null, CancellationToken token = default)
    {
        string bundled = System.IO.Path.Combine(packageRoot, "extras", payload.FileName);
        if (File.Exists(bundled))
        {
            // Stay on the caller's context: downloading() updates its window.
            FileStream local = await OpenVerifiedAsync(bundled, payload, token);
            if (local != null) return new Lease(local, null);
        }

        downloading?.Invoke();
        // A fresh private folder: an elevated setup program loads DLLs from its
        // own directory first, so it must not sit in the shared temp root.
        string directory = System.IO.Path.Combine(temporaryRoot ?? System.IO.Path.GetTempPath(),
            "DS4Windows.Setup." + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(directory);
        string target = System.IO.Path.Combine(directory, payload.FileName);
        Lease lease = null;
        try
        {
            await DownloadAsync(payload, target, client ?? ProductionClient, token).ConfigureAwait(false);
            FileStream pin = await OpenVerifiedAsync(target, payload, token).ConfigureAwait(false) ??
                throw new InvalidDataException(UiText.Format(
                    "The downloaded {0} failed verification and was not run.", payload.FileName));
            return lease = new Lease(pin, directory);
        }
        finally
        {
            if (lease == null) Remove(directory);
        }
    }

    private static async Task DownloadAsync(DriverInstallerPayload payload, string target,
        HttpClient client, CancellationToken token)
    {
        try
        {
            using var request = new HttpRequestMessage(HttpMethod.Get, payload.Url);
            request.Headers.UserAgent.ParseAdd("DS4Windows-Setup/1");
            using HttpResponseMessage response = await client.SendAsync(request,
                HttpCompletionOption.ResponseHeadersRead, token).ConfigureAwait(false);
            response.EnsureSuccessStatusCode();
            using Stream body = await response.Content.ReadAsStreamAsync(token).ConfigureAwait(false);
            using var output = new FileStream(target, FileMode.CreateNew, FileAccess.Write, FileShare.None);
            var buffer = new byte[81920];
            long total = 0;
            int count;
            while ((count = await body.ReadAsync(buffer.AsMemory(), token).ConfigureAwait(false)) != 0)
            {
                total += count;
                if (total > MaximumBytes)
                    throw new InvalidDataException(UiText.Format(
                        "The downloaded {0} failed verification and was not run.", payload.FileName));
                await output.WriteAsync(buffer.AsMemory(0, count), token).ConfigureAwait(false);
            }
        }
        catch (Exception error) when (error is HttpRequestException ||
            (error is OperationCanceledException && !token.IsCancellationRequested))
        {
            throw new IOException(UiText.Format(
                "Could not download {0}. Check your internet connection and try again. ({1})",
                payload.FileName, error.Message), error);
        }
    }

    private static async Task<FileStream> OpenVerifiedAsync(string path,
        DriverInstallerPayload payload, CancellationToken token)
    {
        var stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read,
            bufferSize: 81920, useAsync: true);
        bool matches = false;
        try
        {
            byte[] hash = await SHA256.HashDataAsync(stream, token).ConfigureAwait(false);
            matches = string.Equals(Convert.ToHexString(hash), payload.Sha256,
                StringComparison.OrdinalIgnoreCase);
            return matches ? stream : null;
        }
        finally
        {
            if (!matches) stream.Dispose();
        }
    }

    private static void Remove(string directory)
    {
        if (directory == null) return;
        try { Directory.Delete(directory, recursive: true); }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
    }
}
