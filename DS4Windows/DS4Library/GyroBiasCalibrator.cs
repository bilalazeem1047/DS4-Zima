/*
DS4Windows
Copyright (C) 2026  Travis Nickles

This program is free software: you can redistribute it and/or modify
it under the terms of the GNU General Public License as published by
the Free Software Foundation, either version 3 of the License, or
(at your option) any later version.

This program is distributed in the hope that it will be useful,
but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
GNU General Public License for more details.

You should have received a copy of the GNU General Public License
along with this program.  If not, see <https://www.gnu.org/licenses/>.
*/

using System;
using System.Globalization;
using System.Threading;

namespace DS4Windows
{
    public enum GyroCalibrationState { Idle, Calibrating, Done, Failed }

    /// <summary>
    /// Every threshold of the gyro bias calibration. Rates are deg/s,
    /// accelerations g, times seconds.
    /// </summary>
    internal sealed record GyroBiasLimits
    {
        /// <summary>A sample this far from the window's mean rate is movement.</summary>
        public double GyroPeakDps { get; init; } = 2.0;
        /// <summary>Largest per-axis standard deviation of a still window.</summary>
        public double GyroStdDps { get; init; } = 0.6;
        /// <summary>A sample this far from the window's mean acceleration is movement.</summary>
        public double AccelPeakG { get; init; } = 0.035;
        /// <summary>Allowed distance of the acceleration magnitude from 1 g.</summary>
        public double AccelToleranceG { get; init; } = 0.2;
        public double AutoWindowSeconds { get; init; } = 1.5;
        public int MinimumSamples { get; init; } = 30;
        /// <summary>A longer pause between reports starts the window again.</summary>
        public double MaximumGapSeconds { get; init; } = 0.25;
        /// <summary>A still rate further than this from the current bias is rotation.</summary>
        public double AutoResidualDps { get; init; } = 5.0;
        /// <summary>Automatic updates never take the bias beyond this.</summary>
        public double AutoMaximumBiasDps { get; init; } = 10.0;
        public double AutoBlend { get; init; } = 0.5;
        public double AutoMaximumStepDps { get; init; } = 1.5;
        /// <summary>Time to let go of the controller after asking to recalibrate.</summary>
        public double ManualSettleSeconds { get; init; } = 1.0;
        public double ManualSampleSeconds { get; init; } = 5.0;
        public double ManualMaximumBiasDps { get; init; } = 20.0;

        public static readonly GyroBiasLimits Default = new();

        /// <summary>DS3: one coarse yaw axis (0.73 deg/s per step) without factory calibration.</summary>
        public static readonly GyroBiasLimits Ds3 = new()
        {
            GyroPeakDps = 3.0, GyroStdDps = 1.2, AutoResidualDps = 15.0, AutoMaximumBiasDps = 25.0,
            ManualMaximumBiasDps = 30.0,
        };
    }

    /// <summary>
    /// Gyro bias of one controller. While the controller is still the bias
    /// follows the measured rate; <see cref="BeginManual"/> measures it afresh.
    /// Samples arrive on the input thread only; the commands and the status
    /// may be used from any thread. Allocates only when it logs.
    /// </summary>
    internal sealed class GyroBiasCalibrator
    {
        private const double LogStepDps = 0.25;

        private struct Window
        {
            public int Count;
            public double Start;
            public double Gx, Gy, Gz, Ax, Ay, Az;
            // sums of squared deviations (Welford)
            public double Vx, Vy, Vz;
        }

        private GyroBiasLimits limits;
        private Window window;
        private double lastSample = double.NaN;
        private double biasX, biasY, biasZ;
        private double loggedX, loggedY, loggedZ;
        private bool hasBias;

        private bool manual;
        private double manualStart;
        private int manualRequested;
        private volatile int state;
        private volatile float progress;
        private long elapsedMs;
        private long revision;

        internal GyroBiasCalibrator(GyroBiasLimits limits = null)
        {
            this.limits = limits ?? GyroBiasLimits.Default;
        }

        internal Action<string> Log { get; set; }
        /// <summary>Set from the input thread.</summary>
        internal GyroBiasLimits Limits { set => limits = value; }
        internal GyroCalibrationState State => (GyroCalibrationState)state;
        /// <summary>0..1 of a manual calibration.</summary>
        internal double Progress => progress;
        internal long ElapsedMilliseconds => State == GyroCalibrationState.Calibrating ?
            Math.Max(1, Interlocked.Read(ref elapsedMs)) : 0;
        /// <summary>Advances when a manual calibration commits.</summary>
        internal ulong Revision => (ulong)Interlocked.Read(ref revision);
        internal (double X, double Y, double Z) BiasDps => (biasX, biasY, biasZ);

        /// <summary>Asks for a fresh still sample; the old bias stays until it succeeds.</summary>
        internal void BeginManual()
        {
            progress = 0;
            Interlocked.Exchange(ref elapsedMs, 0);
            state = (int)GyroCalibrationState.Calibrating;
            Interlocked.Exchange(ref manualRequested, 1);
        }

        /// <summary>Drops a running calibration and the current window; the bias stays.</summary>
        internal void Abort()
        {
            Interlocked.Exchange(ref manualRequested, 0);
            manual = false;
            window = default;
            lastSample = double.NaN;
            state = (int)GyroCalibrationState.Idle;
        }

        /// <summary>Forgets everything, for a new input session.</summary>
        internal void Reset()
        {
            Abort();
            hasBias = false;
            biasX = biasY = biasZ = 0;
            loggedX = loggedY = loggedZ = 0;
        }

        /// <summary>Takes the bias off a rate in device units.</summary>
        internal void Correct(ref int x, ref int y, ref int z, double unitsPerDps)
        {
            x -= (int)Math.Round(biasX * unitsPerDps);
            y -= (int)Math.Round(biasY * unitsPerDps);
            z -= (int)Math.Round(biasZ * unitsPerDps);
        }

        /// <summary>One report before bias correction, at <paramref name="now"/> seconds.</summary>
        internal void Observe(int x, int y, int z, int accelX, int accelY, int accelZ,
            double unitsPerDps, double accelUnitsPerG, double now)
        {
            double gx = x / unitsPerDps, gy = y / unitsPerDps, gz = z / unitsPerDps;
            double ax = accelX / accelUnitsPerG, ay = accelY / accelUnitsPerG, az = accelZ / accelUnitsPerG;

            if (Interlocked.Exchange(ref manualRequested, 0) != 0)
            {
                manual = true;
                manualStart = now;
                window = default;
                Log?.Invoke("gyro recalibration started, keep the controller still");
            }

            bool gap = !(now - lastSample <= limits.MaximumGapSeconds);
            lastSample = now;
            if (gap) window = default;

            if (manual)
            {
                double total = limits.ManualSettleSeconds + limits.ManualSampleSeconds;
                Interlocked.Exchange(ref elapsedMs, (long)((now - manualStart) * 1000));
                progress = (float)Math.Clamp((now - manualStart) / total, 0, 1);
                if (now - manualStart < limits.ManualSettleSeconds) return;
            }

            if (Moved(gx, gy, gz, ax, ay, az))
            {
                if (manual)
                {
                    FailManual("the controller moved");
                    return;
                }

                window = default;
                // the sample that ended the window starts the next one
                if (Moved(gx, gy, gz, ax, ay, az)) return;
            }

            Add(gx, gy, gz, ax, ay, az, now);

            double wanted = manual ? limits.ManualSampleSeconds : limits.AutoWindowSeconds;
            if (now - window.Start < wanted || window.Count < limits.MinimumSamples) return;

            if (manual) FinishManual();
            else FinishAuto();
            window = default;
        }

        private bool Moved(double gx, double gy, double gz, double ax, double ay, double az)
        {
            if (!(Math.Abs(Math.Sqrt(ax * ax + ay * ay + az * az) - 1.0) <= limits.AccelToleranceG))
                return true;
            if (window.Count == 0) return false;
            double peak = limits.GyroPeakDps;
            if (Math.Abs(gx - window.Gx) > peak || Math.Abs(gy - window.Gy) > peak ||
                Math.Abs(gz - window.Gz) > peak)
                return true;
            double dx = ax - window.Ax, dy = ay - window.Ay, dz = az - window.Az;
            return dx * dx + dy * dy + dz * dz > limits.AccelPeakG * limits.AccelPeakG;
        }

        private void Add(double gx, double gy, double gz, double ax, double ay, double az, double now)
        {
            if (window.Count == 0) window.Start = now;
            int n = ++window.Count;
            Accumulate(ref window.Gx, ref window.Vx, gx, n);
            Accumulate(ref window.Gy, ref window.Vy, gy, n);
            Accumulate(ref window.Gz, ref window.Vz, gz, n);
            window.Ax += (ax - window.Ax) / n;
            window.Ay += (ay - window.Ay) / n;
            window.Az += (az - window.Az) / n;

            static void Accumulate(ref double mean, ref double squares, double value, int count)
            {
                double delta = value - mean;
                mean += delta / count;
                squares += delta * (value - mean);
            }
        }

        private bool Steady()
        {
            double limit = limits.GyroStdDps * limits.GyroStdDps * window.Count;
            return window.Vx <= limit && window.Vy <= limit && window.Vz <= limit;
        }

        private void FinishAuto()
        {
            if (!Steady() || Length(window.Gx, window.Gy, window.Gz) > limits.AutoMaximumBiasDps) return;

            double dx = window.Gx - biasX, dy = window.Gy - biasY, dz = window.Gz - biasZ;
            double residual = Length(dx, dy, dz);
            if (residual > limits.AutoResidualDps) return;

            bool first = !hasBias;
            double scale = 1.0;
            if (!first && residual > 0)
            {
                scale = Math.Min(limits.AutoBlend, limits.AutoMaximumStepDps / residual);
            }

            biasX += dx * scale;
            biasY += dy * scale;
            biasZ += dz * scale;
            hasBias = true;
            if (State == GyroCalibrationState.Failed) state = (int)GyroCalibrationState.Idle;

            if (first || Length(biasX - loggedX, biasY - loggedY, biasZ - loggedZ) >= LogStepDps)
            {
                Committed("gyro auto-calibrated while still");
            }
        }

        private void FinishManual()
        {
            if (!Steady())
            {
                FailManual("the controller was not steady");
                return;
            }

            if (Length(window.Gx, window.Gy, window.Gz) > limits.ManualMaximumBiasDps)
            {
                FailManual("the rate is too high to be a gyro bias");
                return;
            }

            biasX = window.Gx;
            biasY = window.Gy;
            biasZ = window.Gz;
            hasBias = true;
            manual = false;
            progress = 1;
            Interlocked.Increment(ref revision);
            state = (int)GyroCalibrationState.Done;
            Committed("gyro recalibration done");
        }

        private void FailManual(string why)
        {
            manual = false;
            window = default;
            state = (int)GyroCalibrationState.Failed;
            Log?.Invoke("gyro recalibration failed: " + why);
        }

        private void Committed(string what)
        {
            loggedX = biasX;
            loggedY = biasY;
            loggedZ = biasZ;
            Log?.Invoke(string.Format(CultureInfo.InvariantCulture,
                "{0}, bias {1:F2} {2:F2} {3:F2} deg/s", what, biasX, biasY, biasZ));
        }

        private static double Length(double x, double y, double z) => Math.Sqrt(x * x + y * y + z * z);
    }
}
