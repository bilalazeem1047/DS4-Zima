using System.Diagnostics;
using System.Security.Cryptography;
using System.Text.Json;
using DS4Windows;

namespace DS4WindowsTests;

[TestClass]
[DoNotParallelize]
public class ViiperInProcessTests
{
    private string root, image, digest;
    private FakeLibrary library;
    private NoProcesses processes;
    private readonly List<string> fatal = new();
    private PortableBrokerContext context;

    [TestInitialize]
    public void Initialize()
    {
        root = Path.Combine(AppContext.BaseDirectory, "inprocess-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(Path.Combine(root, "Runtime"));
        File.WriteAllText(Path.Combine(root, PortableBrokerContext.MarkerFileName), PortableBrokerContext.MarkerText + "\n");
        image = Path.Combine(root, "Runtime", ViiperInProcess.LibraryName);
        byte[] bytes = "fake library; never loaded"u8.ToArray();
        File.WriteAllBytes(image, bytes);
        digest = Convert.ToHexString(SHA256.HashData(bytes));
        library = new FakeLibrary();
        processes = new NoProcesses();
    }

    [TestCleanup]
    public void Cleanup()
    {
        try { context?.Dispose(); }
        catch (PortableBrokerStartupException) { }
        library.End(0);
        Directory.Delete(root, recursive: true);
    }

    private PortableBrokerContext Open(string expected = null) =>
        context = PortableBrokerContext.Create(root, expected ?? digest,
            new InProcessViiperHost(() => library, image, processes, message => { lock (fatal) fatal.Add(message); }),
            () => Array.Empty<string>(), _ => { }, brokerImage: image);

    private static bool Ready(int port, int timeout, out string failure)
    {
        failure = null;
        return true;
    }

    [TestMethod]
    public void StartPassesTheBrokerArgumentsAndDisposeStopsTheLibrary()
    {
        Open().StartAndWaitUntilReady(probe: Ready);
        string[] arguments = JsonSerializer.Deserialize<string[]>(library.Arguments);
        CollectionAssert.Contains(arguments, "server");
        CollectionAssert.Contains(arguments, context.KeyPath);
        CollectionAssert.Contains(arguments, "--api.auto-attach-windows-native=true");
        Assert.IsTrue(context.InspectOwnedProcess(out bool running, out _) && running);
        context.Dispose();
        Assert.AreEqual(1, library.Stops);
        Thread.Sleep(100);
        Assert.AreEqual(0, fatal.Count, "a requested stop is not fatal");
    }

    [TestMethod]
    public void EndingByItselfAfterReadinessIsFatal()
    {
        Open().StartAndWaitUntilReady(probe: Ready);
        library.End(1);
        Assert.IsTrue(SpinWait.SpinUntil(() => { lock (fatal) return fatal.Count == 1; }, 5_000));
        Assert.IsFalse(context.InspectOwnedProcess(out bool running, out _) && running);
    }

    [TestMethod]
    public void AListenerFailureRetriesOnFallbackPortsWithoutBeingFatal()
    {
        library.FailFirstStartWith = 75;
        Open().StartAndWaitUntilReady(probe: Ready);
        Assert.AreEqual(2, library.Starts);
        Assert.AreEqual(0, fatal.Count);
    }

    [TestMethod]
    public void AnotherViiperProcessIsRefused()
    {
        processes.Peers.Add(new(4242, 1, Path.Combine(root, "other", "viiper.exe")));
        Assert.ThrowsExactly<PortableBrokerStartupException>(() => Open());
        Assert.AreEqual(0, library.Starts);
    }

    [TestMethod]
    public void AChangedLibraryIsNotLoaded()
    {
        Assert.ThrowsExactly<PortableBrokerStartupException>(() => Open(new string('0', 64)));
        Assert.AreEqual(0, library.Starts);
    }

    [TestMethod]
    public void TheCommittedLibraryMatchesItsPin()
    {
        DirectoryInfo directory = new(AppContext.BaseDirectory);
        while (directory != null && !File.Exists(Path.Combine(directory.FullName, "extras", "DS4ZimaViiper-x64.dll")))
            directory = directory.Parent;
        Assert.IsNotNull(directory);
        byte[] bytes = File.ReadAllBytes(Path.Combine(directory.FullName, "extras", "DS4ZimaViiper-x64.dll"));
        Assert.AreEqual(ViiperSetupManager.SupportedViiperDllSha256,
            Convert.ToHexString(SHA256.HashData(bytes)), ignoreCase: true);
    }

    private sealed class FakeLibrary : IViiperLibrary
    {
        private readonly object gate = new();
        private ManualResetEventSlim ended = new(true);
        private int code;
        public string Arguments;
        public int Starts, Stops, FailFirstStartWith;

        public int Start(string argumentsJson)
        {
            lock (gate)
            {
                Arguments = argumentsJson;
                Starts++;
                ended = new ManualResetEventSlim(false);
                code = -1;
                if (Starts == 1 && FailFirstStartWith != 0) End(FailFirstStartWith);
                return 0;
            }
        }

        public void End(int exitCode)
        {
            lock (gate)
            {
                if (ended.IsSet) return;
                code = exitCode;
                ended.Set();
            }
        }

        public int Stop(int timeoutMilliseconds) { Stops++; End(0); return 0; }
        public int Status() { lock (gate) return code; }
        public int Wait() { ended.Wait(); return Status(); }
        public string LastError() => "";
    }

    private sealed class NoProcesses : IPortableBrokerProcessHost
    {
        public readonly List<PortableBrokerProcessIdentity> Peers = new();
        public IReadOnlyList<PortableBrokerProcessIdentity> Snapshot() => Peers.ToArray();
        public IReadOnlyList<string> ReadArguments(PortableBrokerProcessIdentity identity) => Array.Empty<string>();
        public PortableBrokerPorts SelectPorts(bool useFallback, PortableBrokerPorts preferred) => PortableBrokerPorts.Default;
        public IPortableBrokerProcess Start(ProcessStartInfo startInfo) => throw new NotSupportedException();
    }
}
