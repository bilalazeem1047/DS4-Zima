using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

namespace DS4Windows.InputDevices
{
    /// <summary>
    /// hid.dll HidP_* parser bindings used by the generic HID gamepad. The
    /// structs mirror the x86/x64 layouts of HIDP_BUTTON_CAPS and
    /// HIDP_VALUE_CAPS (72 bytes each).
    /// </summary>
    internal static class GenericHidNative
    {
        internal const short HidP_Input = 0;
        internal const int HIDP_STATUS_SUCCESS = 0x00110000;
        internal const int HIDP_STATUS_USAGE_NOT_FOUND = unchecked((int)0xC0110004);
        internal const int HIDP_STATUS_INCOMPATIBLE_REPORT_ID = unchecked((int)0xC0110003);

        [StructLayout(LayoutKind.Explicit, Size = 72)]
        internal struct HIDP_BUTTON_CAPS
        {
            [FieldOffset(0)] internal ushort UsagePage;
            [FieldOffset(2)] internal byte ReportID;
            [FieldOffset(3)] internal byte IsAlias;
            [FieldOffset(6)] internal ushort LinkCollection;
            [FieldOffset(12)] internal byte IsRange;
            [FieldOffset(56)] internal ushort UsageMin;   // or Usage when !IsRange
            [FieldOffset(58)] internal ushort UsageMax;
        }

        [StructLayout(LayoutKind.Explicit, Size = 72)]
        internal struct HIDP_VALUE_CAPS
        {
            [FieldOffset(0)] internal ushort UsagePage;
            [FieldOffset(2)] internal byte ReportID;
            [FieldOffset(3)] internal byte IsAlias;
            [FieldOffset(6)] internal ushort LinkCollection;
            [FieldOffset(12)] internal byte IsRange;
            [FieldOffset(16)] internal byte HasNull;
            [FieldOffset(18)] internal ushort BitSize;
            [FieldOffset(20)] internal ushort ReportCount;
            [FieldOffset(40)] internal int LogicalMin;
            [FieldOffset(44)] internal int LogicalMax;
            [FieldOffset(48)] internal int PhysicalMin;
            [FieldOffset(52)] internal int PhysicalMax;
            [FieldOffset(56)] internal ushort UsageMin;   // or Usage when !IsRange
            [FieldOffset(58)] internal ushort UsageMax;
        }

        [DllImport("hid.dll")]
        internal static extern int HidP_GetButtonCaps(short reportType,
            [Out] HIDP_BUTTON_CAPS[] buttonCaps, ref ushort buttonCapsLength, IntPtr preparsedData);

        [DllImport("hid.dll")]
        internal static extern int HidP_GetValueCaps(short reportType,
            [Out] HIDP_VALUE_CAPS[] valueCaps, ref ushort valueCapsLength, IntPtr preparsedData);

        [DllImport("hid.dll")]
        internal static extern int HidP_GetUsages(short reportType, ushort usagePage,
            ushort linkCollection, [Out] ushort[] usageList, ref uint usageLength,
            IntPtr preparsedData, byte[] report, uint reportLength);

        [DllImport("hid.dll")]
        internal static extern int HidP_GetUsageValue(short reportType, ushort usagePage,
            ushort linkCollection, ushort usage, out uint usageValue,
            IntPtr preparsedData, byte[] report, uint reportLength);

        [DllImport("hid.dll")]
        internal static extern uint HidP_MaxUsageListLength(short reportType, ushort usagePage,
            IntPtr preparsedData);

        /// <summary>
        /// Reads the input capabilities from the preparsed data of an open
        /// device. Range caps are expanded to one entry per usage.
        /// </summary>
        internal static GenericHidCapabilities ReadCapabilities(IntPtr preparsedData,
            int vendorId, int productId, string productName)
        {
            var hidCaps = default(NativeMethods.HIDP_CAPS);
            NativeMethods.HidP_GetCaps(preparsedData, ref hidCaps);

            var caps = new GenericHidCapabilities
            {
                VendorId = vendorId,
                ProductId = productId,
                ProductName = productName ?? string.Empty,
                TopUsagePage = hidCaps.UsagePage,
                TopUsage = hidCaps.Usage,
                InputReportLength = hidCaps.InputReportByteLength,
                OutputReportLength = hidCaps.OutputReportByteLength,
                FeatureReportLength = hidCaps.FeatureReportByteLength,
            };

            ushort buttonCount = (ushort)Math.Max(0, (int)hidCaps.NumberInputButtonCaps);
            if (buttonCount > 0)
            {
                var buttonCaps = new HIDP_BUTTON_CAPS[buttonCount];
                ushort length = buttonCount;
                if (HidP_GetButtonCaps(HidP_Input, buttonCaps, ref length, preparsedData) == HIDP_STATUS_SUCCESS)
                {
                    for (int i = 0; i < length; i++)
                    {
                        HIDP_BUTTON_CAPS c = buttonCaps[i];
                        caps.Buttons.Add(new GenericHidButtonCap
                        {
                            UsagePage = c.UsagePage,
                            UsageMin = c.UsageMin,
                            UsageMax = c.IsRange != 0 ? c.UsageMax : c.UsageMin,
                            ReportId = c.ReportID,
                            LinkCollection = c.LinkCollection,
                        });
                    }
                }
            }

            ushort valueCount = (ushort)Math.Max(0, (int)hidCaps.NumberInputValueCaps);
            if (valueCount > 0)
            {
                var valueCaps = new HIDP_VALUE_CAPS[valueCount];
                ushort length = valueCount;
                if (HidP_GetValueCaps(HidP_Input, valueCaps, ref length, preparsedData) == HIDP_STATUS_SUCCESS)
                {
                    for (int i = 0; i < length; i++)
                    {
                        HIDP_VALUE_CAPS c = valueCaps[i];
                        ushort last = c.IsRange != 0 ? c.UsageMax : c.UsageMin;
                        for (int usage = c.UsageMin; usage <= last; usage++)
                        {
                            caps.Values.Add(new GenericHidValueCap
                            {
                                UsagePage = c.UsagePage,
                                Usage = (ushort)usage,
                                ReportId = c.ReportID,
                                LinkCollection = c.LinkCollection,
                                BitSize = c.BitSize,
                                LogicalMin = c.LogicalMin,
                                LogicalMax = c.LogicalMax,
                                PhysicalMin = c.PhysicalMin,
                                PhysicalMax = c.PhysicalMax,
                                HasNull = c.HasNull != 0,
                            });
                        }
                    }
                }
            }

            return caps;
        }
    }
}
