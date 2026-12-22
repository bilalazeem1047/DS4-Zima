using System.Collections.Generic;
using System.Text.Json.Nodes;
using DS4Windows;

namespace DS4WinWPF.DS4Control.Zima
{
    /// <summary>
    /// Protocol v1.2 shapes for per-family controller support
    /// (docs/zima/api.md). Pure, so they can be unit tested.
    /// </summary>
    internal static class ZimaDeviceSupport
    {
        internal static readonly (ControllerSupportFamily Family, string Name)[] Families =
        {
            (ControllerSupportFamily.DualShock4, "DS4"),
            (ControllerSupportFamily.DualSense, "DualSense"),
            (ControllerSupportFamily.SwitchPro, "SwitchPro"),
            (ControllerSupportFamily.JoyCon, "JoyCon"),
            (ControllerSupportFamily.GenericHid, "GenericHid"),
            (ControllerSupportFamily.DualShock3, "DS3"),
            (ControllerSupportFamily.GameCube, "GameCube"),
        };

        internal static bool TryParseFamily(string name, out ControllerSupportFamily family)
        {
            foreach (var entry in Families)
            {
                if (entry.Name == name)
                {
                    family = entry.Family;
                    return true;
                }
            }

            family = ControllerSupportFamily.None;
            return false;
        }

        internal static string FamilyName(ControllerSupportFamily family)
        {
            foreach (var entry in Families)
            {
                if (entry.Family == family) return entry.Name;
            }

            return null;
        }

        /// <summary>Family name -> enabled.</summary>
        internal static JsonObject BuildSupport(ControlServiceDeviceOptions options)
        {
            JsonObject result = new();
            foreach (var entry in Families) result[entry.Name] = options.IsSupportEnabled(entry.Family);
            return result;
        }

        internal static JsonArray BuildBlocked(IEnumerable<BlockedController> blocked)
        {
            JsonArray array = new();
            foreach (BlockedController item in blocked)
            {
                string family = FamilyName(item.Family);
                if (family == null) continue;
                array.Add(new JsonObject
                {
                    ["family"] = family,
                    ["name"] = item.Name ?? string.Empty,
                    ["conn"] = ZimaProtocol.ConnectionName(item.Connection),
                });
            }

            return array;
        }
    }
}
