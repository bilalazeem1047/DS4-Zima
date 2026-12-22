using System;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Security.Cryptography;
using System.Threading;
using System.Threading.Tasks;
using DS4Windows;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace DS4WindowsTests;

[TestClass]
public class DriverInstallerPayloadsTests
{
    private static readonly byte[] Content = [1, 2, 3, 4];
    private static readonly DriverInstallerPayload Payload = new("setup.exe",
        "https://example.invalid/setup.exe", Convert.ToHexString(SHA256.HashData(Content)));

    private sealed class Reply(byte[] body) : HttpMessageHandler
    {
        internal int Requests;

        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request,
            CancellationToken cancellationToken)
        {
            Requests++;
            if (body == null) throw new HttpRequestException("offline");
            return Task.FromResult(new HttpResponseMessage(HttpStatusCode.OK)
            {
                Content = new ByteArrayContent(body),
            });
        }
    }

    private string root;

    [TestInitialize]
    public void Setup() => root = Directory.CreateTempSubdirectory("ds4w-payload-").FullName;

    [TestCleanup]
    public void Cleanup() => Directory.Delete(root, recursive: true);

    private Task<DriverInstallerPayloads.Lease> Acquire(Reply reply) =>
        DriverInstallerPayloads.AcquireAsync(Payload, root, client: new HttpClient(reply),
            temporaryRoot: root);

    [TestMethod]
    public async Task VerifiedDownloadIsRemovedWithItsLease()
    {
        string path;
        using (var lease = await Acquire(new Reply(Content)))
        {
            path = lease.Path;
            Assert.IsTrue(File.Exists(path));
        }
        Assert.IsFalse(Directory.Exists(Path.GetDirectoryName(path)));
    }

    [TestMethod]
    public async Task WrongOrUnavailableDownloadLeavesNothing()
    {
        await Assert.ThrowsExactlyAsync<InvalidDataException>(() => Acquire(new Reply([9])));
        await Assert.ThrowsExactlyAsync<IOException>(() => Acquire(new Reply(null)));
        Assert.AreEqual(0, Directory.GetFileSystemEntries(root).Length);
    }

    [TestMethod]
    public async Task VerifiedPackagedCopyIsUsedWithoutDownloading()
    {
        Directory.CreateDirectory(Path.Combine(root, "extras"));
        string packaged = Path.Combine(root, "extras", Payload.FileName);
        File.WriteAllBytes(packaged, Content);
        var reply = new Reply(null);
        using (var lease = await Acquire(reply))
            Assert.AreEqual(packaged, lease.Path);
        Assert.AreEqual(0, reply.Requests);
        Assert.IsTrue(File.Exists(packaged));
    }
}
