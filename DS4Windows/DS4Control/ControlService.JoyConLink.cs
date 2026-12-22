using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using DS4Windows.InputDevices;
using DS4Windows.Switch2;
using static DS4Windows.Global;

namespace DS4Windows;

/// <summary>What the Zima protocol reports in a Controller's joyCon object.</summary>
internal sealed record JoyConLinkView(string Side, bool Linked, int? Partner, bool Owner,
    bool CanLink, string Hold, string Generation);

/// <summary>Outcome of a Zima joycon.* request. <see cref="Code"/> is null on success.</summary>
internal sealed record JoyConRequestResult(string Code = null, string Message = null, int[] Candidates = null)
{
    internal bool Succeeded => Code == null;
    internal static JoyConRequestResult Ok { get; } = new();
}

public partial class ControlService
{
    // Original Joy-Cons: pairs the user explicitly unlinked, keyed by stable
    // profile link id. Session-only; see docs/zima/api.md (v1.1).
    private readonly JoyConAutoPairSuppression<string> legacyAutoPairSuppression = new();
    // Hold style chosen explicitly this session (request or UI); the unlink
    // default never overwrites it.
    private readonly HashSet<string> explicitJoyConHold = new(StringComparer.Ordinal);
    private readonly JoyConGestureRecognizer joyConGestures = new();
    private int joyConGestureBusy;

    /// <summary>Raised after a pair changes because of a button gesture: ("linked"|"unlinked", controller indices).</summary>
    internal event Action<string, int[]> JoyConGesture;

    // ---- Description -------------------------------------------------------

    private int IndexOfController(DS4Device device)
    {
        if (device == null) return -1;
        for (int i = 0; i < CURRENT_DS4_CONTROLLER_LIMIT && i < DS4Controllers.Length; i++)
            if (ReferenceEquals(Volatile.Read(ref DS4Controllers[i]), device)) return i;
        return -1;
    }

    private static string HoldName(Switch2JoyConHoldMode mode) =>
        mode == Switch2JoyConHoldMode.Horizontal ? "Horizontal" : "Vertical";

    /// <summary>
    /// The joyCon object data for the controller at <paramref name="index"/>,
    /// or null for anything that is not a Joy-Con. Pass one candidate snapshot
    /// per batch of calls.
    /// </summary>
    internal JoyConLinkView DescribeJoyCon(int index, DS4Device device, NintendoJoyConCandidate[] candidates)
    {
        if (device is JoyConDevice { ProfileConnection: { } pc })
        {
            var group = Volatile.Read(ref pc.Group);
            bool joined = group != null && group.Active && group.Joined;
            int? partner = null;
            if (joined)
            {
                var other = ReferenceEquals(pc, group.Left) ? group.Right : group.Left;
                partner = other?.Slot;
            }
            bool canLink = !joined && candidates.Any(c => c.IsValid && c.IsOriginal && c.IsLeft != pc.IsLeft &&
                !ReferenceEquals(c.Original, pc));
            var hold = joined || (uint)index >= (uint)Switch2JoyConStandaloneHoldMode.Length ?
                Switch2JoyConHoldMode.Vertical : Switch2JoyConStandaloneHoldMode[index];
            return new JoyConLinkView(pc.IsLeft ? "L" : "R", joined, partner,
                !joined || ReferenceEquals(group.Owner, pc), canLink, HoldName(hold), "Original");
        }
        if (device is Switch2RuntimeInputDevice runtime)
        {
            switch (device.DeviceType)
            {
                case InputDeviceType.Switch2JoyConJoined:
                    // One logical device for both halves: there is no second index.
                    return new JoyConLinkView("L", true, null, true, false, "Vertical", "JoyCon2");
                case InputDeviceType.Switch2JoyConLeft:
                case InputDeviceType.Switch2JoyConRight:
                    bool left = device.DeviceType == InputDeviceType.Switch2JoyConLeft;
                    bool canLink = candidates.Any(c => c.IsValid && !c.IsOriginal && c.IsLeft != left &&
                        c.Device != null && !ReferenceEquals(c.Device, device));
                    var fallback = (uint)index < (uint)Switch2JoyConStandaloneHoldMode.Length ?
                        Switch2JoyConStandaloneHoldMode[index] : Switch2JoyConHoldMode.Vertical;
                    return new JoyConLinkView(left ? "L" : "R", false, null, true, canLink,
                        HoldName(runtime.ResolveStandaloneJoyConHoldMode(fallback)), "JoyCon2");
            }
        }
        return null;
    }

    // ---- Requests ----------------------------------------------------------

    internal async Task<JoyConRequestResult> LinkJoyConRequestAsync(int index, int? partnerIndex)
    {
        var device = (uint)index < (uint)DS4Controllers.Length ? DS4Controllers[index] : null;
        if (device == null) return new("notfound", "No controller at that index.");
        var candidates = GetNintendoJoyConPairCandidates();
        var self = candidates.FirstOrDefault(c => c.IsValid && ReferenceEquals(c.Device, device));
        if (!self.IsValid)
        {
            if (device is JoyConDevice or Switch2RuntimeInputDevice && GetNintendoJoinedJoyCons(device).IsValid)
                return new("alreadylinked", "That Joy-Con is already linked. Unlink it first.");
            return new("unsupported", "That controller is not a standalone Joy-Con.");
        }
        var others = candidates.Where(c => c.IsValid && c.IsOriginal == self.IsOriginal && c.IsLeft != self.IsLeft &&
            c.Device != null && IndexOfController(c.Device) >= 0).ToArray();
        NintendoJoyConCandidate other;
        if (partnerIndex.HasValue)
        {
            other = others.FirstOrDefault(c => IndexOfController(c.Device) == partnerIndex.Value);
            if (!other.IsValid)
                return new("badpartner", "The partner is not an opposite-side standalone Joy-Con of the same generation.");
        }
        else if (others.Length == 0) return new("nopartner", "No opposite-side Joy-Con is available to link.");
        else if (others.Length > 1)
            return new("ambiguous", "More than one Joy-Con could be linked; choose a partner.",
                others.Select(c => IndexOfController(c.Device)).OrderBy(i => i).ToArray());
        else other = others[0];
        bool ok = await LinkNintendoJoyConsAsync(self, other).ConfigureAwait(false);
        return ok ? JoyConRequestResult.Ok : new("failed", "The Joy-Cons could not be linked. Check the log.");
    }

    internal async Task<JoyConRequestResult> UnlinkJoyConRequestAsync(int index)
    {
        var device = (uint)index < (uint)DS4Controllers.Length ? DS4Controllers[index] : null;
        if (device == null) return new("notfound", "No controller at that index.");
        var joined = GetNintendoJoinedJoyCons(device);
        if (!joined.IsValid)
            return new(device is JoyConDevice or Switch2RuntimeInputDevice ? "notlinked" : "unsupported",
                "That controller is not a linked Joy-Con pair.");
        bool ok = await UnlinkJoyConsWithDefaultsAsync(joined).ConfigureAwait(false);
        return ok ? JoyConRequestResult.Ok : new("failed", "The Joy-Cons could not be unlinked. Check the log.");
    }

    /// <summary>Unlink, then give each new standalone half the default hold (Horizontal) unless the user chose one.</summary>
    private async Task<bool> UnlinkJoyConsWithDefaultsAsync(NintendoJoyConJoined joined)
    {
        var before = GetNintendoJoyConPairCandidates().Select(c => c.Device).Where(d => d != null).ToHashSet();
        bool ok = await UnlinkNintendoJoyConsAsync(joined).ConfigureAwait(false);
        if (ok) ApplyDefaultStandaloneHold(before);
        return ok;
    }

    private bool HasExplicitHold(string id) { lock (explicitJoyConHold) return explicitJoyConHold.Contains(id); }

    private void ApplyDefaultStandaloneHold(HashSet<DS4Device> alreadyStandalone)
    {
        foreach (var candidate in GetNintendoJoyConPairCandidates())
        {
            var device = candidate.Device;
            int slot = IndexOfController(device);
            if (device == null || slot < 0 || alreadyStandalone.Contains(device) ||
                slot >= Switch2JoyConStandaloneHoldMode.Length) continue;
            bool userChoice = candidate.IsOriginal ? HasExplicitHold(device.ProfileLinkId) :
                device is Switch2RuntimeInputDevice { HasJoyConHoldModeOverride: true };
            if (userChoice) continue;
            Mapping.ExecuteSerializedProfileMutation(slot, () =>
            {
                if (Switch2JoyConStandaloneHoldMode[slot] == Switch2JoyConHoldMode.Vertical)
                    Switch2JoyConStandaloneHoldMode[slot] = Switch2JoyConHoldMode.Horizontal;
            });
        }
    }

    internal JoyConRequestResult SetJoyConHold(int index, string hold)
    {
        if (hold != "Vertical" && hold != "Horizontal") return new("badvalue", "hold must be Vertical or Horizontal.");
        var mode = hold == "Horizontal" ? Switch2JoyConHoldMode.Horizontal : Switch2JoyConHoldMode.Vertical;
        var device = (uint)index < (uint)DS4Controllers.Length ? DS4Controllers[index] : null;
        if (device == null) return new("notfound", "No controller at that index.");
        bool applied;
        if (device is Switch2RuntimeInputDevice runtime) applied = runtime.TrySetStandaloneJoyConHoldMode(mode, out _);
        else if (device is JoyConDevice { ProfileConnection: { } pc })
        {
            applied = LegacyJoyConProfileUiActions.TrySetHoldMode(pc, mode,
                static (slot, name) => Global.store.SaveProfileNew(slot, name), out _);
            if (applied) lock (explicitJoyConHold) explicitJoyConHold.Add(device.ProfileLinkId);
        }
        else return new("unsupported", "That controller is not a Joy-Con.");
        return applied ? JoyConRequestResult.Ok :
            new("unsupported", "Hold style can only be changed on a standalone Joy-Con.");
    }

    /// <summary>Identify flash for Joy-Cons; null when the controller is not one.</summary>
    internal Task FlashJoyConPlayerLightsAsync(DS4Device device) => device switch
    {
        JoyConDevice joyCon => joyCon.FlashPlayerLightsAsync(),
        Switch2RuntimeInputDevice { DeviceType: InputDeviceType.Switch2JoyConLeft or
            InputDeviceType.Switch2JoyConRight or InputDeviceType.Switch2JoyConJoined } runtime =>
            runtime.FlashPlayerLedsAsync(),
        _ => null,
    };

    // ---- Gestures ----------------------------------------------------------

    /// <summary>Input thread hook: O(1), never blocks; the action runs on the thread pool.</summary>
    private void ObserveJoyConGesture(LegacyJoyConConnection connection, DS4State raw)
    {
        if (raw == null) return;
        var group = Volatile.Read(ref connection.Group);
        bool linked = group != null && group.Joined;
        var action = joyConGestures.Observe(connection.Generation, connection.IsLeft, linked,
            connection.IsLeft ? raw.L1 : raw.R1, raw.SideL && raw.SideR, Environment.TickCount64);
        if (action.Kind == JoyConGestureKind.None) return;
        if (Interlocked.CompareExchange(ref joyConGestureBusy, 1, 0) != 0) return;
        _ = Task.Run(async () =>
        {
            try { await RunJoyConGestureAsync(action).ConfigureAwait(false); }
            catch (Exception exception) { LogDebug($"Joy-Con gesture could not finish: {exception.Message}", true); }
            finally { Volatile.Write(ref joyConGestureBusy, 0); }
        });
    }

    private async Task RunJoyConGestureAsync(JoyConGestureAction action)
    {
        if (!running) return;
        if (action.Kind == JoyConGestureKind.Link)
        {
            var standalone = legacyJoyConLinks.GetStandaloneConnections();
            var left = standalone.FirstOrDefault(c => c.IsLeft && c.Generation == action.LeftId);
            var right = standalone.FirstOrDefault(c => !c.IsLeft && c.Generation == action.RightId);
            if (left == null || right == null) return;
            // Left keeps its profile and pad unless only the right has a virtual pad.
            bool leftPad = !useDInputOnly[left.Slot], rightPad = !useDInputOnly[right.Slot];
            var preferred = rightPad && !leftPad ? right : left;
            var other = ReferenceEquals(preferred, left) ? right : left;
            if (await LinkNintendoJoyConsAsync(new(default, preferred), new(default, other)).ConfigureAwait(false))
                JoyConGesture?.Invoke("linked", new[] { left.Slot, right.Slot });
        }
        else if (action.Kind == JoyConGestureKind.Unlink)
        {
            for (int i = 0; i < CURRENT_DS4_CONTROLLER_LIMIT && i < DS4Controllers.Length; i++)
            {
                if (DS4Controllers[i] is not JoyConDevice { ProfileConnection: { } pc } device ||
                    pc.Generation != action.SubjectId) continue;
                var joined = GetNintendoJoinedJoyCons(device);
                if (!joined.IsValid || joined.Original == null) return;
                int leftSlot = joined.Original.Left.Slot, rightSlot = joined.Original.Right.Slot;
                if (await UnlinkJoyConsWithDefaultsAsync(joined).ConfigureAwait(false))
                    JoyConGesture?.Invoke("unlinked", new[] { leftSlot, rightSlot });
                return;
            }
        }
    }
}
