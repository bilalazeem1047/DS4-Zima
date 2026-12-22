using System.Linq;
using System.Text.Json.Nodes;
using DS4Windows;
using DS4WinWPF.DS4Control.Zima;

namespace DS4WindowsTests
{
    [TestClass]
    public class JoyConGestureRecognizerTests
    {
        private const ulong L = 1, R = 2;

        [TestMethod]
        public void LinksWhenOppositeShouldersPressedWithinWindow()
        {
            var g = new JoyConGestureRecognizer();
            Assert.AreEqual(JoyConGestureKind.None, g.Observe(L, true, false, true, false, 1000).Kind);
            var action = g.Observe(R, false, false, true, false, 1500);
            Assert.AreEqual(JoyConGestureKind.Link, action.Kind);
            Assert.AreEqual(L, action.LeftId);
            Assert.AreEqual(R, action.RightId);
        }

        [TestMethod]
        public void LinkOrderDoesNotMatterAndIdsAreSideOrdered()
        {
            var g = new JoyConGestureRecognizer();
            g.Observe(R, false, false, true, false, 0);
            var action = g.Observe(L, true, false, true, false, 300);
            Assert.AreEqual(JoyConGestureKind.Link, action.Kind);
            Assert.AreEqual(L, action.LeftId);
            Assert.AreEqual(R, action.RightId);
        }

        [TestMethod]
        public void DoesNotLinkOutsideWindow()
        {
            var g = new JoyConGestureRecognizer();
            g.Observe(L, true, false, true, false, 0);
            Assert.AreEqual(JoyConGestureKind.None, g.Observe(R, false, false, true, false, 501).Kind);
        }

        [TestMethod]
        public void LinksAtExactlyTheWindowEdge()
        {
            var g = new JoyConGestureRecognizer();
            g.Observe(L, true, false, true, false, 0);
            Assert.AreEqual(JoyConGestureKind.Link, g.Observe(R, false, false, true, false, 500).Kind);
        }

        [TestMethod]
        public void SameSideShouldersNeverLink()
        {
            var g = new JoyConGestureRecognizer();
            g.Observe(1, true, false, true, false, 0);
            Assert.AreEqual(JoyConGestureKind.None, g.Observe(3, true, false, true, false, 100).Kind);
        }

        [TestMethod]
        public void HeldShoulderDoesNotRefire()
        {
            var g = new JoyConGestureRecognizer();
            g.Observe(L, true, false, true, false, 0);
            Assert.AreEqual(JoyConGestureKind.Link, g.Observe(R, false, false, true, false, 100).Kind);
            // Still held on both halves (now standalone again): no new rising edge.
            Assert.AreEqual(JoyConGestureKind.None, g.Observe(L, true, false, true, false, 200).Kind);
            Assert.AreEqual(JoyConGestureKind.None, g.Observe(R, false, false, true, false, 300).Kind);
        }

        [TestMethod]
        public void LinkedHalvesIgnoreShoulders()
        {
            var g = new JoyConGestureRecognizer();
            g.Observe(L, true, true, true, false, 0);
            Assert.AreEqual(JoyConGestureKind.None, g.Observe(R, false, true, true, false, 100).Kind);
        }

        [TestMethod]
        public void UnlinksAfterHoldingBothRailButtonsTwoSeconds()
        {
            var g = new JoyConGestureRecognizer();
            Assert.AreEqual(JoyConGestureKind.None, g.Observe(L, true, true, false, true, 0).Kind);
            Assert.AreEqual(JoyConGestureKind.None, g.Observe(L, true, true, false, true, 1999).Kind);
            var action = g.Observe(L, true, true, false, true, 2000);
            Assert.AreEqual(JoyConGestureKind.Unlink, action.Kind);
            Assert.AreEqual(L, action.SubjectId);
            // Fires once per hold.
            Assert.AreEqual(JoyConGestureKind.None, g.Observe(L, true, true, false, true, 4000).Kind);
        }

        [TestMethod]
        public void ReleasingRailButtonsCancelsAndRestartsTheHold()
        {
            var g = new JoyConGestureRecognizer();
            g.Observe(L, true, true, false, true, 0);
            g.Observe(L, true, true, false, false, 1500);
            Assert.AreEqual(JoyConGestureKind.None, g.Observe(L, true, true, false, true, 1600).Kind);
            Assert.AreEqual(JoyConGestureKind.None, g.Observe(L, true, true, false, true, 3500).Kind);
            Assert.AreEqual(JoyConGestureKind.Unlink, g.Observe(L, true, true, false, true, 3600).Kind);
        }

        [TestMethod]
        public void StandaloneRailHoldNeverUnlinks()
        {
            var g = new JoyConGestureRecognizer();
            g.Observe(L, true, false, false, true, 0);
            Assert.AreEqual(JoyConGestureKind.None, g.Observe(L, true, false, false, true, 5000).Kind);
        }

        [TestMethod]
        public void TopologyChangeResetsPartialGestures()
        {
            var g = new JoyConGestureRecognizer();
            g.Observe(L, true, true, false, true, 0);
            // Became standalone (e.g. unlinked), then linked again: the old hold must not count.
            g.Observe(L, true, false, false, true, 1000);
            g.Observe(L, true, true, false, true, 1500);
            Assert.AreEqual(JoyConGestureKind.None, g.Observe(L, true, true, false, true, 2100).Kind);
        }

        [TestMethod]
        public void ForgottenHalfDoesNotLink()
        {
            var g = new JoyConGestureRecognizer();
            g.Observe(L, true, false, true, false, 0);
            g.Forget(L);
            Assert.AreEqual(JoyConGestureKind.None, g.Observe(R, false, false, true, false, 100).Kind);
        }
    }

    [TestClass]
    public class JoyConAutoPairSuppressionTests
    {
        [TestMethod]
        public void SuppressedPairIsSkippedButOtherCombinationsAreUsed()
        {
            var s = new JoyConAutoPairSuppression<string>();
            s.Suppress("L1", "R1");
            string[] lefts = { "L1" }, rights = { "R1", "R2" };
            Assert.IsTrue(s.TrySelect(lefts, rights, x => x, out var l, out var r));
            Assert.AreEqual("L1", l);
            Assert.AreEqual("R2", r);
        }

        [TestMethod]
        public void NothingSelectedWhenOnlyPairIsSuppressed()
        {
            var s = new JoyConAutoPairSuppression<string>();
            s.Suppress("L1", "R1");
            Assert.IsFalse(s.TrySelect(new[] { "L1" }, new[] { "R1" }, x => x, out _, out _));
        }

        [TestMethod]
        public void ExplicitLinkLiftsSuppressionForEitherDevice()
        {
            var s = new JoyConAutoPairSuppression<string>();
            s.Suppress("L1", "R1");
            s.Suppress("L2", "R2");
            s.Lift("L1", "R3");
            Assert.IsFalse(s.IsSuppressed("L1", "R1"));
            Assert.IsTrue(s.IsSuppressed("L2", "R2"));
            Assert.AreEqual(1, s.Count);
        }

        [TestMethod]
        public void EmptySuppressionPicksOldestFirst()
        {
            var s = new JoyConAutoPairSuppression<string>();
            Assert.IsTrue(s.TrySelect(new[] { "L1", "L2" }, new[] { "R1", "R2" }, x => x, out var l, out var r));
            Assert.AreEqual("L1", l);
            Assert.AreEqual("R1", r);
        }
    }

    [TestClass]
    public class ZimaJoyConProtocolTests
    {
        [TestMethod]
        public void BuildsJoyConObjectForLinkedOwner()
        {
            JsonObject o = ZimaProtocol.BuildJoyCon(new JoyConLinkView("L", true, 3, true, false, "Vertical", "Original"));
            Assert.AreEqual("L", (string)o["side"]);
            Assert.IsTrue((bool)o["linked"]);
            Assert.AreEqual(3, (int)o["partner"]);
            Assert.IsTrue((bool)o["owner"]);
            Assert.IsFalse((bool)o["canLink"]);
            Assert.AreEqual("Vertical", (string)o["hold"]);
            Assert.AreEqual("Original", (string)o["generation"]);
        }

        [TestMethod]
        public void StandaloneJoyConHasNullPartner()
        {
            JsonObject o = ZimaProtocol.BuildJoyCon(new JoyConLinkView("R", false, null, true, true, "Horizontal", "JoyCon2"));
            Assert.IsNull(o["partner"]);
            Assert.IsTrue((bool)o["canLink"]);
            Assert.AreEqual("JoyCon2", (string)o["generation"]);
            Assert.AreEqual("{\"side\":\"R\",\"linked\":false,\"partner\":null,\"owner\":true,\"canLink\":true,\"hold\":\"Horizontal\",\"generation\":\"JoyCon2\"}",
                o.ToJsonString());
        }

        [TestMethod]
        public void BuildsGestureEvent()
        {
            JsonObject o = ZimaProtocol.BuildJoyConGesture("linked", new[] { 2, 3 });
            Assert.AreEqual("{\"t\":\"joyconGesture\",\"kind\":\"linked\",\"indices\":[2,3]}", o.ToJsonString());
        }

        [TestMethod]
        public void AmbiguousErrorListsCandidates()
        {
            JsonObject o = ZimaProtocol.ErrWithCandidates(7, "ambiguous", "choose", new[] { 1, 4 });
            Assert.AreEqual("err", (string)o["t"]);
            Assert.AreEqual("7", o["id"].ToJsonString());
            Assert.AreEqual("ambiguous", (string)o["code"]);
            CollectionAssert.AreEqual(new[] { 1, 4 }, o["candidates"].AsArray().Select(n => (int)n).ToArray());
        }

        [TestMethod]
        public void ParsesPairingAndHoldNames()
        {
            Assert.IsTrue(ZimaProtocol.TryParseJoyConPairing("auto", out bool automatic) && automatic);
            Assert.IsTrue(ZimaProtocol.TryParseJoyConPairing("manual", out automatic) && !automatic);
            Assert.IsFalse(ZimaProtocol.TryParseJoyConPairing("Auto", out _));
            Assert.AreEqual("auto", ZimaProtocol.JoyConPairingName(true));
            Assert.AreEqual("manual", ZimaProtocol.JoyConPairingName(false));
            Assert.IsTrue(ZimaProtocol.TryParseHold("Horizontal", out bool horizontal) && horizontal);
            Assert.IsTrue(ZimaProtocol.TryParseHold("Vertical", out horizontal) && !horizontal);
            Assert.IsFalse(ZimaProtocol.TryParseHold("sideways", out _));
        }

        [TestMethod]
        public void JoyConPairingSettingRejectsUnknownValues()
        {
            var ex = Assert.ThrowsExactly<ZimaException>(() =>
                ZimaSettingsMap.Set(null, "joyConPairing", JsonValue.Create("sometimes")));
            Assert.AreEqual("badvalue", ex.Code);
            Assert.IsTrue(ZimaSettingsMap.Keys.Contains("joyConPairing"));
        }
    }
}
