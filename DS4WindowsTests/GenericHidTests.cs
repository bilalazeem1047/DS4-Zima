using DS4Windows;
using DS4Windows.InputDevices;

namespace DS4WindowsTests
{
    [TestClass]
    public class GenericHidReportMathTests
    {
        [TestMethod]
        [DataRow(0u, 0, 255, 0)]
        [DataRow(255u, 0, 255, 255)]
        [DataRow(128u, 0, 255, 128)]
        [DataRow(0u, 0, 1023, 0)]
        [DataRow(1023u, 0, 1023, 255)]
        [DataRow(512u, 0, 1023, 128)]
        [DataRow(0u, 0, 65535, 0)]
        [DataRow(32768u, 0, 65535, 128)]
        public void UnsignedAxesScaleToByteRange(uint raw, int min, int max, int expected)
        {
            int bits = max > 255 ? (max > 1023 ? 16 : 10) : 8;
            Assert.AreEqual(expected, GenericHidReportMath.NormalizeAxis(raw, bits, min, max));
        }

        [TestMethod]
        public void SignedAxesAreSignExtendedAndCentred()
        {
            // 8 bit signed -128..127: raw 0x00 is centre, 0x80 is full negative, 0x7F is full positive.
            Assert.AreEqual(128, GenericHidReportMath.NormalizeAxis(0x00, 8, -128, 127));
            Assert.AreEqual(0, GenericHidReportMath.NormalizeAxis(0x80, 8, -128, 127));
            Assert.AreEqual(255, GenericHidReportMath.NormalizeAxis(0x7F, 8, -128, 127));
            // 16 bit signed, already sign-extended by the driver to 32 bits.
            Assert.AreEqual(0, GenericHidReportMath.NormalizeAxis(0xFFFF8000u, 16, -32768, 32767));
            Assert.AreEqual(128, GenericHidReportMath.NormalizeAxis(0u, 16, -32768, 32767));
            Assert.AreEqual(255, GenericHidReportMath.NormalizeAxis(0x7FFFu, 16, -32768, 32767));
        }

        [TestMethod]
        public void ReversedRangesFlipTheAxis()
        {
            // Declared Min 255 / Max 0.
            Assert.AreEqual(255, GenericHidReportMath.NormalizeAxis(0, 8, 255, 0));
            Assert.AreEqual(0, GenericHidReportMath.NormalizeAxis(255, 8, 255, 0));
            // Declared signed reversed range 127..-128.
            Assert.AreEqual(255, GenericHidReportMath.NormalizeAxis(0x80, 8, 127, -128));
            Assert.AreEqual(0, GenericHidReportMath.NormalizeAxis(0x7F, 8, 127, -128));
        }

        [TestMethod]
        public void UnsignedByteDeclaredAsNegativeMaxIsTreatedAsUnsigned()
        {
            // Logical Min 0, Logical Max 0xFF parsed in one byte becomes 0..-1.
            Assert.AreEqual(255, GenericHidReportMath.NormalizeAxis(255, 8, 0, -1));
            Assert.AreEqual(0, GenericHidReportMath.NormalizeAxis(0, 8, 0, -1));
            Assert.AreEqual(128, GenericHidReportMath.NormalizeAxis(128, 8, 0, -1));
        }

        [TestMethod]
        public void InvertFlagAndOutOfRangeValues()
        {
            Assert.AreEqual(255, GenericHidReportMath.NormalizeAxis(0, 8, 0, 255, invert: true));
            Assert.AreEqual(255, GenericHidReportMath.NormalizeAxis(300, 10, 0, 255));
            Assert.AreEqual(128, GenericHidReportMath.NormalizeAxis(5, 8, 7, 7), "degenerate range stays centred");
        }

        [TestMethod]
        [DataRow(0u, 0, 7, GenericHidHatDirection.North)]
        [DataRow(1u, 0, 7, GenericHidHatDirection.NorthEast)]
        [DataRow(2u, 0, 7, GenericHidHatDirection.East)]
        [DataRow(3u, 0, 7, GenericHidHatDirection.SouthEast)]
        [DataRow(4u, 0, 7, GenericHidHatDirection.South)]
        [DataRow(5u, 0, 7, GenericHidHatDirection.SouthWest)]
        [DataRow(6u, 0, 7, GenericHidHatDirection.West)]
        [DataRow(7u, 0, 7, GenericHidHatDirection.NorthWest)]
        [DataRow(8u, 0, 7, GenericHidHatDirection.Neutral)]
        [DataRow(15u, 0, 7, GenericHidHatDirection.Neutral)]
        [DataRow(1u, 1, 8, GenericHidHatDirection.North)]
        [DataRow(8u, 1, 8, GenericHidHatDirection.NorthWest)]
        [DataRow(0u, 1, 8, GenericHidHatDirection.Neutral)]
        [DataRow(0u, 0, 3, GenericHidHatDirection.North)]
        [DataRow(1u, 0, 3, GenericHidHatDirection.East)]
        [DataRow(2u, 0, 3, GenericHidHatDirection.South)]
        [DataRow(3u, 0, 3, GenericHidHatDirection.West)]
        public void HatValuesDecodeRespectingLogicalMinimum(uint raw, int min, int max,
            GenericHidHatDirection expected)
        {
            Assert.AreEqual(expected, GenericHidReportMath.DecodeHat(raw, 4, min, max));
        }

        [TestMethod]
        public void HatMapsToDpadBits()
        {
            GenericHidReportMath.HatToDpad(GenericHidHatDirection.NorthEast,
                out bool up, out bool down, out bool left, out bool right);
            Assert.IsTrue(up);
            Assert.IsTrue(right);
            Assert.IsFalse(down);
            Assert.IsFalse(left);
            GenericHidReportMath.HatToDpad(GenericHidHatDirection.Neutral,
                out up, out down, out left, out right);
            Assert.IsFalse(up || down || left || right);
        }
    }

    [TestClass]
    public class GenericHidMappingTests
    {
        private static readonly ushort[] StandardAxes =
            { 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x39 };

        [TestMethod]
        public void NyxVidPidSelectsBuiltInPreset()
        {
            GenericHidMapping map = GenericHidMapping.Select(0x11EC, 0xA7E1, "Nyx Joy-Con",
                StandardAxes, 16, new GenericHidMappingStore(), out GenericHidMappingSource source);

            Assert.AreEqual(GenericHidMappingSource.BuiltInPreset, source);
            Assert.AreEqual(GenericHidButtonTarget.Square, map.Buttons[1]);   // Y
            Assert.AreEqual(GenericHidButtonTarget.Cross, map.Buttons[2]);    // B
            Assert.AreEqual(GenericHidButtonTarget.Circle, map.Buttons[3]);   // A
            Assert.AreEqual(GenericHidButtonTarget.Triangle, map.Buttons[4]); // X
            Assert.AreEqual(GenericHidButtonTarget.L2, map.Buttons[7]);
            Assert.AreEqual(GenericHidButtonTarget.R2, map.Buttons[8]);
            Assert.AreEqual(GenericHidButtonTarget.Share, map.Buttons[9]);
            Assert.AreEqual(GenericHidButtonTarget.Options, map.Buttons[10]);
            Assert.AreEqual(GenericHidButtonTarget.PS, map.Buttons[13]);
            Assert.AreEqual(GenericHidButtonTarget.TouchpadClick, map.Buttons[14]);
            Assert.IsFalse(map.Buttons.ContainsKey(15));
            CollectionAssert.AreEqual(new[] { GenericHidAxisTarget.LX, GenericHidAxisTarget.LY,
                GenericHidAxisTarget.RX, GenericHidAxisTarget.RY },
                map.Axes.Select(a => a.Target).ToArray());
            CollectionAssert.AreEqual(new ushort[] { 0x30, 0x31, 0x32, 0x35 },
                map.Axes.Select(a => a.Usage).ToArray());
            Assert.IsTrue(map.HatToDpad);
        }

        [TestMethod]
        public void UnknownDeviceFallsBackToAutomaticMapping()
        {
            GenericHidMapping map = GenericHidMapping.Select(0x1234, 0x5678, "Some Pad",
                StandardAxes, 10, new GenericHidMappingStore(), out GenericHidMappingSource source);

            Assert.AreEqual(GenericHidMappingSource.Automatic, source);
            Assert.AreEqual(GenericHidAxisTarget.LX, map.Axes.Single(a => a.Usage == 0x30).Target);
            Assert.AreEqual(GenericHidAxisTarget.LY, map.Axes.Single(a => a.Usage == 0x31).Target);
            Assert.AreEqual(GenericHidAxisTarget.RX, map.Axes.Single(a => a.Usage == 0x32).Target);
            Assert.AreEqual(GenericHidAxisTarget.RY, map.Axes.Single(a => a.Usage == 0x33).Target);
            Assert.AreEqual(GenericHidAxisTarget.L2, map.Axes.Single(a => a.Usage == 0x34).Target);
            Assert.AreEqual(GenericHidAxisTarget.R2, map.Axes.Single(a => a.Usage == 0x35).Target);
            Assert.IsFalse(map.Axes.Any(a => a.Usage == 0x39), "the hat is never an axis");
            Assert.AreEqual(10, map.Buttons.Count);
            Assert.AreEqual(GenericHidButtonTarget.Cross, map.Buttons[1]);
            Assert.AreEqual(GenericHidButtonTarget.Options, map.Buttons[10]);
        }

        [TestMethod]
        public void UserFileEntryWinsOverPresetAndAutomatic()
        {
            var store = new GenericHidMappingStore();
            GenericHidMapping custom = GenericHidMapping.CreateNyxPreset();
            custom.Buttons[1] = GenericHidButtonTarget.Triangle;
            store.Set(custom);

            GenericHidMapping map = GenericHidMapping.Select(0x11EC, 0xA7E1, "Nyx Joy-Con",
                StandardAxes, 16, store, out GenericHidMappingSource source);
            Assert.AreEqual(GenericHidMappingSource.UserFile, source);
            Assert.AreEqual(GenericHidButtonTarget.Triangle, map.Buttons[1]);

            GenericHidMapping other = GenericHidMapping.Select(0x1234, 0x5678, "Some Pad",
                StandardAxes, 4, store, out source);
            Assert.AreEqual(GenericHidMappingSource.Automatic, source);
            Assert.AreEqual(4, other.Buttons.Count);
        }

        [TestMethod]
        public void XmlRoundTripPreservesMappings()
        {
            var store = new GenericHidMappingStore();
            GenericHidMapping nyx = GenericHidMapping.CreateNyxPreset();
            nyx.Axes[1].Invert = true;
            nyx.HatToDpad = false;
            store.Set(nyx);
            store.Set(GenericHidMapping.CreateAutomatic(0x1234, 0x5678, "Some Pad", StandardAxes, 6));

            string xml = store.ToXml();
            GenericHidMappingStore restored = GenericHidMappingStore.FromXml(xml);

            Assert.IsTrue(restored.TryGet(0x11EC, 0xA7E1, out GenericHidMapping loaded));
            Assert.AreEqual("Nyx Joy-Con", loaded.Name);
            Assert.IsFalse(loaded.HatToDpad);
            CollectionAssert.AreEquivalent(nyx.Buttons.ToList(), loaded.Buttons.ToList());
            Assert.AreEqual(nyx.Axes.Count, loaded.Axes.Count);
            for (int i = 0; i < nyx.Axes.Count; i++)
            {
                Assert.AreEqual(nyx.Axes[i].Usage, loaded.Axes[i].Usage);
                Assert.AreEqual(nyx.Axes[i].Target, loaded.Axes[i].Target);
                Assert.AreEqual(nyx.Axes[i].Invert, loaded.Axes[i].Invert);
            }

            Assert.IsTrue(restored.TryGet(0x1234, 0x5678, out GenericHidMapping auto));
            Assert.AreEqual(6, auto.Buttons.Count);
            Assert.AreEqual(xml, restored.ToXml(), "second serialisation is stable");
        }

        [TestMethod]
        public void XmlLoadSkipsBadEntriesAndAcceptsHandEditedValues()
        {
            const string xml = @"<GenericHidMappings>
  <Device VendorId=""0x11ec"" ProductId=""a7e1"" Name=""Nyx"">
    <Button Number=""1"" Target=""cross"" />
    <Button Number=""0"" Target=""Square"" />
    <Button Number=""2"" Target=""NotAControl"" />
    <Axis Usage=""49"" Target=""LY"" Invert=""true"" />
    <Axis Usage=""0x30"" Target=""Bogus"" />
  </Device>
  <Device VendorId=""zzzz"" ProductId=""0001"" />
</GenericHidMappings>";
            GenericHidMappingStore store = GenericHidMappingStore.FromXml(xml);

            Assert.AreEqual(1, store.Mappings.Count());
            Assert.IsTrue(store.TryGet(0x11EC, 0xA7E1, out GenericHidMapping map));
            Assert.AreEqual(1, map.Buttons.Count);
            Assert.AreEqual(GenericHidButtonTarget.Cross, map.Buttons[1]);
            Assert.AreEqual(1, map.Axes.Count);
            Assert.AreEqual((ushort)0x31, map.Axes[0].Usage);
            Assert.IsTrue(map.Axes[0].Invert);
            Assert.IsTrue(map.HatToDpad, "HatToDpad defaults to true");
        }

        [TestMethod]
        public void StoreSavesAndLoadsFromDisk()
        {
            string dir = Path.Combine(Path.GetTempPath(), "ds4w-generichid-" + Guid.NewGuid().ToString("N"));
            string path = Path.Combine(dir, GenericHidMappingStore.FileName);
            try
            {
                var store = new GenericHidMappingStore();
                store.Set(GenericHidMapping.CreateNyxPreset());
                Assert.IsTrue(store.Save(path));
                GenericHidMappingStore loaded = GenericHidMappingStore.Load(path);
                Assert.IsTrue(loaded.TryGet(0x11EC, 0xA7E1, out _));
                Assert.AreEqual(0, GenericHidMappingStore.Load(Path.Combine(dir, "missing.xml")).Mappings.Count());
            }
            finally
            {
                if (Directory.Exists(dir))
                    Directory.Delete(dir, true);
            }
        }

        [TestMethod]
        public void ApplyRoutesButtonsAxesAndHatToDs4State()
        {
            GenericHidMapping map = GenericHidMapping.CreateNyxPreset();
            map.Axes[1].Invert = true; // Y inverted for the test
            var buttons = new bool[16];
            buttons[0] = true;   // Y -> Square
            buttons[1] = true;   // B -> Cross
            buttons[6] = true;   // ZL -> L2
            buttons[12] = true;  // Home -> PS
            var axes = new Dictionary<ushort, byte>
            {
                [0x30] = 10, [0x31] = 20, [0x32] = 200, [0x35] = 250,
            };

            var state = new DS4State();
            map.Apply(state, buttons, axes, GenericHidHatDirection.SouthWest);

            Assert.IsTrue(state.Square);
            Assert.IsTrue(state.Cross);
            Assert.IsFalse(state.Circle);
            Assert.IsTrue(state.PS);
            Assert.AreEqual(255, state.L2);
            Assert.IsTrue(state.L2Btn);
            Assert.AreEqual(0, state.R2);
            Assert.AreEqual(10, state.LX);
            Assert.AreEqual(235, state.LY);
            Assert.AreEqual(200, state.RX);
            Assert.AreEqual(250, state.RY);
            Assert.IsTrue(state.DpadDown);
            Assert.IsTrue(state.DpadLeft);
            Assert.IsFalse(state.DpadUp);
            Assert.IsFalse(state.DpadRight);

            // Releasing everything returns the state to neutral.
            map.Apply(state, new bool[16], new Dictionary<ushort, byte>(), GenericHidHatDirection.Neutral);
            Assert.IsFalse(state.Square || state.Cross || state.PS || state.DpadDown || state.DpadLeft);
            Assert.AreEqual(0, state.L2);
            Assert.AreEqual(128, state.LX);
            Assert.AreEqual(128, state.RY);
        }
    }

    [TestClass]
    public class GenericHidEnumerationRuleTests
    {
        [TestMethod]
        public void OnlyGamepadAndJoystickUsagesAreClaimedWhenOptedIn()
        {
            Assert.IsTrue(DS4Devices.ShouldClaimGenericHidGamepad(true, true, 0x01, 0x04, 0x1234, 0x5678, false));
            Assert.IsTrue(DS4Devices.ShouldClaimGenericHidGamepad(true, true, 0x01, 0x05, 0x1234, 0x5678, false));
            Assert.IsFalse(DS4Devices.ShouldClaimGenericHidGamepad(true, true, 0x01, 0x06, 0x1234, 0x5678, false), "keyboard");
            Assert.IsFalse(DS4Devices.ShouldClaimGenericHidGamepad(true, true, 0x01, 0x02, 0x1234, 0x5678, false), "mouse");
            Assert.IsFalse(DS4Devices.ShouldClaimGenericHidGamepad(true, true, 0xFF00, 0x04, 0x1234, 0x5678, false), "vendor page");
        }

        [TestMethod]
        public void DisabledOptionsAndKnownDevicesAreNeverClaimedGenerically()
        {
            Assert.IsFalse(DS4Devices.ShouldClaimGenericHidGamepad(false, true, 0x01, 0x05, 0x1234, 0x5678, false));
            Assert.IsFalse(DS4Devices.ShouldClaimGenericHidGamepad(true, false, 0x01, 0x05, 0x1234, 0x5678, false),
                "other generic devices are off by default");
            Assert.IsFalse(DS4Devices.ShouldClaimGenericHidGamepad(true, true, 0x01, 0x05, 0x20D6, 0x792A, true));
        }

        [TestMethod]
        [DataRow(0x1209, 0xD10C)] // VIIPER generic joystick
        [DataRow(0x045E, 0x028E)] // VIIPER / ViGEm Xbox 360
        [DataRow(0x054C, 0x05C4)] // virtual or real Sony pad
        [DataRow(0x054C, 0x0CE6)]
        [DataRow(0x057E, 0x2009)] // Nintendo, owned by the Switch classes
        [DataRow(0x057E, 0x2066)]
        public void VirtualAndDedicatedDevicesAreBlocked(int vid, int pid)
        {
            Assert.IsTrue(DS4Devices.IsBlockedGenericHidIdentity(vid, pid));
            Assert.IsFalse(DS4Devices.ShouldClaimGenericHidGamepad(true, true, 0x01, 0x05, vid, pid, false));
        }

        [TestMethod]
        public void NyxIsNotBlockedAndPresetAppliesOnlyToNyx()
        {
            Assert.IsFalse(DS4Devices.IsBlockedGenericHidIdentity(0x11EC, 0xA7E1));
            Assert.IsTrue(GenericHidMapping.IsNyx(0x11EC, 0xA7E1));
            Assert.IsFalse(GenericHidMapping.IsNyx(0x11EC, 0xA7E2));
            Assert.IsTrue(new GenericHidDeviceOptions().Enabled);
            Assert.IsFalse(new GenericHidDeviceOptions().IncludeAllGamepads);
            Assert.AreEqual(ControllerSupportFamily.GenericHid,
                ControlServiceDeviceOptions.GetSupportFamily(InputDeviceType.GenericHid));
        }
    }
}
