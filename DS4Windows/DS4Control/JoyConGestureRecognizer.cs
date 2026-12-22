using System;
using System.Collections.Generic;

namespace DS4Windows;

internal enum JoyConGestureKind : byte { None = 0, Link, Unlink }

/// <summary>A recognised gesture. Ids are the caller's per-connection identifiers.</summary>
internal readonly record struct JoyConGestureAction(JoyConGestureKind Kind, ulong LeftId, ulong RightId)
{
    internal static JoyConGestureAction None => default;
    /// <summary>For Unlink, the half whose SL+SR were held (stored in LeftId).</summary>
    internal ulong SubjectId => LeftId;
}

/// <summary>
/// Pure, clock-injected recogniser for the Joy-Con link/unlink button gestures
/// (docs/zima/api.md, v1.1). Link: shoulder button (L on a left, R on a right
/// Joy-Con) pressed on two standalone halves of opposite sides within
/// <see cref="LinkWindowMs"/>. Unlink: SL+SR held on one half of a linked pair
/// for <see cref="UnlinkHoldMs"/>; releasing either rail button cancels.
/// Observe is O(1) and takes one short private lock, so it is safe to call
/// from the input report threads; it never blocks on anything else.
/// </summary>
internal sealed class JoyConGestureRecognizer
{
    internal const long LinkWindowMs = 500;
    internal const long UnlinkHoldMs = 2000;

    private sealed class Entry
    {
        internal bool IsLeft;
        internal bool Linked;
        internal bool ShoulderDown;
        internal long ShoulderPressedAt = long.MinValue;
        internal long RailsDownSince = -1;
        internal bool UnlinkFired;
    }

    private readonly object gate = new();
    private readonly Dictionary<ulong, Entry> entries = new();

    /// <summary>
    /// Feeds one physical report of one half. <paramref name="nowMs"/> is any
    /// monotonic millisecond clock. Returns the gesture completed by this
    /// report, if any.
    /// </summary>
    internal JoyConGestureAction Observe(ulong id, bool isLeft, bool linked,
        bool shoulderDown, bool railsDown, long nowMs)
    {
        lock (gate)
        {
            if (!entries.TryGetValue(id, out var entry)) entries[id] = entry = new Entry { IsLeft = isLeft, Linked = linked };
            if (entry.Linked != linked)
            {
                // Topology changed under us: forget partial gestures so a
                // press that caused a link cannot also count towards an unlink.
                entry.Linked = linked;
                entry.ShoulderPressedAt = long.MinValue;
                entry.RailsDownSince = -1;
                entry.UnlinkFired = false;
                entry.ShoulderDown = shoulderDown;
            }
            entry.IsLeft = isLeft;

            if (linked)
            {
                entry.ShoulderDown = shoulderDown;
                if (!railsDown)
                {
                    entry.RailsDownSince = -1;
                    entry.UnlinkFired = false;
                    return JoyConGestureAction.None;
                }
                if (entry.RailsDownSince < 0) entry.RailsDownSince = nowMs;
                if (!entry.UnlinkFired && nowMs - entry.RailsDownSince >= UnlinkHoldMs)
                {
                    entry.UnlinkFired = true;
                    return new JoyConGestureAction(JoyConGestureKind.Unlink, id, 0);
                }
                return JoyConGestureAction.None;
            }

            bool risingEdge = shoulderDown && !entry.ShoulderDown;
            entry.ShoulderDown = shoulderDown;
            if (!risingEdge) return JoyConGestureAction.None;
            entry.ShoulderPressedAt = nowMs;
            foreach (var pair in entries)
            {
                var other = pair.Value;
                if (pair.Key == id || other.Linked || other.IsLeft == isLeft) continue;
                if (other.ShoulderPressedAt == long.MinValue || nowMs - other.ShoulderPressedAt > LinkWindowMs) continue;
                entry.ShoulderPressedAt = other.ShoulderPressedAt = long.MinValue;
                return isLeft ? new(JoyConGestureKind.Link, id, pair.Key) : new(JoyConGestureKind.Link, pair.Key, id);
            }
            return JoyConGestureAction.None;
        }
    }

    /// <summary>Drops a disconnected half.</summary>
    internal void Forget(ulong id)
    {
        lock (gate) entries.Remove(id);
    }

    internal void Clear()
    {
        lock (gate) entries.Clear();
    }
}

/// <summary>
/// Session-only memory of pairs the user explicitly unlinked while automatic
/// pairing is on. Automatic pairing never re-joins a suppressed pair; any
/// explicit link of either device (request, gesture or UI) lifts it for that
/// device, and it is not persisted, so an app restart starts clean.
/// </summary>
internal sealed class JoyConAutoPairSuppression<T>
{
    private readonly object gate = new();
    private readonly HashSet<(T Left, T Right)> pairs = new();

    internal void Suppress(T left, T right) { lock (gate) pairs.Add((left, right)); }

    /// <summary>Lifts every suppression that involves either device.</summary>
    internal void Lift(T left, T right)
    {
        var eq = EqualityComparer<T>.Default;
        lock (gate) pairs.RemoveWhere(pair => eq.Equals(pair.Left, left) || eq.Equals(pair.Right, left) ||
            eq.Equals(pair.Left, right) || eq.Equals(pair.Right, right));
    }

    internal bool IsSuppressed(T left, T right) { lock (gate) return pairs.Contains((left, right)); }
    internal int Count { get { lock (gate) return pairs.Count; } }
    internal void Clear() { lock (gate) pairs.Clear(); }

    /// <summary>
    /// First (left, right) combination, scanning both lists in the given
    /// order, that is not suppressed.
    /// </summary>
    internal bool TrySelect<TItem>(IReadOnlyList<TItem> lefts, IReadOnlyList<TItem> rights,
        Func<TItem, T> identity, out TItem left, out TItem right)
    {
        lock (gate)
        {
            foreach (var l in lefts)
                foreach (var r in rights)
                    if (!pairs.Contains((identity(l), identity(r)))) { left = l; right = r; return true; }
        }
        left = default;
        right = default;
        return false;
    }
}
