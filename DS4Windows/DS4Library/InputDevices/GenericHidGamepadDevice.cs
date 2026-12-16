using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using NLog;

namespace DS4Windows.InputDevices
{
    /// <summary>
    /// Input-only device for generic DirectInput style HID gamepads (Generic
    /// Desktop page, Joystick/Gamepad usage). Reports are decoded with the HID
    /// parser (HidP_GetUsages / HidP_GetUsageValue) from the device's preparsed
    /// data and routed to DS4State through a <see cref="GenericHidMapping"/>.
    /// The first target is hekate Nyx "Joy-Con as USB gamepad" (11EC:A7E1).
    /// </summary>
    public class GenericHidGamepadDevice : DS4Device
    {
        private static readonly Logger Log = LogManager.GetCurrentClassLogger();
        private const string BLUETOOTH_HID_GUID = "{00001124-0000-1000-8000-00805F9B34FB}";
        internal const VidPidFeatureSet DefaultFeatureSet =
            VidPidFeatureSet.NoOutputData | VidPidFeatureSet.NoBatteryReading | VidPidFeatureSet.NoGyroCalib;

        public override event ReportHandler<EventArgs> Report = null;

        private GenericHidCapabilities hidCapabilities;
        private GenericHidMapping mapping;
        private GenericHidMappingSource mappingSource;
        private byte[] inputReportBuffer;
        private bool[] buttonState;
        private readonly Dictionary<ushort, byte> axisValues = new();
        private GenericHidValueCap[] valueSlots;
        private ushort[] valueLinks;
        private ushort[] buttonGroupLinks;
        private ushort[] usageBuffer;

        public GenericHidCapabilities HidCapabilities => hidCapabilities;
        public GenericHidMapping Mapping => mapping;
        public GenericHidMappingSource MappingSource => mappingSource;

        public GenericHidGamepadDevice(HidDevice hidDevice, string disName,
            VidPidFeatureSet featureSet = VidPidFeatureSet.DefaultDS4) :
            base(hidDevice, disName, featureSet | DefaultFeatureSet)
        {
            runCalib = false;
            synced = true;
        }

        public static ConnectionType DetermineConnectionType(HidDevice hidDevice)
        {
            return hidDevice.DevicePath.Contains(BLUETOOTH_HID_GUID, StringComparison.OrdinalIgnoreCase) ?
                ConnectionType.BT : ConnectionType.USB;
        }

        internal static string MappingFilePath() =>
            Path.Combine(Global.appdatapath ?? string.Empty, GenericHidMappingStore.FileName);

        public override void PostInit()
        {
            deviceType = InputDeviceType.GenericHid;
            gyroMouseSensSettings = new GyroMouseSens();
            conType = DetermineConnectionType(hDevice);
            Mac = hDevice.GenerateFakeHwSerial();
            warnInterval = conType == ConnectionType.BT ? WARN_INTERVAL_BT : WARN_INTERVAL_USB;
            batteryReadingAvailable = false;
            battery = 99;

            try
            {
                LoadCapabilitiesAndMapping();
            }
            catch (Exception ex) when (ex is not OutOfMemoryException)
            {
                Log.Error(ex, "Generic HID gamepad capability parsing failed");
                AppLogger.LogToGui($"Generic HID gamepad {DisplayName} could not be parsed: {ex.Message}", true);
                hidCapabilities = null;
            }

            if (hidCapabilities == null ||
                hidCapabilities.InputReportLength <= 0 ||
                (hidCapabilities.Values.Count == 0 && hidCapabilities.ButtonCount == 0))
            {
                // DS4Devices refuses to register a device whose worker is retired.
                exitOutputThread = true;
                AppLogger.LogToGui($"Generic HID gamepad {DisplayName} exposes no usable buttons or axes and was skipped.", true);
                return;
            }

            inputReportBuffer = new byte[hidCapabilities.InputReportLength];
            usageBuffer = new ushort[1];
        }

        private void LoadCapabilitiesAndMapping()
        {
            IntPtr preparsed = IntPtr.Zero;
            if (!NativeMethods.HidD_GetPreparsedData(hDevice.SafeReadHandle.DangerousGetHandle(), ref preparsed) ||
                preparsed == IntPtr.Zero)
            {
                throw new IOException("HidD_GetPreparsedData failed.");
            }

            try
            {
                hidCapabilities = GenericHidNative.ReadCapabilities(preparsed,
                    hDevice.Attributes.VendorId, hDevice.Attributes.ProductId,
                    hDevice.Description ?? displayName);
            }
            finally
            {
                NativeMethods.HidD_FreePreparsedData(preparsed);
            }

            // Full capability dump so the real layout of an unknown device
            // (notably the Nyx descriptor) can be read from the log.
            string description = hidCapabilities.Describe();
            Log.Info(description);

            string path = MappingFilePath();
            GenericHidMappingStore store = GenericHidMappingStore.Load(path,
                message => Log.Warn(message));
            mapping = GenericHidMapping.Select(hDevice.Attributes.VendorId, hDevice.Attributes.ProductId,
                hDevice.Description ?? displayName, hidCapabilities.AxisUsagesInReportOrder,
                hidCapabilities.ButtonCount, store, out mappingSource);

            Log.Info($"Generic HID gamepad {mapping.Key} mapping source: {mappingSource}\n" +
                mapping.Describe());
            AppLogger.LogToGui(
                $"Generic HID gamepad {displayName} ({mapping.Key}): {hidCapabilities.ButtonCount} buttons, " +
                $"{hidCapabilities.Values.Count} axes/hats, {hidCapabilities.InputReportLength} byte report, " +
                $"mapping: {mappingSource}. Full details are in the log.", false);

            if (mappingSource != GenericHidMappingSource.UserFile)
            {
                // Persist the effective mapping so the user can correct the
                // button order later by editing the XML file.
                store.Set(mapping);
                store.Save(path, message => Log.Warn(message));
            }

            buttonState = new bool[Math.Max(hidCapabilities.ButtonCount, 1)];
            valueSlots = hidCapabilities.Values
                .Where(v => v.UsagePage == 0x01)
                .ToArray();
            valueLinks = valueSlots.Select(v => v.LinkCollection).ToArray();
            buttonGroupLinks = hidCapabilities.Buttons
                .Where(b => b.UsagePage == 0x09)
                .Select(b => b.LinkCollection)
                .Distinct()
                .ToArray();
        }

        public override bool DisconnectBT(bool callRemoval = false) => false;
        public override bool DisconnectDongle(bool remove = false) => false;
        public override bool DisconnectWireless(bool callRemoval = false) => false;
        public override bool IsAlive() => synced;

        public override void StartUpdate()
        {
            inputReportErrorCount = 0;

            if (ds4Input == null)
            {
                ResetAdministrativeInputReadCancellation();
                ResetWorkerStartCommitWitnesses();
                ds4Input = new Thread(ReadInput);
                ds4Input.Priority = ThreadPriority.AboveNormal;
                ds4Input.Name = "Generic HID Input thread: " + Mac;
                ds4Input.IsBackground = true;
                ds4Input.Start();
                MarkInputWorkerStartCommitted();
            }
        }

        // Input only: nothing to finalise on the controller when stopping.
        protected override void StopOutputUpdate()
        {
        }

        internal override DS4DeviceWorkerLifecycleResult
            TryStopOutputUpdateBounded(int timeoutMilliseconds) =>
            DS4DeviceWorkerLifecycleResult.Success(DS4DeviceWorkerLifecycleOperation.Stop);

        private void HandleInputTransportLoss()
        {
            exitInputThread = true;
            readWaitEv.Reset();
            isDisconnecting = true;
            RunRemoval();
            timeoutExecuted = true;
        }

        private void ReadInput()
        {
            IntPtr preparsed = IntPtr.Zero;
            try
            {
                if (!NativeMethods.HidD_GetPreparsedData(hDevice.SafeReadHandle.DangerousGetHandle(), ref preparsed) ||
                    preparsed == IntPtr.Zero)
                {
                    preparsed = IntPtr.Zero;
                    Log.Error("Generic HID gamepad: HidD_GetPreparsedData failed in the input thread");
                    HandleInputTransportLoss();
                    return;
                }

                ReadInputLoop(preparsed);
            }
            finally
            {
                if (preparsed != IntPtr.Zero)
                    NativeMethods.HidD_FreePreparsedData(preparsed);
            }
        }

        private void ReadInputLoop(IntPtr preparsed)
        {
            Debouncer = SetupDebouncer();
            firstActive = DateTime.UtcNow;
            NativeMethods.HidD_SetNumInputBuffers(hDevice.SafeReadHandle.DangerousGetHandle(), 3);

            uint maxButtons = hidCapabilities.Buttons.Count > 0 ?
                GenericHidNative.HidP_MaxUsageListLength(GenericHidNative.HidP_Input, 0x09, preparsed) : 0;
            usageBuffer = new ushort[Math.Max(maxButtons, 1u)];

            long oldtime = Stopwatch.GetTimestamp();
            double latencySum = 0.0;
            var latencyQueue = new Queue<double>(21);
            timeoutEvent = false;
            ds4InactiveFrame = true;
            idleInput = true;
            standbySw.Start();

            while (!exitInputThread)
            {
                readWaitEv.Set();

                HidDevice.ReadStatus res = hDevice.ReadFile(inputReportBuffer, READ_STREAM_TIMEOUT);
                if (res == HidDevice.ReadStatus.WaitTimedOut)
                {
                    // Many gamepads only report on change.
                    readWaitEv.Reset();
                    continue;
                }

                int readWinError = res == HidDevice.ReadStatus.ReadError ? Marshal.GetLastWin32Error() : 0;
                if (IsExpectedAdministrativeInputReadCancellation(res, readWinError))
                {
                    readWaitEv.Reset();
                    break;
                }

                if (res != HidDevice.ReadStatus.Success)
                {
                    readWaitEv.Reset();
                    HandleInputTransportLoss();
                    return;
                }

                readWaitEv.Wait();
                readWaitEv.Reset();
                inputReportErrorCount = 0;

                long curtime = Stopwatch.GetTimestamp();
                double elapsedMs = (curtime - oldtime) * (1000.0 / Stopwatch.Frequency);
                oldtime = curtime;
                lastTimeElapsedDouble = elapsedMs;
                lastTimeElapsed = (long)elapsedMs;
                double elapsedSeconds = elapsedMs * 0.001;
                if (latencyQueue.Count >= 20)
                    latencySum -= latencyQueue.Dequeue();
                latencySum += elapsedMs;
                latencyQueue.Enqueue(elapsedMs);
                Latency = latencySum / latencyQueue.Count;

                utcNow = DateTime.UtcNow;
                cState.PacketCounter = pState.PacketCounter + 1;
                cState.FrameCounter = (byte)(cState.PacketCounter % 128);
                cState.ReportTimeStamp = utcNow;
                cState.elapsedTime = elapsedSeconds;
                cState.totalMicroSec = pState.totalMicroSec + (uint)(elapsedSeconds * 1000000);
                cState.Battery = 99;

                DecodeReport(preparsed);

                lastActive = utcNow;

                if (fireReport)
                    Report?.Invoke(this, EventArgs.Empty);

                cState.CopyTo(pState);

                if (hasInputEvts)
                {
                    lock (eventQueueLock)
                    {
                        while (eventQueue.Count > 0)
                            eventQueue.Dequeue().Invoke();
                        hasInputEvts = false;
                    }
                }
            }

            timeoutExecuted = true;
        }

        private void DecodeReport(IntPtr preparsed)
        {
            uint reportLength = (uint)inputReportBuffer.Length;
            GenericHidHatDirection hat = GenericHidHatDirection.Neutral;

            for (int i = 0; i < valueSlots.Length; i++)
            {
                GenericHidValueCap cap = valueSlots[i];
                int status = GenericHidNative.HidP_GetUsageValue(GenericHidNative.HidP_Input,
                    cap.UsagePage, valueLinks[i], cap.Usage, out uint raw, preparsed,
                    inputReportBuffer, reportLength);
                if (status == GenericHidNative.HIDP_STATUS_USAGE_NOT_FOUND && valueLinks[i] != 0)
                {
                    // Some devices only resolve against the root collection.
                    status = GenericHidNative.HidP_GetUsageValue(GenericHidNative.HidP_Input,
                        cap.UsagePage, 0, cap.Usage, out raw, preparsed, inputReportBuffer, reportLength);
                    if (status == GenericHidNative.HIDP_STATUS_SUCCESS)
                        valueLinks[i] = 0;
                }

                if (status != GenericHidNative.HIDP_STATUS_SUCCESS)
                    continue; // other report id or unsupported; keep the last value

                if (cap.IsHat)
                {
                    hat = GenericHidReportMath.DecodeHat(raw, cap.BitSize, cap.LogicalMin, cap.LogicalMax);
                }
                else
                {
                    axisValues[cap.Usage] = GenericHidReportMath.NormalizeAxis(
                        raw, cap.BitSize, cap.LogicalMin, cap.LogicalMax);
                }
            }

            foreach (ushort link in buttonGroupLinks)
            {
                uint count = (uint)usageBuffer.Length;
                int status = GenericHidNative.HidP_GetUsages(GenericHidNative.HidP_Input, 0x09, link,
                    usageBuffer, ref count, preparsed, inputReportBuffer, reportLength);
                if (status == GenericHidNative.HIDP_STATUS_USAGE_NOT_FOUND && link != 0)
                {
                    count = (uint)usageBuffer.Length;
                    status = GenericHidNative.HidP_GetUsages(GenericHidNative.HidP_Input, 0x09, 0,
                        usageBuffer, ref count, preparsed, inputReportBuffer, reportLength);
                }

                if (status != GenericHidNative.HIDP_STATUS_SUCCESS)
                    continue;

                foreach (GenericHidButtonCap cap in hidCapabilities.Buttons)
                {
                    if (cap.UsagePage != 0x09 || cap.LinkCollection != link)
                        continue;
                    for (int n = cap.UsageMin; n <= cap.UsageMax; n++)
                    {
                        if (n >= 1 && n <= buttonState.Length)
                            buttonState[n - 1] = false;
                    }
                }

                for (int n = 0; n < count; n++)
                {
                    int index = usageBuffer[n] - 1;
                    if (index >= 0 && index < buttonState.Length)
                        buttonState[index] = true;
                }
            }

            mapping.Apply(cState, buttonState, axisValues, hat);
        }
    }
}
