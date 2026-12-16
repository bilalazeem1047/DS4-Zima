using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Xml.Linq;

namespace DS4Windows.InputDevices
{
    /// <summary>DS4 control a generic HID button is routed to.</summary>
    public enum GenericHidButtonTarget
    {
        None = 0,
        Cross, Circle, Square, Triangle,
        L1, R1, L2, R2, L3, R3,
        Share, Options, PS, TouchpadClick, Capture,
        DpadUp, DpadDown, DpadLeft, DpadRight,
    }

    /// <summary>DS4 axis a generic HID axis usage is routed to.</summary>
    public enum GenericHidAxisTarget
    {
        None = 0,
        LX, LY, RX, RY, L2, R2,
    }

    public enum GenericHidMappingSource
    {
        Automatic,
        BuiltInPreset,
        UserFile,
    }

    /// <summary>One axis usage (Generic Desktop page) routed to a DS4 axis.</summary>
    public sealed class GenericHidAxisMapping
    {
        public ushort Usage { get; set; }
        public GenericHidAxisTarget Target { get; set; }
        public bool Invert { get; set; }

        public GenericHidAxisMapping() { }

        public GenericHidAxisMapping(ushort usage, GenericHidAxisTarget target, bool invert = false)
        {
            Usage = usage;
            Target = target;
            Invert = invert;
        }
    }

    /// <summary>
    /// Describes how the buttons, axes and hat of one generic HID gamepad
    /// (keyed by VID:PID) become DS4State controls. Button numbers are the
    /// 1-based HID usages on the Button page (0x09), the same numbers joy.cpl
    /// shows as "Button 1".
    /// </summary>
    public sealed class GenericHidMapping
    {
        public const ushort UsageX = 0x30, UsageY = 0x31, UsageZ = 0x32,
            UsageRx = 0x33, UsageRy = 0x34, UsageRz = 0x35,
            UsageSlider = 0x36, UsageDial = 0x37, UsageWheel = 0x38, UsageHat = 0x39;

        public const int NyxVendorId = 0x11EC;
        public const int NyxProductId = 0xA7E1;
        public const string NyxName = "Nyx Joy-Con";

        // Order used by the automatic mapping (XInput/DS4-like face order).
        private static readonly GenericHidButtonTarget[] AutomaticButtonOrder =
        {
            GenericHidButtonTarget.Cross, GenericHidButtonTarget.Circle,
            GenericHidButtonTarget.Square, GenericHidButtonTarget.Triangle,
            GenericHidButtonTarget.L1, GenericHidButtonTarget.R1,
            GenericHidButtonTarget.L2, GenericHidButtonTarget.R2,
            GenericHidButtonTarget.Share, GenericHidButtonTarget.Options,
            GenericHidButtonTarget.L3, GenericHidButtonTarget.R3,
            GenericHidButtonTarget.PS, GenericHidButtonTarget.TouchpadClick,
        };

        public int VendorId { get; set; }
        public int ProductId { get; set; }
        public string Name { get; set; } = string.Empty;
        public bool HatToDpad { get; set; } = true;
        public Dictionary<int, GenericHidButtonTarget> Buttons { get; } = new();
        public List<GenericHidAxisMapping> Axes { get; } = new();

        public static string KeyFor(int vendorId, int productId) =>
            $"{vendorId:X4}:{productId:X4}";

        public string Key => KeyFor(VendorId, ProductId);

        public GenericHidMapping Clone()
        {
            var copy = new GenericHidMapping
            {
                VendorId = VendorId,
                ProductId = ProductId,
                Name = Name,
                HatToDpad = HatToDpad,
            };
            foreach (var pair in Buttons)
                copy.Buttons[pair.Key] = pair.Value;
            foreach (GenericHidAxisMapping axis in Axes)
                copy.Axes.Add(new GenericHidAxisMapping(axis.Usage, axis.Target, axis.Invert));
            return copy;
        }

        public static bool IsNyx(int vendorId, int productId) =>
            vendorId == NyxVendorId && productId == NyxProductId;

        /// <summary>
        /// Built-in preset for the hekate Nyx "Joy-Con as USB gamepad" mode.
        /// The real Nyx descriptor was not available when this was written; the
        /// layout assumes a typical Switch HID gamepad (16 buttons, hat, X/Y and
        /// Z/Rz sticks). Corrections go into GenericHidMappings.xml.
        /// </summary>
        public static GenericHidMapping CreateNyxPreset()
        {
            var map = new GenericHidMapping
            {
                VendorId = NyxVendorId,
                ProductId = NyxProductId,
                Name = NyxName,
                HatToDpad = true,
            };

            // Nintendo face buttons keep their physical positions, so Y (left)
            // is Square, B (bottom) is Cross, A (right) is Circle, X (top) is Triangle.
            map.Buttons[1] = GenericHidButtonTarget.Square;        // Y
            map.Buttons[2] = GenericHidButtonTarget.Cross;         // B
            map.Buttons[3] = GenericHidButtonTarget.Circle;        // A
            map.Buttons[4] = GenericHidButtonTarget.Triangle;      // X
            map.Buttons[5] = GenericHidButtonTarget.L1;            // L
            map.Buttons[6] = GenericHidButtonTarget.R1;            // R
            map.Buttons[7] = GenericHidButtonTarget.L2;            // ZL
            map.Buttons[8] = GenericHidButtonTarget.R2;            // ZR
            map.Buttons[9] = GenericHidButtonTarget.Share;         // Minus
            map.Buttons[10] = GenericHidButtonTarget.Options;      // Plus
            map.Buttons[11] = GenericHidButtonTarget.L3;           // Left stick click
            map.Buttons[12] = GenericHidButtonTarget.R3;           // Right stick click
            map.Buttons[13] = GenericHidButtonTarget.PS;           // Home
            map.Buttons[14] = GenericHidButtonTarget.TouchpadClick; // Capture

            map.Axes.Add(new GenericHidAxisMapping(UsageX, GenericHidAxisTarget.LX));
            map.Axes.Add(new GenericHidAxisMapping(UsageY, GenericHidAxisTarget.LY));
            map.Axes.Add(new GenericHidAxisMapping(UsageZ, GenericHidAxisTarget.RX));
            map.Axes.Add(new GenericHidAxisMapping(UsageRz, GenericHidAxisTarget.RY));
            return map;
        }

        public static bool TryGetBuiltIn(int vendorId, int productId, out GenericHidMapping mapping)
        {
            if (IsNyx(vendorId, productId))
            {
                mapping = CreateNyxPreset();
                return true;
            }

            mapping = null;
            return false;
        }

        /// <summary>
        /// Automatic mapping for any other gamepad: the first four axes (in
        /// report order) become the sticks, a fifth and sixth become the
        /// triggers, the hat is the D-pad and buttons follow a fixed order.
        /// </summary>
        public static GenericHidMapping CreateAutomatic(int vendorId, int productId,
            string name, IEnumerable<ushort> axisUsagesInReportOrder, int buttonCount)
        {
            var map = new GenericHidMapping
            {
                VendorId = vendorId,
                ProductId = productId,
                Name = name ?? string.Empty,
                HatToDpad = true,
            };

            GenericHidAxisTarget[] order =
            {
                GenericHidAxisTarget.LX, GenericHidAxisTarget.LY,
                GenericHidAxisTarget.RX, GenericHidAxisTarget.RY,
                GenericHidAxisTarget.L2, GenericHidAxisTarget.R2,
            };

            int index = 0;
            var seen = new HashSet<ushort>();
            foreach (ushort usage in axisUsagesInReportOrder ?? Array.Empty<ushort>())
            {
                if (index >= order.Length)
                    break;
                // Generic Desktop X..Wheel only; the hat is handled separately.
                if (usage < UsageX || usage > UsageWheel || !seen.Add(usage))
                    continue;
                map.Axes.Add(new GenericHidAxisMapping(usage, order[index++]));
            }

            int count = Math.Min(buttonCount, AutomaticButtonOrder.Length);
            for (int i = 0; i < count; i++)
                map.Buttons[i + 1] = AutomaticButtonOrder[i];
            return map;
        }

        /// <summary>
        /// Picks the mapping for a device: an entry saved by the user wins,
        /// then a built-in preset, then the automatic mapping.
        /// </summary>
        public static GenericHidMapping Select(int vendorId, int productId, string name,
            IEnumerable<ushort> axisUsagesInReportOrder, int buttonCount,
            GenericHidMappingStore store, out GenericHidMappingSource source)
        {
            if (store != null && store.TryGet(vendorId, productId, out GenericHidMapping saved))
            {
                source = GenericHidMappingSource.UserFile;
                return saved.Clone();
            }

            if (TryGetBuiltIn(vendorId, productId, out GenericHidMapping preset))
            {
                source = GenericHidMappingSource.BuiltInPreset;
                return preset;
            }

            source = GenericHidMappingSource.Automatic;
            return CreateAutomatic(vendorId, productId, name, axisUsagesInReportOrder, buttonCount);
        }

        /// <summary>
        /// Writes this mapping into a DS4State. <paramref name="buttons"/> is
        /// indexed from 0 for HID button 1. <paramref name="axisValues"/> holds
        /// the normalised (0..255, 128 centre) value per Generic Desktop usage.
        /// </summary>
        public void Apply(DS4State state, ReadOnlySpan<bool> buttons,
            IReadOnlyDictionary<ushort, byte> axisValues, GenericHidHatDirection hat)
        {
            state.Square = state.Cross = state.Circle = state.Triangle = false;
            state.L1 = state.R1 = state.L3 = state.R3 = false;
            state.L2Btn = state.R2Btn = false;
            state.Share = state.Options = state.PS = state.TouchButton = state.Capture = false;
            state.DpadUp = state.DpadDown = state.DpadLeft = state.DpadRight = false;
            state.LX = state.LY = state.RX = state.RY = 128;
            state.L2 = state.R2 = 0;

            byte l2 = 0, r2 = 0;
            foreach (GenericHidAxisMapping axis in Axes)
            {
                if (axis.Target == GenericHidAxisTarget.None ||
                    axisValues == null || !axisValues.TryGetValue(axis.Usage, out byte value))
                    continue;

                if (axis.Invert)
                    value = (byte)(255 - value);

                switch (axis.Target)
                {
                    case GenericHidAxisTarget.LX: state.LX = value; break;
                    case GenericHidAxisTarget.LY: state.LY = value; break;
                    case GenericHidAxisTarget.RX: state.RX = value; break;
                    case GenericHidAxisTarget.RY: state.RY = value; break;
                    case GenericHidAxisTarget.L2: l2 = Math.Max(l2, value); break;
                    case GenericHidAxisTarget.R2: r2 = Math.Max(r2, value); break;
                }
            }

            foreach (var pair in Buttons)
            {
                int index = pair.Key - 1;
                if (index < 0 || index >= buttons.Length || !buttons[index])
                    continue;

                switch (pair.Value)
                {
                    case GenericHidButtonTarget.Cross: state.Cross = true; break;
                    case GenericHidButtonTarget.Circle: state.Circle = true; break;
                    case GenericHidButtonTarget.Square: state.Square = true; break;
                    case GenericHidButtonTarget.Triangle: state.Triangle = true; break;
                    case GenericHidButtonTarget.L1: state.L1 = true; break;
                    case GenericHidButtonTarget.R1: state.R1 = true; break;
                    case GenericHidButtonTarget.L2: l2 = 255; break;
                    case GenericHidButtonTarget.R2: r2 = 255; break;
                    case GenericHidButtonTarget.L3: state.L3 = true; break;
                    case GenericHidButtonTarget.R3: state.R3 = true; break;
                    case GenericHidButtonTarget.Share: state.Share = true; break;
                    case GenericHidButtonTarget.Options: state.Options = true; break;
                    case GenericHidButtonTarget.PS: state.PS = true; break;
                    case GenericHidButtonTarget.TouchpadClick: state.TouchButton = true; break;
                    case GenericHidButtonTarget.Capture: state.Capture = true; break;
                    case GenericHidButtonTarget.DpadUp: state.DpadUp = true; break;
                    case GenericHidButtonTarget.DpadDown: state.DpadDown = true; break;
                    case GenericHidButtonTarget.DpadLeft: state.DpadLeft = true; break;
                    case GenericHidButtonTarget.DpadRight: state.DpadRight = true; break;
                }
            }

            if (HatToDpad)
            {
                GenericHidReportMath.HatToDpad(hat, out bool up, out bool down, out bool left, out bool right);
                state.DpadUp |= up;
                state.DpadDown |= down;
                state.DpadLeft |= left;
                state.DpadRight |= right;
            }

            state.L2 = state.L2Raw = l2;
            state.R2 = state.R2Raw = r2;
            // Analog triggers also raise the digital flag once clearly pressed.
            state.L2Btn = l2 >= 0x80;
            state.R2Btn = r2 >= 0x80;
        }

        /// <summary>Human readable mapping listing for the log.</summary>
        public string Describe()
        {
            var parts = new List<string>
            {
                "buttons: " + (Buttons.Count == 0 ? "none" : string.Join(", ",
                    Buttons.OrderBy(b => b.Key).Select(b => $"{b.Key}={b.Value}"))),
                "axes: " + (Axes.Count == 0 ? "none" : string.Join(", ",
                    Axes.Select(a => $"0x{a.Usage:X2}->{a.Target}{(a.Invert ? " (inverted)" : string.Empty)}"))),
                "hat to d-pad: " + HatToDpad,
            };
            return string.Join("; ", parts);
        }

        // ---- XML ----

        private const string RootName = "GenericHidMappings";
        private const string DeviceName = "Device";

        public XElement ToXml()
        {
            var device = new XElement(DeviceName,
                new XAttribute("VendorId", VendorId.ToString("X4", CultureInfo.InvariantCulture)),
                new XAttribute("ProductId", ProductId.ToString("X4", CultureInfo.InvariantCulture)),
                new XAttribute("Name", Name ?? string.Empty),
                new XAttribute("HatToDpad", HatToDpad ? "true" : "false"));

            foreach (var pair in Buttons.OrderBy(b => b.Key))
            {
                device.Add(new XElement("Button",
                    new XAttribute("Number", pair.Key.ToString(CultureInfo.InvariantCulture)),
                    new XAttribute("Target", pair.Value.ToString())));
            }

            foreach (GenericHidAxisMapping axis in Axes)
            {
                device.Add(new XElement("Axis",
                    new XAttribute("Usage", "0x" + axis.Usage.ToString("X2", CultureInfo.InvariantCulture)),
                    new XAttribute("Target", axis.Target.ToString()),
                    new XAttribute("Invert", axis.Invert ? "true" : "false")));
            }

            return device;
        }

        public static bool TryFromXml(XElement device, out GenericHidMapping mapping)
        {
            mapping = null;
            if (device == null || device.Name.LocalName != DeviceName ||
                !TryParseHex((string)device.Attribute("VendorId"), out int vid) ||
                !TryParseHex((string)device.Attribute("ProductId"), out int pid))
                return false;

            var result = new GenericHidMapping
            {
                VendorId = vid,
                ProductId = pid,
                Name = (string)device.Attribute("Name") ?? string.Empty,
                HatToDpad = !bool.TryParse((string)device.Attribute("HatToDpad"), out bool hat) || hat,
            };

            foreach (XElement button in device.Elements("Button"))
            {
                if (int.TryParse((string)button.Attribute("Number"), NumberStyles.Integer,
                        CultureInfo.InvariantCulture, out int number) && number > 0 &&
                    Enum.TryParse((string)button.Attribute("Target"), true,
                        out GenericHidButtonTarget target) && Enum.IsDefined(target))
                {
                    result.Buttons[number] = target;
                }
            }

            foreach (XElement axis in device.Elements("Axis"))
            {
                if (TryParseUsage((string)axis.Attribute("Usage"), out ushort usage) &&
                    Enum.TryParse((string)axis.Attribute("Target"), true,
                        out GenericHidAxisTarget target) && Enum.IsDefined(target))
                {
                    bool invert = bool.TryParse((string)axis.Attribute("Invert"), out bool inv) && inv;
                    result.Axes.Add(new GenericHidAxisMapping(usage, target, invert));
                }
            }

            mapping = result;
            return true;
        }

        internal static XDocument ToDocument(IEnumerable<GenericHidMapping> mappings)
        {
            var root = new XElement(RootName, new XAttribute("Version", "1"));
            foreach (GenericHidMapping mapping in mappings.OrderBy(m => m.Key, StringComparer.Ordinal))
                root.Add(mapping.ToXml());
            return new XDocument(new XDeclaration("1.0", "utf-8", null), root);
        }

        internal static bool TryParseHex(string text, out int value)
        {
            value = 0;
            if (string.IsNullOrWhiteSpace(text))
                return false;
            text = text.Trim();
            if (text.StartsWith("0x", StringComparison.OrdinalIgnoreCase))
                text = text.Substring(2);
            return int.TryParse(text, NumberStyles.AllowHexSpecifier,
                CultureInfo.InvariantCulture, out value) && value >= 0 && value <= 0xFFFF;
        }

        private static bool TryParseUsage(string text, out ushort usage)
        {
            usage = 0;
            if (string.IsNullOrWhiteSpace(text))
                return false;
            text = text.Trim();
            bool ok;
            int value;
            if (text.StartsWith("0x", StringComparison.OrdinalIgnoreCase))
                ok = TryParseHex(text, out value);
            else
                ok = int.TryParse(text, NumberStyles.Integer, CultureInfo.InvariantCulture, out value) &&
                    value >= 0 && value <= 0xFFFF;
            usage = (ushort)value;
            return ok;
        }
    }

    /// <summary>
    /// User mappings loaded from and saved to GenericHidMappings.xml, keyed by
    /// VID:PID.
    /// </summary>
    public sealed class GenericHidMappingStore
    {
        public const string FileName = "GenericHidMappings.xml";

        private readonly Dictionary<string, GenericHidMapping> mappings =
            new(StringComparer.OrdinalIgnoreCase);

        public IEnumerable<GenericHidMapping> Mappings => mappings.Values;

        public bool TryGet(int vendorId, int productId, out GenericHidMapping mapping) =>
            mappings.TryGetValue(GenericHidMapping.KeyFor(vendorId, productId), out mapping);

        public void Set(GenericHidMapping mapping) =>
            mappings[mapping.Key] = mapping.Clone();

        public string ToXml() =>
            GenericHidMapping.ToDocument(mappings.Values).ToString();

        /// <summary>Parses a mapping file; malformed device entries are skipped.</summary>
        public static GenericHidMappingStore FromXml(string xml)
        {
            var store = new GenericHidMappingStore();
            if (string.IsNullOrWhiteSpace(xml))
                return store;

            XDocument doc = XDocument.Parse(xml);
            foreach (XElement device in doc.Root?.Elements("Device") ?? Enumerable.Empty<XElement>())
            {
                if (GenericHidMapping.TryFromXml(device, out GenericHidMapping mapping))
                    store.mappings[mapping.Key] = mapping;
            }

            return store;
        }

        /// <summary>Loads the file; a missing or unreadable file yields an empty store.</summary>
        public static GenericHidMappingStore Load(string path, Action<string> log = null)
        {
            try
            {
                if (!string.IsNullOrEmpty(path) && File.Exists(path))
                    return FromXml(File.ReadAllText(path));
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or
                System.Xml.XmlException)
            {
                log?.Invoke($"Could not read {FileName}: {ex.Message}");
            }

            return new GenericHidMappingStore();
        }

        public bool Save(string path, Action<string> log = null)
        {
            try
            {
                string directory = Path.GetDirectoryName(path);
                if (!string.IsNullOrEmpty(directory))
                    Directory.CreateDirectory(directory);
                string temp = path + ".tmp";
                File.WriteAllText(temp, ToXml());
                File.Move(temp, path, overwrite: true);
                return true;
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                log?.Invoke($"Could not write {FileName}: {ex.Message}");
                return false;
            }
        }
    }
}
