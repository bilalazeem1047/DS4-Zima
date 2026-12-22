using System.Text.Json.Nodes;
using DS4Windows;
using DS4Windows.InputDevices;
using DS4WinWPF.DS4Control.Zima;

namespace DS4WindowsTests
{
    [TestClass]
    public class ZimaProtocolTests
    {
        [TestMethod]
        [DataRow(InputDeviceType.DS4, "DS4")]
        [DataRow(InputDeviceType.DualSense, "DualSense")]
        [DataRow(InputDeviceType.JoyConL, "JoyConL")]
        [DataRow(InputDeviceType.JoyConR, "JoyConR")]
        [DataRow(InputDeviceType.JoyConGrip, "JoyConPair")]
        [DataRow(InputDeviceType.SwitchPro, "SwitchPro")]
        [DataRow(InputDeviceType.DS3, "DS3")]
        [DataRow(InputDeviceType.Switch2Pro, "Switch2Pro")]
        [DataRow(InputDeviceType.Switch2JoyConLeft, "JoyConL")]
        [DataRow(InputDeviceType.Switch2JoyConRight, "JoyConR")]
        [DataRow(InputDeviceType.Switch2JoyConJoined, "JoyConPair")]
        [DataRow(InputDeviceType.Switch2GameCube, "GameCube")]
        [DataRow(InputDeviceType.GenericHid, "GenericHid")]
        public void MapsDeviceTypesToKinds(InputDeviceType type, string expected)
        {
            Assert.AreEqual(expected, ZimaProtocol.KindFor(type));
        }

        [TestMethod]
        [DataRow(ConnectionType.BT, "BT")]
        [DataRow(ConnectionType.USB, "USB")]
        [DataRow(ConnectionType.SONYWA, "SONYWA")]
        public void MapsConnectionTypes(ConnectionType type, string expected)
        {
            Assert.AreEqual(expected, ZimaProtocol.ConnectionName(type));
        }

        [TestMethod]
        [DataRow("X360", OutContType.ViiperX360)]
        [DataRow("DS4", OutContType.ViiperDS4)]
        [DataRow("DualSense", OutContType.ViiperDualSense)]
        [DataRow("XboxOne", OutContType.ViiperXboxOne)]
        [DataRow("GenericJoystick", OutContType.ViiperGenericJoystick)]
        [DataRow("None", OutContType.None)]
        [DataRow("Empty", OutContType.None)]
        public void ParsesOutputTypes(string name, OutContType expected)
        {
            Assert.IsTrue(ZimaProtocol.TryParseOutputType(name, out OutContType actual));
            Assert.AreEqual(expected, actual);
        }

        [TestMethod]
        public void ParsesColors()
        {
            Assert.IsTrue(ZimaProtocol.TryParseColor("#B026ff", out DS4Color c));
            Assert.AreEqual((176, 38, 255), (c.red, c.green, c.blue));
            foreach (string bad in new[] { null, "B026FF", "#B026F", "#GG0000", "# 00000" })
                Assert.IsFalse(ZimaProtocol.TryParseColor(bad, out _), bad);
        }

        [TestMethod]
        public void LightbarColorChangesOnlyTheLight()
        {
            const string xml = "<?xml version=\"1.0\"?>\r\n<DS4Windows>\r\n  <Color>0,0,255</Color>\r\n" +
                "  <LightbarMode>Passthru</LightbarMode>\r\n  <RumbleBoost>100</RumbleBoost>\r\n</DS4Windows>";
            string changed = ZimaProfiles.WithLightbarColor(xml, new DS4Color(255, 128, 0));
            StringAssert.Contains(changed, "<Color>255,128,0</Color>");
            StringAssert.Contains(changed, "<LightbarMode>DS4Win</LightbarMode>");
            StringAssert.Contains(changed, "<Rainbow>0</Rainbow>");
            StringAssert.Contains(changed, "<RumbleBoost>100</RumbleBoost>");
            ZimaProfiles.ValidateXml(changed);
        }

        [TestMethod]
        public void AutoRulesRoundTrip()
        {
            JsonNode sent = JsonNode.Parse("[{\"path\":\"*game.exe\",\"title\":\"\",\"device\":\"DS4\"," +
                "\"enabled\":false,\"applyToAll\":true,\"profiles\":[\"Racing\",\"\"],\"turnOff\":true}]");
            var rules = ZimaProtocol.ParseAutoRules(sent);
            Assert.AreEqual(1, rules.Count);
            JsonObject back = ZimaProtocol.BuildAutoRule(rules[0]);
            Assert.AreEqual("*game.exe", (string)back["path"]);
            Assert.AreEqual("DS4", (string)back["device"]);
            Assert.IsFalse((bool)back["enabled"]);
            Assert.IsTrue((bool)back["applyToAll"]);
            Assert.IsTrue((bool)back["turnOff"]);
            Assert.AreEqual(8, back["profiles"].AsArray().Count);
            Assert.AreEqual("Racing", (string)back["profiles"][0]);
        }

        [TestMethod]
        [DataRow("{}")]
        [DataRow("[1]")]
        [DataRow("[{\"path\":\"\",\"title\":\" \"}]")]
        [DataRow("[{\"path\":\"a.exe\",\"device\":\"Toaster\"}]")]
        [DataRow("[{\"path\":\"a.exe\",\"device\":\"42\"}]")]
        public void RejectsBadAutoRules(string json)
        {
            Assert.IsNull(ZimaProtocol.ParseAutoRules(JsonNode.Parse(json)));
        }

        [TestMethod]
        public void RejectsUnknownOutputType()
        {
            Assert.IsFalse(ZimaProtocol.TryParseOutputType("Bogus", out _));
        }

        [TestMethod]
        public void LegacyOutputTypesNormalizeToViiperNames()
        {
            Assert.AreEqual("X360", ZimaProtocol.OutputTypeName(OutContType.X360));
            Assert.AreEqual("DS4", ZimaProtocol.OutputTypeName(OutContType.DS4));
            Assert.AreEqual("None", ZimaProtocol.OutputTypeName(OutContType.None));
        }

        [TestMethod]
        public void PacksButtonsInDocumentedBitOrder()
        {
            DS4State state = new() { Cross = true };
            Assert.AreEqual(1u << 0, ZimaProtocol.PackButtons(state));

            state = new DS4State { Triangle = true, R1 = true, DpadRight = true, SideR = true };
            uint expected = (1u << 3) | (1u << 5) | (1u << 15) | (1u << 19);
            Assert.AreEqual(expected, ZimaProtocol.PackButtons(state));

            state = new DS4State { Mute = true, Capture = true, SideL = true, TouchButton = true };
            expected = (1u << 16) | (1u << 17) | (1u << 18) | (1u << 11);
            Assert.AreEqual(expected, ZimaProtocol.PackButtons(state));
        }

        [TestMethod]
        public void BuildsInputEventShape()
        {
            DS4State state = new() { L2 = 200, R2 = 5, Cross = true, LX = 10, LY = 20, RX = 30, RY = 40 };
            JsonObject input = ZimaProtocol.BuildInput(2, state, InputDeviceType.DS4);

            Assert.AreEqual("input", (string)input["t"]);
            Assert.AreEqual(2, (int)input["index"]);
            Assert.AreEqual(10, (int)input["lx"]);
            Assert.AreEqual(20, (int)input["ly"]);
            Assert.AreEqual(30, (int)input["rx"]);
            Assert.AreEqual(40, (int)input["ry"]);
            Assert.AreEqual(200, (int)input["l2"]);
            Assert.AreEqual(5, (int)input["r2"]);
            Assert.AreEqual(1L, (long)input["buttons"]);
            Assert.AreEqual(3, input["gyro"].AsArray().Count);
            Assert.AreEqual(3, input["accel"].AsArray().Count);
        }

        [TestMethod]
        public void NormalisesTouchesPerTouchpadSize()
        {
            DS4State state = new();
            state.TrackPadTouch0 = new DS4State.TrackPadTouch { IsActive = true, Id = 5, X = 1919, Y = 942 };
            state.TrackPadTouch1 = new DS4State.TrackPadTouch { IsActive = false, Id = 6, X = 10, Y = 10 };

            JsonArray ds4 = ZimaProtocol.BuildTouches(state, InputDeviceType.DS4);
            Assert.AreEqual(1, ds4.Count);
            Assert.AreEqual(5, (int)ds4[0]["id"]);
            Assert.AreEqual(1.0, (double)ds4[0]["x"]);
            Assert.AreEqual(1.0, (double)ds4[0]["y"]);

            // the DualSense pad is taller, so the same report is higher up
            JsonArray ds5 = ZimaProtocol.BuildTouches(state, InputDeviceType.DualSense);
            Assert.AreEqual(0.873, (double)ds5[0]["y"], 0.001);

            state.TrackPadTouch1 = new DS4State.TrackPadTouch { IsActive = true, Id = 6, X = 0, Y = 4000 };
            JsonArray both = ZimaProtocol.BuildTouches(state, InputDeviceType.DS4);
            Assert.AreEqual(2, both.Count);
            Assert.AreEqual(0.0, (double)both[1]["x"]);
            Assert.AreEqual(1.0, (double)both[1]["y"]);

            Assert.AreEqual(0, ZimaProtocol.BuildTouches(state, InputDeviceType.SwitchPro).Count);
        }

        [TestMethod]
        public void BuildsOkAndErrReplies()
        {
            JsonObject ok = ZimaProtocol.Ok(7, new JsonObject { ["profiles"] = new JsonArray { "a", "b" } });
            Assert.AreEqual("ok", (string)ok["t"]);
            Assert.AreEqual(7L, (long)ok["id"]);
            Assert.AreEqual(2, ok["profiles"].AsArray().Count);

            JsonObject err = ZimaProtocol.Err(9, "unknown", "nope");
            Assert.AreEqual("err", (string)err["t"]);
            Assert.AreEqual(9L, (long)err["id"]);
            Assert.AreEqual("unknown", (string)err["code"]);
            Assert.AreEqual("nope", (string)err["msg"]);
            Assert.IsFalse(ZimaProtocol.Err(null, "badjson", "x").ContainsKey("id"));
        }

        [TestMethod]
        public void BuildsLogEvent()
        {
            JsonObject log = ZimaProtocol.BuildLog(new DateTime(2026, 1, 2, 3, 4, 5, DateTimeKind.Utc), true, "hi");
            Assert.AreEqual("log", (string)log["t"]);
            Assert.AreEqual("warn", (string)log["level"]);
            Assert.AreEqual("hi", (string)log["msg"]);
            Assert.IsTrue(((string)log["time"]).StartsWith("2026-01-02T03:04:05"));
        }

        [TestMethod]
        public void FormatsColorHex()
        {
            Assert.AreEqual("#0A10FF", ZimaProtocol.ColorHex(10, 16, 255));
        }

        [TestMethod]
        public void ProtocolConstantsStayStable()
        {
            Assert.AreEqual(1, ZimaProtocol.ProtocolVersion);
            Assert.AreEqual("ds4zima-v1", ZimaProtocol.PipeName);
        }

        [TestMethod]
        public void GyroCalibrationEventCombinesBothHalves()
        {
            var combined = ZimaProtocol.CombineGyroCalibration(
                [(GyroCalibrationState.Done, 1), (GyroCalibrationState.Calibrating, 0.4)]);
            Assert.AreEqual("{\"t\":\"gyroCalibration\",\"slot\":2,\"state\":\"calibrating\",\"progress\":0.4}",
                ZimaProtocol.BuildGyroCalibration(2, combined).ToJsonString());
            Assert.AreEqual(GyroCalibrationState.Failed, ZimaProtocol.CombineGyroCalibration(
                [(GyroCalibrationState.Done, 1), (GyroCalibrationState.Failed, 0)]).State);
        }
    }
}
