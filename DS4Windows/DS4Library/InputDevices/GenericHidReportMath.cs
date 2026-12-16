using System;

namespace DS4Windows.InputDevices
{
    /// <summary>Eight-way hat switch direction plus the neutral (released) state.</summary>
    public enum GenericHidHatDirection
    {
        Neutral = 0,
        North,
        NorthEast,
        East,
        SouthEast,
        South,
        SouthWest,
        West,
        NorthWest,
    }

    /// <summary>
    /// Pure HID value helpers for the generic gamepad path. Everything here is
    /// free of native calls so it can be unit tested without a device.
    /// </summary>
    public static class GenericHidReportMath
    {
        /// <summary>
        /// Converts the unscaled value returned by HidP_GetUsageValue into a
        /// signed integer. The raw value is masked to <paramref name="bitSize"/>
        /// and sign-extended only when the logical minimum is negative, which
        /// is correct whether or not the driver already sign-extended it.
        /// </summary>
        public static long ToSignedRaw(uint rawValue, int bitSize, int logicalMin)
        {
            int bits = Math.Clamp(bitSize <= 0 ? 32 : bitSize, 1, 32);
            ulong mask = bits >= 32 ? 0xFFFFFFFFUL : (1UL << bits) - 1UL;
            ulong masked = (ulong)rawValue & mask;
            if (logicalMin < 0)
            {
                ulong signBit = 1UL << (bits - 1);
                if ((masked & signBit) != 0)
                    return (long)masked - (long)(mask + 1UL);
            }

            return (long)masked;
        }

        /// <summary>
        /// Resolves quirky logical ranges. Returns the effective (min, max) with
        /// min &lt;= max and whether the axis is reversed (declared Min &gt; Max).
        /// A descriptor such as Logical Min 0 / Logical Max 0xFF in a one byte
        /// item is parsed as 0..-1; that case is treated as unsigned 0..255.
        /// </summary>
        public static (long Min, long Max, bool Reversed) ResolveRange(
            int logicalMin, int logicalMax, int bitSize)
        {
            long min = logicalMin;
            long max = logicalMax;
            if (max < 0 && min >= 0)
            {
                int bits = Math.Clamp(bitSize <= 0 ? 32 : bitSize, 1, 32);
                ulong mask = bits >= 32 ? 0xFFFFFFFFUL : (1UL << bits) - 1UL;
                long unsignedMax = unchecked((long)((ulong)(uint)logicalMax & mask));
                // Only when the minimum sits in the lower half of the unsigned
                // range; otherwise (e.g. 127..-128) it is a genuinely reversed
                // signed axis.
                if (min * 2 <= unsignedMax)
                    max = unsignedMax;
            }

            if (min > max)
                return (max, min, true);
            return (min, max, false);
        }

        /// <summary>
        /// Normalises a raw axis value to 0..255 with 128 at the centre of the
        /// logical range. Out of range values are clamped.
        /// </summary>
        public static byte NormalizeAxis(uint rawValue, int bitSize, int logicalMin,
            int logicalMax, bool invert = false)
        {
            var (min, max, reversed) = ResolveRange(logicalMin, logicalMax, bitSize);
            if (max == min)
                return 128;

            // Sign extension depends on the declared minimum; for reversed
            // descriptors the declared minimum is the larger value, so use the
            // effective minimum to decide whether the field is signed.
            long value = ToSignedRaw(rawValue, bitSize, (int)Math.Min(min, int.MaxValue));
            double t = (double)(value - min) / (max - min);
            if (t < 0.0) t = 0.0;
            else if (t > 1.0) t = 1.0;
            if (reversed ^ invert)
                t = 1.0 - t;
            return (byte)Math.Round(t * 255.0, MidpointRounding.AwayFromZero);
        }

        /// <summary>
        /// Decodes a hat switch value. Values outside the logical range are the
        /// neutral state. Four-position hats are N/E/S/W, eight-position hats
        /// are clockwise from north starting at the logical minimum.
        /// </summary>
        public static GenericHidHatDirection DecodeHat(uint rawValue, int bitSize,
            int logicalMin, int logicalMax)
        {
            var (min, max, _) = ResolveRange(logicalMin, logicalMax, bitSize);
            long value = ToSignedRaw(rawValue, bitSize, (int)Math.Min(min, int.MaxValue));
            if (value < min || value > max)
                return GenericHidHatDirection.Neutral;

            long count = max - min + 1;
            if (count < 2)
                return GenericHidHatDirection.Neutral;

            long index = value - min;
            // Angle in 1/360ths of a turn, clockwise from north, then snapped
            // to the nearest 45 degree step.
            int step = (int)Math.Round(index * 8.0 / count, MidpointRounding.AwayFromZero) % 8;
            if (count == 4)
                step = (int)index * 2;
            return (GenericHidHatDirection)(step + 1);
        }

        public static void HatToDpad(GenericHidHatDirection hat,
            out bool up, out bool down, out bool left, out bool right)
        {
            up = hat is GenericHidHatDirection.North or GenericHidHatDirection.NorthEast or
                GenericHidHatDirection.NorthWest;
            down = hat is GenericHidHatDirection.South or GenericHidHatDirection.SouthEast or
                GenericHidHatDirection.SouthWest;
            left = hat is GenericHidHatDirection.West or GenericHidHatDirection.NorthWest or
                GenericHidHatDirection.SouthWest;
            right = hat is GenericHidHatDirection.East or GenericHidHatDirection.NorthEast or
                GenericHidHatDirection.SouthEast;
        }
    }
}
