using System.Xml.Serialization;
using DS4Windows;
using DS4WinWPF.DS4Control.DTOXml;
using DS4WinWPF.DS4Control.Zima;

namespace DS4WindowsTests
{
    [TestClass]
    public class ZimaDeviceSupportTests
    {
        private static BackingStore LoadWithZimaDefaults(string deviceOptionsXml)
        {
            var store = new BackingStore();
            store.deviceOptions.ApplyZimaDefaults();
            var serializer = new XmlSerializer(typeof(AppSettingsDTO));
            using var reader = new StringReader($"<Profile>{deviceOptionsXml}</Profile>");
            ((AppSettingsDTO)serializer.Deserialize(reader)).MapTo(store);
            return store;
        }

        [TestMethod]
        public void HeadlessDefaultsEnableCommonFamilies()
        {
            var options = new ControlServiceDeviceOptions();
            options.ApplyZimaDefaults();
            var support = ZimaDeviceSupport.BuildSupport(options);
            foreach (string name in new[] { "DS4", "DualSense", "SwitchPro", "JoyCon", "GenericHid" })
                Assert.IsTrue((bool)support[name], name);
            Assert.IsFalse((bool)support["DS3"]);
            Assert.IsFalse((bool)support["GameCube"]);
            Assert.IsTrue(options.AutomaticallyEnableControllerSupport);
            Assert.IsFalse(options.TryAutomaticallyEnableSupport(ControllerSupportFamily.DualShock3));
            Assert.IsFalse(options.TryAutomaticallyEnableSupport(ControllerSupportFamily.GameCube));
        }

        [TestMethod]
        public void TheSettingsReaderKnowsWhetherTheAutomaticElementWasSaved()
        {
            var serializer = new XmlSerializer(typeof(InputDeviceOptions));
            bool Saved(string body)
            {
                using var reader = new StringReader($"<InputDeviceOptions>{body}</InputDeviceOptions>");
                return ((InputDeviceOptions)serializer.Deserialize(reader)).HasAutomaticSupportSetting;
            }

            Assert.IsFalse(Saved(string.Empty));
            Assert.IsTrue(Saved("<AutomaticallyEnableControllerSupport>false</AutomaticallyEnableControllerSupport>"));
        }

        [TestMethod]
        public void SettingsWithoutTheAutomaticElementKeepTheHeadlessDefault()
        {
            var store = LoadWithZimaDefaults("<DeviceOptions />");
            Assert.IsTrue(store.deviceOptions.AutomaticallyEnableControllerSupport);
        }

        [TestMethod]
        public void SavedChoicesFromAnOlderInstallWin()
        {
            var store = LoadWithZimaDefaults("<DeviceOptions>" +
                "<AutomaticallyEnableControllerSupport>false</AutomaticallyEnableControllerSupport>" +
                "<ManuallyDisabledSupport>4</ManuallyDisabledSupport>" +
                "<DualSenseSupportSettings><Enabled>False</Enabled></DualSenseSupportSettings>" +
                "</DeviceOptions>");
            Assert.IsFalse(store.deviceOptions.AutomaticallyEnableControllerSupport);
            Assert.IsFalse(store.deviceOptions.IsSupportEnabled(ControllerSupportFamily.DualSense));

            // One click in the UI turns it back on and clears the opt-out.
            store.deviceOptions.SetManualSupport(ControllerSupportFamily.DualSense, true);
            Assert.IsTrue(store.deviceOptions.IsSupportEnabled(ControllerSupportFamily.DualSense));
            Assert.AreEqual(0, store.deviceOptions.ManuallyDisabledSupport);
        }

        [TestMethod]
        public void AFamilyTurnedOffByTheUserIsNotTurnedBackOn()
        {
            var options = new ControlServiceDeviceOptions();
            options.ApplyZimaDefaults();
            options.SetManualSupport(ControllerSupportFamily.DualSense, false);
            Assert.IsFalse(options.TryAutomaticallyEnableSupport(ControllerSupportFamily.DualSense));
        }

        [TestMethod]
        public void FamilyNamesRoundTripAndUnknownNamesAreRejected()
        {
            foreach (var entry in ZimaDeviceSupport.Families)
            {
                Assert.IsTrue(ZimaDeviceSupport.TryParseFamily(entry.Name, out var family));
                Assert.AreEqual(entry.Family, family);
            }

            Assert.AreEqual(7, ZimaDeviceSupport.Families.Length);
            Assert.IsFalse(ZimaDeviceSupport.TryParseFamily("Wiimote", out _));
        }

        [TestMethod]
        public void BlockedDevicesUseTheDocumentedShape()
        {
            var array = ZimaDeviceSupport.BuildBlocked(new[]
            {
                new BlockedController(ControllerSupportFamily.DualSense, "DualSense", ConnectionType.BT),
            });
            Assert.AreEqual("[{\"family\":\"DualSense\",\"name\":\"DualSense\",\"conn\":\"BT\"}]",
                array.ToJsonString());
        }
    }
}
