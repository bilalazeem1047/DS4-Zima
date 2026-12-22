using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Net.Http;
using System.Security.Cryptography;
using System.Threading.Tasks;
using DS4Windows;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace DS4WindowsTests;

[TestClass]
public class ViiperEmbeddedPayloadTests
{
    private static readonly byte[] Image = "fake broker image"u8.ToArray();
    private static readonly string Digest = Convert.ToHexString(SHA256.HashData(Image));

    private string root;
    private string beside;
    private string extracted;

    [TestInitialize]
    public void Setup()
    {
        root = Directory.CreateTempSubdirectory("ds4w-embedded-").FullName;
        beside = Path.Combine(root, "viiper.exe");
        extracted = ViiperEmbeddedPayload.ExtractedPath(root);
    }

    [TestCleanup]
    public void Cleanup() => Directory.Delete(root, recursive: true);

    private static byte[] Compress(byte[] data)
    {
        using var result = new MemoryStream();
        using (var gzip = new GZipStream(result, CompressionLevel.Fastest)) gzip.Write(data);
        return result.ToArray();
    }

    private static ViiperEmbeddedPayload Payload(byte[] content = null,
        Action<string, string, bool> move = null)
    {
        byte[] compressed = Compress(content ?? Image);
        return new(() => new MemoryStream(compressed), Digest, move);
    }

    private string[] Files() => Directory.GetFiles(root, "*", SearchOption.AllDirectories);

    [TestMethod]
    public void MissingImageIsExtractedUnderPortableData()
    {
        Assert.AreEqual(extracted, ViiperEmbeddedPayload.ResolveBrokerPath(root, Payload()));
        Assert.AreEqual(Path.Combine(root, "portable-data", "VIIPER", "bin", "DS4ZimaViiper.exe"), extracted);
        CollectionAssert.AreEqual(Image, File.ReadAllBytes(extracted));
        CollectionAssert.AreEqual(new[] { extracted }, Files());
    }

    [TestMethod]
    public void ChangedImageIsReplacedAndMatchingImageIsNotRewritten()
    {
        Directory.CreateDirectory(Path.GetDirectoryName(extracted));
        File.WriteAllText(extracted, "damaged");
        Payload().EnsureAt(extracted);
        CollectionAssert.AreEqual(Image, File.ReadAllBytes(extracted));

        Payload(move: (_, _, _) => Assert.Fail("A matching image must not be written.")).EnsureAt(extracted);
    }

    [TestMethod]
    public void WrongPayloadNeverReachesTheDestination()
    {
        Assert.ThrowsExactly<InvalidDataException>(() => Payload("other"u8.ToArray()).EnsureAt(extracted));
        Assert.AreEqual(0, Files().Length);
    }

    [TestMethod]
    public void ImageInUseIsRenamedAsideKeepingItsName()
    {
        Directory.CreateDirectory(Path.GetDirectoryName(extracted));
        File.WriteAllText(extracted, "older running broker");
        // Windows refuses to overwrite a running image but allows a rename.
        Payload(move: (source, target, overwrite) =>
        {
            if (overwrite) throw new UnauthorizedAccessException();
            File.Move(source, target);
        }).EnsureAt(extracted);

        CollectionAssert.AreEqual(Image, File.ReadAllBytes(extracted));
        string retired = Files().Single(path => path != extracted);
        Assert.AreEqual("DS4ZimaViiper.exe", Path.GetFileName(retired));
        Assert.AreEqual("older running broker", File.ReadAllText(retired));

        // The next extraction removes it.
        File.Delete(extracted);
        Payload().EnsureAt(extracted);
        CollectionAssert.AreEqual(new[] { extracted }, Files());
    }

    [TestMethod]
    public void MatchingBrokerBesideTheAppIsUsedOnlyWhenExtractionFails()
    {
        File.WriteAllBytes(beside, Image);
        Assert.AreEqual(extracted, ViiperEmbeddedPayload.ResolveBrokerPath(root, Payload()));

        File.Delete(extracted);
        var blocked = Payload(move: (_, _, _) => throw new IOException("blocked"));
        Assert.AreEqual(beside, ViiperEmbeddedPayload.ResolveBrokerPath(root, blocked));

        File.WriteAllText(beside, "not this release");
        Assert.AreEqual(extracted, ViiperEmbeddedPayload.ResolveBrokerPath(root, blocked));
        Assert.IsFalse(File.Exists(extracted));
    }

    [TestMethod]
    public void ImageExtractedByAnOlderVersionIsAFallbackThenRemoved()
    {
        string previous = Path.Combine(Path.GetDirectoryName(extracted), "viiper.exe");
        Directory.CreateDirectory(Path.GetDirectoryName(previous));
        File.WriteAllBytes(previous, Image);
        var blocked = Payload(move: (_, _, _) => throw new IOException("blocked"));
        Assert.AreEqual(previous, ViiperEmbeddedPayload.ResolveBrokerPath(root, blocked));

        Assert.AreEqual(extracted, ViiperEmbeddedPayload.ResolveBrokerPath(root, Payload()));
        CollectionAssert.AreEqual(new[] { extracted }, Files());
    }

    [TestMethod]
    public void WithoutAPayloadTheBrokerStaysBesideTheApp()
    {
        Assert.AreEqual(beside, ViiperEmbeddedPayload.ResolveBrokerPath(root, null));
        Assert.AreEqual(0, Files().Length);
    }

    private sealed class Offline : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request,
            System.Threading.CancellationToken cancellationToken) =>
            throw new AssertFailedException("The embedded broker needs no download.");
    }

    [TestMethod]
    public async Task RepairPayloadComesFromTheResourceWithoutDownloading()
    {
        var provider = new ViiperPayloadProvider(new HttpClient(new Offline()), root,
            "VIIPER-0.0.0-x64.exe", "v0.0.0", Digest, embedded: Payload());
        using ViiperPayloadLease lease = await provider.AcquireAsync(root);
        CollectionAssert.AreEqual(Image, File.ReadAllBytes(lease.Path));
    }

    [TestMethod]
    public void BuiltResourceIsThePinnedBroker()
    {
        Assert.IsNotNull(ViiperEmbeddedPayload.Current, "This build did not embed VIIPER.");
        ViiperEmbeddedPayload.Current.EnsureAt(extracted);
        Assert.AreEqual(ViiperSetupManager.SupportedViiperSha256,
            Convert.ToHexString(SHA256.HashData(File.ReadAllBytes(extracted))));
    }
}
