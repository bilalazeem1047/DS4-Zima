using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;

namespace DS4Windows.InputDevices
{
    /// <summary>One input value usage (axis, hat, slider...) from the HID preparsed data.</summary>
    public sealed class GenericHidValueCap
    {
        public ushort UsagePage { get; init; }
        public ushort Usage { get; init; }
        public byte ReportId { get; init; }
        public ushort LinkCollection { get; init; }
        public ushort BitSize { get; init; }
        public int LogicalMin { get; init; }
        public int LogicalMax { get; init; }
        public int PhysicalMin { get; init; }
        public int PhysicalMax { get; init; }
        public bool HasNull { get; init; }

        public bool IsHat => UsagePage == 0x01 && Usage == GenericHidMapping.UsageHat;

        public static string UsageName(ushort usagePage, ushort usage)
        {
            if (usagePage != 0x01)
                return $"page 0x{usagePage:X2} usage 0x{usage:X2}";
            return usage switch
            {
                0x30 => "X",
                0x31 => "Y",
                0x32 => "Z",
                0x33 => "Rx",
                0x34 => "Ry",
                0x35 => "Rz",
                0x36 => "Slider",
                0x37 => "Dial",
                0x38 => "Wheel",
                0x39 => "Hat",
                _ => $"usage 0x{usage:X2}",
            };
        }
    }

    /// <summary>One group of input button usages from the HID preparsed data.</summary>
    public sealed class GenericHidButtonCap
    {
        public ushort UsagePage { get; init; }
        public ushort UsageMin { get; init; }
        public ushort UsageMax { get; init; }
        public byte ReportId { get; init; }
        public ushort LinkCollection { get; init; }
    }

    /// <summary>Managed copy of the capabilities relevant to a generic gamepad.</summary>
    public sealed class GenericHidCapabilities
    {
        public int VendorId { get; init; }
        public int ProductId { get; init; }
        public string ProductName { get; init; } = string.Empty;
        public ushort TopUsagePage { get; init; }
        public ushort TopUsage { get; init; }
        public int InputReportLength { get; init; }
        public int OutputReportLength { get; init; }
        public int FeatureReportLength { get; init; }
        public List<GenericHidValueCap> Values { get; } = new();
        public List<GenericHidButtonCap> Buttons { get; } = new();

        /// <summary>Highest Button page (0x09) usage number present, which sizes the button array.</summary>
        public int ButtonCount => Buttons.Where(b => b.UsagePage == 0x09)
            .Select(b => (int)b.UsageMax).DefaultIfEmpty(0).Max();

        public IEnumerable<ushort> AxisUsagesInReportOrder =>
            Values.Where(v => v.UsagePage == 0x01 && !v.IsHat).Select(v => v.Usage);

        public GenericHidValueCap FindValue(ushort usagePage, ushort usage) =>
            Values.FirstOrDefault(v => v.UsagePage == usagePage && v.Usage == usage);

        /// <summary>Multi-line description for the INFO log: usages, ranges, button count, report length.</summary>
        public string Describe()
        {
            var sb = new StringBuilder();
            sb.Append(CultureInfo.InvariantCulture,
                $"Generic HID gamepad {VendorId:X4}:{ProductId:X4} \"{ProductName}\": top-level usage page 0x{TopUsagePage:X2} usage 0x{TopUsage:X2}, ");
            sb.Append(CultureInfo.InvariantCulture,
                $"input report {InputReportLength} bytes (output {OutputReportLength}, feature {FeatureReportLength}), ");
            sb.Append(CultureInfo.InvariantCulture,
                $"{ButtonCount} buttons, {Values.Count} value usages");

            foreach (GenericHidValueCap v in Values)
            {
                sb.Append(CultureInfo.InvariantCulture,
                    $"\n  value {GenericHidValueCap.UsageName(v.UsagePage, v.Usage)} (page 0x{v.UsagePage:X2} usage 0x{v.Usage:X2}) report {v.ReportId} link {v.LinkCollection} bits {v.BitSize} logical {v.LogicalMin}..{v.LogicalMax} physical {v.PhysicalMin}..{v.PhysicalMax}{(v.HasNull ? " null-state" : string.Empty)}");
            }

            foreach (GenericHidButtonCap b in Buttons)
            {
                sb.Append(CultureInfo.InvariantCulture,
                    $"\n  buttons page 0x{b.UsagePage:X2} usages {b.UsageMin}..{b.UsageMax} report {b.ReportId} link {b.LinkCollection}");
            }

            return sb.ToString();
        }
    }
}
