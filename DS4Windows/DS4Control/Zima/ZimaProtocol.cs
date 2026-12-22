using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json.Nodes;
using DS4Windows;
using DS4Windows.InputDevices;

namespace DS4WinWPF.DS4Control.Zima
{
    /// <summary>
    /// Pure mapping helpers between DS4Windows runtime types and the DS4 Zima
    /// pipe protocol (docs/zima/api.md). No I/O and no WPF types, so the
    /// message shapes can be unit tested.
    /// </summary>
    internal static class ZimaProtocol
    {
        internal const int ProtocolVersion = 1;
        internal const string PipeName = "ds4zima-v1";

        /// <summary>Parses <c>#RRGGBB</c>.</summary>
        internal static bool TryParseColor(string text, out DS4Color color)
        {
            color = new DS4Color();
            if (text == null || text.Length != 7 || text[0] != '#' ||
                !uint.TryParse(text.AsSpan(1), NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture, out uint rgb))
            {
                return false;
            }

            color = new DS4Color((byte)(rgb >> 16), (byte)(rgb >> 8), (byte)rgb);
            return true;
        }

        /// <summary>One auto-profile rule in its protocol shape (v1.4).</summary>
        internal static JsonObject BuildAutoRule(AutoProfileEntity rule)
        {
            JsonArray profiles = new();
            foreach (string name in rule.ProfileNames)
            {
                profiles.Add(name == AutoProfileEntity.NONE_STRING ? string.Empty : name);
            }

            return new JsonObject
            {
                ["path"] = rule.Path,
                ["title"] = rule.Title,
                ["device"] = rule.DeviceOption.ToString(),
                ["enabled"] = rule.Enabled,
                ["applyToAll"] = rule.ApplyToAllControllers,
                ["profiles"] = profiles,
                ["turnOff"] = rule.Turnoff,
            };
        }

        /// <summary>
        /// Reads the <c>rules</c> of <c>autoProfile.set</c>. Null when any rule is
        /// malformed or matches nothing (neither a path nor a title).
        /// </summary>
        internal static List<AutoProfileEntity> ParseAutoRules(JsonNode node)
        {
            if (node is not JsonArray array) return null;

            static string Text(JsonNode n) =>
                n is JsonValue v && v.TryGetValue(out string s) ? s : string.Empty;
            static bool Flag(JsonNode n, bool missing) =>
                n is JsonValue v && v.TryGetValue(out bool b) ? b : missing;

            List<AutoProfileEntity> rules = new();
            foreach (JsonNode item in array)
            {
                if (item is not JsonObject obj) return null;
                string path = Text(obj["path"]).Trim();
                string title = Text(obj["title"]).Trim();
                string device = Text(obj["device"]);
                if (path.Length == 0 && title.Length == 0) return null;

                AutoProfileDeviceOption option = AutoProfileDeviceOption.Any;
                if (device.Length > 0 &&
                    (!Enum.TryParse(device, out option) || !Enum.IsDefined(option)))
                {
                    return null;
                }

                string[] names = (obj["profiles"] as JsonArray)?.Select(Text).ToArray() ?? Array.Empty<string>();
                rules.Add(new AutoProfileEntity(path, title)
                {
                    DeviceOption = option,
                    Enabled = Flag(obj["enabled"], true),
                    ApplyToAllControllers = Flag(obj["applyToAll"], false),
                    ProfileNames = names,
                    Turnoff = Flag(obj["turnOff"], false),
                });
            }

            return rules;
        }

        /// <summary>Core version reported in the handshake, e.g. 5.0.102-zima.1.</summary>
        internal static string CoreVersion()
        {
            string version = Global.exeDisplayVersion ?? string.Empty;
            int metadata = version.IndexOf('+');
            if (metadata >= 0) version = version.Substring(0, metadata);
            return version + Global.ZimaVersionSuffix;
        }

        /// <summary>
        /// Maps an internal input device type to the protocol <c>kind</c> enum.
        /// </summary>
        internal static string KindFor(InputDeviceType type) => type switch
        {
            InputDeviceType.DS4 => "DS4",
            InputDeviceType.DualSense => "DualSense",
            InputDeviceType.JoyConL => "JoyConL",
            InputDeviceType.JoyConR => "JoyConR",
            InputDeviceType.JoyConGrip => "JoyConPair",
            InputDeviceType.SwitchPro => "SwitchPro",
            InputDeviceType.DS3 => "DS3",
            InputDeviceType.Switch2Pro => "Switch2Pro",
            InputDeviceType.Switch2JoyConLeft => "JoyConL",
            InputDeviceType.Switch2JoyConRight => "JoyConR",
            InputDeviceType.Switch2JoyConJoined => "JoyConPair",
            InputDeviceType.Switch2GameCube => "GameCube",
            InputDeviceType.GenericHid => "GenericHid",
            _ => "Other",
        };

        internal static string ConnectionName(ConnectionType type) => type switch
        {
            ConnectionType.BT => "BT",
            ConnectionType.USB => "USB",
            ConnectionType.SONYWA => "SONYWA",
            _ => "USB",
        };

        /// <summary>
        /// Protocol output type name: X360|DS4|DualSense|XboxOne|GenericJoystick|None
        /// (plus Switch2Pro, GameCube and DS3 for the remaining VIIPER devices).
        /// </summary>
        internal static string OutputTypeName(OutContType type) => type.Normalize() switch
        {
            OutContType.ViiperX360 => "X360",
            OutContType.ViiperDS4 => "DS4",
            OutContType.ViiperDualSense => "DualSense",
            OutContType.ViiperDualSenseEdge => "DualSense",
            OutContType.ViiperXboxOne => "XboxOne",
            OutContType.ViiperGenericJoystick => "GenericJoystick",
            OutContType.ViiperSwitch2Pro => "Switch2Pro",
            OutContType.ViiperGameCube => "GameCube",
            OutContType.ViiperDS3 => "DS3",
            _ => "None",
        };

        /// <summary>
        /// Parses a protocol output type name. Returns false for unknown names.
        /// "None" and "Empty" parse to <see cref="OutContType.None"/>.
        /// </summary>
        internal static bool TryParseOutputType(string name, out OutContType type)
        {
            switch (name)
            {
                case "X360": type = OutContType.ViiperX360; return true;
                case "DS4": type = OutContType.ViiperDS4; return true;
                case "DualSense": type = OutContType.ViiperDualSense; return true;
                case "XboxOne": type = OutContType.ViiperXboxOne; return true;
                case "GenericJoystick": type = OutContType.ViiperGenericJoystick; return true;
                case "Switch2Pro": type = OutContType.ViiperSwitch2Pro; return true;
                case "GameCube": type = OutContType.ViiperGameCube; return true;
                case "DS3": type = OutContType.ViiperDS3; return true;
                case "None":
                case "Empty": type = OutContType.None; return true;
                default: type = OutContType.None; return false;
            }
        }

        /// <summary>
        /// One state for the halves of a controller: still calibrating while
        /// any half is, failed if any failed, done when the rest are done.
        /// </summary>
        internal static (GyroCalibrationState State, double Progress) CombineGyroCalibration(
            IEnumerable<(GyroCalibrationState State, double Progress)> halves)
        {
            var all = halves.ToList();
            var running = all.Where(h => h.State == GyroCalibrationState.Calibrating).ToList();
            if (running.Count > 0) return (GyroCalibrationState.Calibrating, running.Min(h => h.Progress));
            if (all.Any(h => h.State == GyroCalibrationState.Failed)) return (GyroCalibrationState.Failed, 0);
            return all.Count > 0 && all.All(h => h.State == GyroCalibrationState.Done)
                ? (GyroCalibrationState.Done, 1)
                : (GyroCalibrationState.Idle, 0);
        }

        /// <summary>The <c>gyroCalibration</c> event (v1.5).</summary>
        internal static JsonObject BuildGyroCalibration(int index,
            (GyroCalibrationState State, double Progress) status) => new()
        {
            ["t"] = "gyroCalibration",
            ["slot"] = index,
            ["state"] = status.State.ToString().ToLowerInvariant(),
            ["progress"] = Math.Round(status.Progress, 2),
        };

        /// <summary>
        /// Packs button state in the documented bit order (bit 0 first):
        /// Cross, Circle, Square, Triangle, L1, R1, L3, R3, Share, Options, PS,
        /// Touch, DUp, DDown, DLeft, DRight, Mute, Capture, SL, SR.
        /// </summary>
        internal static uint PackButtons(DS4State s)
        {
            uint bits = 0;
            void Set(int bit, bool value) { if (value) bits |= 1u << bit; }
            Set(0, s.Cross);
            Set(1, s.Circle);
            Set(2, s.Square);
            Set(3, s.Triangle);
            Set(4, s.L1);
            Set(5, s.R1);
            Set(6, s.L3);
            Set(7, s.R3);
            Set(8, s.Share);
            Set(9, s.Options);
            Set(10, s.PS);
            Set(11, s.TouchButton);
            Set(12, s.DpadUp);
            Set(13, s.DpadDown);
            Set(14, s.DpadLeft);
            Set(15, s.DpadRight);
            Set(16, s.Mute);
            Set(17, s.Capture);
            Set(18, s.SideL);
            Set(19, s.SideR);
            return bits;
        }

        internal static JsonObject BuildInput(int index, DS4State s, InputDeviceType device)
        {
            double pitch = 0, yaw = 0, roll = 0, ax = 0, ay = 0, az = 0;
            SixAxis motion = s.Motion;
            if (motion != null)
            {
                // Angular velocity in deg/s and acceleration in g.
                pitch = Math.Round(motion.angVelPitch, 2);
                yaw = Math.Round(motion.angVelYaw, 2);
                roll = Math.Round(motion.angVelRoll, 2);
                ax = Math.Round(motion.accelXG, 3);
                ay = Math.Round(motion.accelYG, 3);
                az = Math.Round(motion.accelZG, 3);
            }

            return new JsonObject
            {
                ["t"] = "input",
                ["index"] = index,
                ["lx"] = (int)s.LX,
                ["ly"] = (int)s.LY,
                ["rx"] = (int)s.RX,
                ["ry"] = (int)s.RY,
                ["l2"] = (int)s.L2,
                ["r2"] = (int)s.R2,
                ["buttons"] = (long)PackButtons(s),
                ["gyro"] = new JsonArray { pitch, yaw, roll },
                ["accel"] = new JsonArray { ax, ay, az },
                ["touch"] = BuildTouches(s, device),
            };
        }

        /// <summary>
        /// The fingers on a DS4 or DualSense touchpad as 0..1 from the left
        /// and top edges (empty for every other device). DS4 reports
        /// 1920x943, DualSense 1920x1080.
        /// </summary>
        internal static JsonArray BuildTouches(DS4State s, InputDeviceType device)
        {
            JsonArray result = new();
            int height = device switch
            {
                InputDeviceType.DS4 => DS4Touchpad.RESOLUTION_Y_MAX,
                InputDeviceType.DualSense => DualSenseTouchHeight - 1,
                _ => 0,
            };
            if (height == 0) return result;

            void Add(DS4State.TrackPadTouch t)
            {
                if (!t.IsActive) return;
                result.Add(new JsonObject
                {
                    ["id"] = (int)t.Id,
                    ["x"] = Unit(t.X, DS4Touchpad.RESOLUTION_X_MAX - 1),
                    ["y"] = Unit(t.Y, height),
                });
            }

            Add(s.TrackPadTouch0);
            Add(s.TrackPadTouch1);
            return result;
        }

        private const int DualSenseTouchHeight = 1080;

        private static double Unit(int value, int max) =>
            Math.Round(Math.Clamp(value / (double)max, 0.0, 1.0), 4);

        internal static string ColorHex(byte r, byte g, byte b) =>
            string.Create(CultureInfo.InvariantCulture, $"#{r:X2}{g:X2}{b:X2}");

        internal static string LevelName(bool warning) => warning ? "warn" : "info";

        internal static JsonObject BuildLog(DateTime time, bool warning, string msg) => new()
        {
            ["t"] = "log",
            ["time"] = time.ToString("o", CultureInfo.InvariantCulture),
            ["level"] = LevelName(warning),
            ["msg"] = msg ?? string.Empty,
        };

        internal static JsonObject Ok(uint id, JsonObject extra = null)
        {
            JsonObject result = new() { ["t"] = "ok", ["id"] = (long)id };
            if (extra != null)
            {
                foreach (var pair in extra)
                {
                    // Detach the node from its previous parent before reuse.
                    result[pair.Key] = pair.Value?.DeepClone();
                }
            }

            return result;
        }

        // ---- v1.1: Joy-Con link / unlink ------------------------------------

        /// <summary>The Controller.joyCon object (docs/zima/api.md, v1.1).</summary>
        internal static JsonObject BuildJoyCon(JoyConLinkView view) => new()
        {
            ["side"] = view.Side,
            ["linked"] = view.Linked,
            ["partner"] = view.Partner.HasValue ? JsonValue.Create(view.Partner.Value) : null,
            ["owner"] = view.Owner,
            ["canLink"] = view.CanLink,
            ["hold"] = view.Hold,
            ["generation"] = view.Generation,
        };

        /// <summary><c>joyconGesture</c> event.</summary>
        internal static JsonObject BuildJoyConGesture(string kind, System.Collections.Generic.IEnumerable<int> indices)
        {
            JsonArray array = new();
            foreach (int index in indices) array.Add(index);
            return new JsonObject { ["t"] = "joyconGesture", ["kind"] = kind, ["indices"] = array };
        }

        /// <summary>Setting value for <c>joyConPairing</c>.</summary>
        internal static string JoyConPairingName(bool automatic) => automatic ? "auto" : "manual";

        internal static bool TryParseJoyConPairing(string name, out bool automatic)
        {
            automatic = name == "auto";
            return name == "auto" || name == "manual";
        }

        internal static bool TryParseHold(string name, out bool horizontal)
        {
            horizontal = name == "Horizontal";
            return name == "Horizontal" || name == "Vertical";
        }

        /// <summary>Error reply that also lists candidate controller indices (<c>ambiguous</c>).</summary>
        internal static JsonObject ErrWithCandidates(uint? id, string code, string msg, System.Collections.Generic.IEnumerable<int> candidates)
        {
            JsonObject result = Err(id, code, msg);
            JsonArray array = new();
            foreach (int index in candidates) array.Add(index);
            result["candidates"] = array;
            return result;
        }

        internal static JsonObject Err(uint? id, string code, string msg)
        {
            JsonObject result = new() { ["t"] = "err" };
            if (id.HasValue) result["id"] = (long)id.Value;
            result["code"] = code;
            result["msg"] = msg ?? string.Empty;
            return result;
        }
    }
}
