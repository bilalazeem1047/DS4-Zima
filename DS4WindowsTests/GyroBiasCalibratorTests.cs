using DS4Windows;

namespace DS4WindowsTests;

/// <summary>Synthetic 250 Hz reports in DS4/DualSense units (16 per deg/s, 8192 per g).</summary>
[TestClass]
public sealed class GyroBiasCalibratorTests
{
    private const double Rate = 250;
    private readonly Random random = new(7);
    private GyroBiasCalibrator calibrator = new();
    private readonly List<string> log = [];
    private double now;

    [TestInitialize]
    public void Start() => calibrator.Log = log.Add;

    private void Feed(double seconds, double pitch = 0, double yaw = 0, double roll = 0,
        double gyroNoise = 0.1, double accelNoise = 0.004, Func<double, (double X, double Y, double Z)> accel = null)
    {
        for (int i = 0; i < (int)Math.Round(seconds * Rate); i++)
        {
            now += 1 / Rate;
            var a = accel?.Invoke(now) ?? (0, -1, 0);
            calibrator.Observe(Gyro(pitch), Gyro(yaw), Gyro(roll),
                Accel(a.X), Accel(a.Y), Accel(a.Z), 16, 8192, now);
        }

        int Gyro(double dps) => (int)Math.Round((dps + Noise(gyroNoise)) * 16);
        int Accel(double g) => (int)Math.Round((g + Noise(accelNoise)) * 8192);
    }

    private double Noise(double sigma) =>
        sigma * Math.Sqrt(-2 * Math.Log(1 - random.NextDouble())) * Math.Cos(2 * Math.PI * random.NextDouble());

    private void AssertOutputZero(double pitch, double yaw, double roll)
    {
        int x = (int)Math.Round(pitch * 16), y = (int)Math.Round(yaw * 16), z = (int)Math.Round(roll * 16);
        calibrator.Correct(ref x, ref y, ref z, 16);
        Assert.AreEqual(0, x / 16.0, 0.13);
        Assert.AreEqual(0, y / 16.0, 0.13);
        Assert.AreEqual(0, z / 16.0, 0.13);
    }

    private void AssertNoBias()
    {
        Assert.AreEqual((0.0, 0.0, 0.0), calibrator.BiasDps);
    }

    [TestMethod]
    public void StillPadWithBiasConvergesToZeroOutput()
    {
        Feed(3.5, pitch: 1.5, yaw: -2.5, roll: 0.6);
        AssertOutputZero(1.5, -2.5, 0.6);
        Assert.IsTrue(log.Count >= 1);
    }

    [TestMethod]
    public void ChangedBiasIsFollowedInLimitedSteps()
    {
        Feed(2, yaw: 0);
        Feed(1.6, yaw: 4);
        Assert.IsTrue(calibrator.BiasDps.Y <= 1.6, $"one update moved {calibrator.BiasDps.Y}");
        Feed(20, yaw: 4);
        AssertOutputZero(0, 4, 0);
    }

    [TestMethod]
    public void NoisyStillPadConverges()
    {
        Feed(20, pitch: 2, yaw: 1, roll: -1, gyroNoise: 0.35, accelNoise: 0.006);
        AssertOutputZero(2, 1, -1);
    }

    [TestMethod]
    public void SlowDeliberateYawWithChangingAccelIsNotAbsorbed()
    {
        // a hand turning slowly: the acceleration wanders as the pad moves
        Feed(30, yaw: 3, gyroNoise: 0.3, accel: t => (0.08 * Math.Sin(t * 9), -1, 0.08 * Math.Cos(t * 7)));
        AssertNoBias();
    }

    [TestMethod]
    public void SlowTiltIsNotAbsorbed()
    {
        // 3 deg/s of pitch turns gravity in the accelerometer
        Feed(20, pitch: 3, accel: t => (0, -Math.Cos(t * 3 * Math.PI / 180), Math.Sin(t * 3 * Math.PI / 180)));
        AssertNoBias();
    }

    [TestMethod]
    public void FastSteadyRotationIsNotABias()
    {
        Feed(10, yaw: 8);
        AssertNoBias();
    }

    [TestMethod]
    public void BumpRestartsTheStillPeriod()
    {
        Feed(1.0, yaw: 2);
        Feed(0.02, yaw: 40, accel: _ => (0.3, -1.2, 0));
        Feed(1.0, yaw: 2);
        AssertNoBias();
        Feed(0.6, yaw: 2);
        AssertOutputZero(0, 2, 0);
    }

    [TestMethod]
    public void ManualCalibrationSettlesSamplesAndCommits()
    {
        calibrator.BeginManual();
        Assert.AreEqual(GyroCalibrationState.Calibrating, calibrator.State);
        // the hand is still letting go
        Feed(0.9, yaw: 30, accel: _ => (0.4, -0.8, 0));
        Feed(2.5, yaw: 8);
        Assert.AreEqual(GyroCalibrationState.Calibrating, calibrator.State);
        Assert.IsTrue(calibrator.Progress > 0.4 && calibrator.Progress < 0.7);
        Feed(3, yaw: 8);
        Assert.AreEqual(GyroCalibrationState.Done, calibrator.State);
        Assert.AreEqual(1UL, calibrator.Revision);
        Assert.AreEqual(0L, calibrator.ElapsedMilliseconds);
        AssertOutputZero(0, 8, 0);
        Assert.IsTrue(log.Any(line => line.StartsWith("gyro recalibration done")));
    }

    [TestMethod]
    public void ManualCalibrationFailsWhenMovedAndKeepsTheOldBias()
    {
        Feed(2, yaw: 2);
        var before = calibrator.BiasDps;
        calibrator.BeginManual();
        Feed(3, yaw: 2);
        Feed(0.1, yaw: 25, accel: _ => (0.2, -1, 0.1));
        Assert.AreEqual(GyroCalibrationState.Failed, calibrator.State);
        Assert.AreEqual(before, calibrator.BiasDps);
        Assert.AreEqual(0UL, calibrator.Revision);
        Assert.IsTrue(log.Any(line => line.StartsWith("gyro recalibration failed")));
        // a later still period clears the failure
        Feed(2, yaw: 2);
        Assert.AreEqual(GyroCalibrationState.Idle, calibrator.State);
    }

    [TestMethod]
    public void Ds3LimitsAllowACoarseOffCentreYaw()
    {
        calibrator = new GyroBiasCalibrator(GyroBiasLimits.Ds3);
        Feed(2, yaw: 7.3, gyroNoise: 0.5);
        Assert.AreEqual(7.3, calibrator.BiasDps.Y, 0.2);
    }

    [TestMethod]
    public void ResetForgetsTheBias()
    {
        Feed(2, yaw: 2);
        calibrator.Reset();
        AssertNoBias();
    }
}
