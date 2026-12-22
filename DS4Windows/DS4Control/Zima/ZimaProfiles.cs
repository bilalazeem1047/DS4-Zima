using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Xml;
using DS4Windows;

namespace DS4WinWPF.DS4Control.Zima
{
    /// <summary>Request failure carrying a protocol error code.</summary>
    internal sealed class ZimaException : Exception
    {
        internal string Code { get; }

        /// <summary>Controller indices offered with an <c>ambiguous</c> error; otherwise null.</summary>
        internal int[] Candidates { get; }

        internal ZimaException(string code, string message) : base(message)
        {
            Code = code;
        }

        internal ZimaException(string code, string message, int[] candidates) : this(code, message)
        {
            Candidates = candidates;
        }
    }

    /// <summary>
    /// File-level profile operations for the pipe server. Works on the
    /// Profiles folder directly and never touches WPF collections, so it is
    /// safe in headless mode. Runtime profile switching goes through the same
    /// serialized Mapping reload worker the WPF combo box uses.
    /// </summary>
    internal static class ZimaProfiles
    {
        private static string Directory => Path.Combine(Global.appdatapath, "Profiles");

        private static string PathFor(string name) =>
            Path.Combine(Directory, name + Global.XML_EXTENSION);

        internal static string[] List()
        {
            if (string.IsNullOrEmpty(Global.appdatapath) || !System.IO.Directory.Exists(Directory))
            {
                return Array.Empty<string>();
            }

            List<string> names = new();
            foreach (string file in System.IO.Directory.GetFiles(Directory))
            {
                if (file.EndsWith(Global.XML_EXTENSION, StringComparison.OrdinalIgnoreCase))
                {
                    names.Add(Path.GetFileNameWithoutExtension(file));
                }
            }

            names.Sort(StringComparer.CurrentCulture);
            return names.ToArray();
        }

        internal static string NormalizeNew(string name)
        {
            try { return ProfileName.Normalize(name); }
            catch (ArgumentException ex) { throw new ZimaException("badname", ex.Message); }
        }

        internal static string RequireExisting(string name)
        {
            string normalized;
            try { normalized = ProfileName.Normalize(name, existingIdentity: true); }
            catch (ArgumentException ex) { throw new ZimaException("badname", ex.Message); }
            if (!File.Exists(PathFor(normalized)))
            {
                throw new ZimaException("notfound", $"Profile '{normalized}' does not exist.");
            }

            return normalized;
        }

        private static void RequireWritable()
        {
            if (!SettingsStorage.CanWrite(Directory, out string reason))
            {
                throw new ZimaException("readonly", reason);
            }
        }

        internal static string Get(string name)
        {
            string normalized = RequireExisting(name);
            return File.ReadAllText(PathFor(normalized));
        }

        internal static void ValidateXml(string xml)
        {
            if (string.IsNullOrWhiteSpace(xml))
            {
                throw new ZimaException("badxml", "Profile XML is empty.");
            }

            try
            {
                XmlDocument document = new() { XmlResolver = null };
                using StringReader text = new(xml);
                using XmlReader reader = XmlReader.Create(text, new XmlReaderSettings
                {
                    DtdProcessing = DtdProcessing.Prohibit,
                    XmlResolver = null,
                    MaxCharactersInDocument = 16 * 1024 * 1024,
                });
                document.Load(reader);
                if (document.DocumentElement?.Name != "DS4Windows")
                {
                    throw new ZimaException("badxml", "This is not a DS4Windows profile.");
                }
            }
            catch (XmlException ex)
            {
                throw new ZimaException("badxml", ex.Message);
            }
        }

        /// <summary>Writes the profile and reloads it on every controller using it.</summary>
        internal static void Put(ControlService service, string name, string xml)
        {
            string normalized = NormalizeNew(name);
            ValidateXml(xml);
            RequireWritable();
            try
            {
                ProfilePersistence.Save(PathFor(normalized), xml);
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                throw new ZimaException("io", ex.Message);
            }

            ReloadUsers(service, normalized);
        }

        /// <summary>
        /// The profile with a fixed lightbar colour: <c>Color</c> set, the mode
        /// back to the profile's own and no rainbow. Everything else is kept.
        /// </summary>
        internal static string WithLightbarColor(string xml, DS4Color color)
        {
            XmlDocument document = new() { XmlResolver = null, PreserveWhitespace = true };
            document.LoadXml(xml);
            XmlElement root = document.DocumentElement;

            void Set(string element, string value)
            {
                XmlElement node = root[element];
                if (node == null)
                {
                    node = document.CreateElement(element);
                    root.AppendChild(node);
                }

                node.InnerText = value;
            }

            Set("Color", $"{color.red},{color.green},{color.blue}");
            Set("LightbarMode", nameof(LightbarMode.DS4Win));
            Set("Rainbow", "0");
            return document.OuterXml;
        }

        /// <summary>
        /// Saves a new lightbar colour in the profile and shows it at once on
        /// every controller using it, without reloading the profile.
        /// </summary>
        internal static void SetLightbarColor(ControlService service, string name, DS4Color color)
        {
            string normalized = RequireExisting(name);
            string xml = File.ReadAllText(PathFor(normalized));
            ValidateXml(xml);
            RequireWritable();
            try
            {
                ProfilePersistence.Save(PathFor(normalized), WithLightbarColor(xml, color));
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                throw new ZimaException("io", ex.Message);
            }

            for (int i = 0; i < ControlService.CURRENT_DS4_CONTROLLER_LIMIT; i++)
            {
                string used = Global.useTempProfile[i] ? Global.tempprofilename[i] : Global.ProfilePath[i];
                if (used != normalized) continue;

                LightbarSettingInfo light = Global.getLightbarSettingsInfo(i);
                light.mode = LightbarMode.DS4Win;
                light.ds4winSettings.m_Led = color;
                light.ds4winSettings.rainbow = 0;
            }
        }

        internal static void Create(string name)
        {
            string normalized = NormalizeNew(name);
            RequireWritable();
            if (File.Exists(PathFor(normalized)))
            {
                throw new ZimaException("exists", $"Profile '{normalized}' already exists.");
            }

            // New profiles start as a copy of the Default profile. Resetting a
            // live controller's in-memory profile to produce defaults would
            // clobber its running settings.
            string template = File.Exists(PathFor("Default")) ? "Default" : List().FirstOrDefault();
            if (template == null)
            {
                throw new ZimaException("nodefault", "No profile exists to use as a template.");
            }

            WriteNew(normalized, File.ReadAllText(PathFor(template)));
        }

        internal static void Duplicate(string name, string newName)
        {
            string source = RequireExisting(name);
            string target = NormalizeNew(newName);
            RequireWritable();
            if (File.Exists(PathFor(target)))
            {
                throw new ZimaException("exists", $"Profile '{target}' already exists.");
            }

            WriteNew(target, File.ReadAllText(PathFor(source)));
        }

        private static void WriteNew(string name, string xml)
        {
            try
            {
                // overwrite:false rejects a collision that appears after the check.
                ProfilePersistence.Save(PathFor(name), xml, overwrite: false);
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                throw new ZimaException("io", ex.Message);
            }
        }

        internal static void Rename(ControlService service, string name, string newName)
        {
            string source = RequireExisting(name);
            string target = NormalizeNew(newName);
            RequireWritable();
            if (string.Equals(source, target, StringComparison.Ordinal))
            {
                return;
            }

            bool caseOnly = string.Equals(source, target, StringComparison.OrdinalIgnoreCase);
            if (!caseOnly && File.Exists(PathFor(target)))
            {
                throw new ZimaException("exists", $"Profile '{target}' already exists.");
            }

            try
            {
                // Non-overwriting move; keeps the serialized file intact.
                File.Move(PathFor(source), PathFor(target));
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                throw new ZimaException("io", ex.Message);
            }

            // Retarget every controller that referenced the old name.
            for (int i = 0; i < Global.MAX_DS4_CONTROLLER_COUNT; i++)
            {
                if (Global.ProfilePath[i] == source) Global.ProfilePath[i] = target;
                if (Global.OlderProfilePath[i] == source) Global.OlderProfilePath[i] = target;
            }

            Global.Save();
        }

        internal static void Delete(ControlService service, string name)
        {
            string target = RequireExisting(name);
            RequireWritable();
            string fallback = List().FirstOrDefault(p => !string.Equals(p, target, StringComparison.Ordinal));
            if (fallback == null)
            {
                throw new ZimaException("last", "The last remaining profile cannot be deleted.");
            }

            try
            {
                File.Delete(PathFor(target));
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                throw new ZimaException("io", ex.Message);
            }

            // Mirror the WPF fallback: affected controllers move to another profile.
            for (int i = 0; i < ControlService.CURRENT_DS4_CONTROLLER_LIMIT; i++)
            {
                if (Global.ProfilePath[i] == target ||
                    (Global.useTempProfile[i] && Global.tempprofilename[i] == target))
                {
                    ApplyToController(service, i, fallback);
                }
            }
        }

        /// <summary>
        /// Selects a profile for a controller and persists the choice exactly
        /// like <c>CompositeDeviceModel.ChangeSelectedProfile</c>.
        /// </summary>
        internal static void ApplyToController(ControlService service, int index, string profile)
        {
            if (index < 0 || index >= ControlService.CURRENT_DS4_CONTROLLER_LIMIT)
            {
                throw new ZimaException("badindex", "Controller index out of range.");
            }

            string normalized = RequireExisting(profile);
            DS4Device device = service.DS4Controllers[index];
            if (device == null || device.IsRemoving)
            {
                throw new ZimaException("notfound", "No controller at that index.");
            }

            Global.ProfilePath[index] = normalized;
            if (device.ProfileLinkId != null && Global.linkedProfileCheck[index])
            {
                Global.changeLinkedProfile(device.ProfileLinkId, normalized);
                Global.SaveLinkedProfiles();
            }
            else
            {
                Global.OlderProfilePath[index] = normalized;
            }

            Mapping.RequestRegularProfileReload(index, true, service,
                loaded =>
                {
                    if (loaded)
                    {
                        ProfileSwitchFeedback.ReportApplied(true, index, normalized,
                            service.DS4Controllers[index]?.Battery ?? 0);
                    }
                },
                profileName: normalized);
            Global.Save();
        }

        private static void ReloadUsers(ControlService service, string profile)
        {
            if (service == null || !service.running) return;
            for (int i = 0; i < ControlService.CURRENT_DS4_CONTROLLER_LIMIT; i++)
            {
                if (service.DS4Controllers[i] != null && !Global.useTempProfile[i] &&
                    Global.ProfilePath[i] == profile)
                {
                    Mapping.RequestRegularProfileReload(i, false, service, profileName: profile);
                }
            }
        }
    }
}
