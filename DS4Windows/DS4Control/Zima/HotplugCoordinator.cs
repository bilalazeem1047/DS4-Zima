using System;
using System.Threading;
using System.Threading.Tasks;
using DS4Windows;

namespace DS4WinWPF.DS4Control.Zima
{
    /// <summary>
    /// Serialises controller hot-plug scans and the bounded recovery poll that
    /// runs while the service is up but no controller is managed. This logic
    /// used to live inside the WPF MainWindow; it is shared so the headless
    /// host (and the window) react to WM_DEVICECHANGE identically.
    /// </summary>
    internal sealed class HotplugCoordinator
    {
        private const int HOTPLUG_CHECK_DELAY = 2000;

        private readonly Func<ControlService> serviceAccessor;
        private readonly object hotplugCounterLock = new object();
        private readonly object hotplugRecoveryLock = new object();
        private bool inHotPlug;
        private int hotplugCounter;
        private CancellationTokenSource hotplugRecoveryCancellation;

        internal HotplugCoordinator(Func<ControlService> serviceAccessor)
        {
            this.serviceAccessor = serviceAccessor ??
                throw new ArgumentNullException(nameof(serviceAccessor));
        }

        private ControlService Service => serviceAccessor();

        /// <summary>
        /// Handles the wParam of a WM_DEVICECHANGE message.
        /// </summary>
        internal void HandleDeviceChange(int changeType)
        {
            if (!Global.runHotPlug)
            {
                return;
            }

            bool hasManagedController = HasManagedInputController();
            if (HotplugRecoveryPolicy.ShouldQueueForDeviceChange(changeType,
                hasManagedController))
            {
                QueueHotplugScan(queueBehindActiveScan: true);
                if (!hasManagedController)
                {
                    StartBoundedHotplugRecovery();
                }
            }
        }

        private void InnerHotplug2()
        {
            bool finishedNormally = false;
            try
            {
                Service.UpdateHidHiddenAttributes();
                while (true)
                {
                    lock (hotplugCounterLock)
                    {
                        if (hotplugCounter == 0)
                        {
                            inHotPlug = false;
                            finishedNormally = true;
                            return;
                        }

                        // Multiple Windows notifications collapse into one scan.
                        hotplugCounter = 0;
                    }

                    Thread.Sleep(HOTPLUG_CHECK_DELAY);
                    if (!Global.runHotPlug || !Service.running)
                    {
                        lock (hotplugCounterLock)
                        {
                            hotplugCounter = 0;
                            inHotPlug = false;
                        }

                        finishedNormally = true;
                        return;
                    }

                    Service.HotPlug();
                }
            }
            finally
            {
                // Never strand future device notifications if enumeration throws.
                if (!finishedNormally)
                {
                    lock (hotplugCounterLock)
                    {
                        hotplugCounter = 0;
                        inHotPlug = false;
                    }
                }
            }
        }

        internal bool QueueHotplugScan(bool queueBehindActiveScan)
        {
            bool startWorker = false;
            lock (hotplugCounterLock)
            {
                if (!Global.runHotPlug)
                {
                    return false;
                }

                if (!queueBehindActiveScan && (inHotPlug || hotplugCounter > 0))
                {
                    return false;
                }

                hotplugCounter++;
                if (!inHotPlug)
                {
                    inHotPlug = true;
                    startWorker = true;
                }
            }

            if (startWorker)
            {
                Task hotplugTask = Task.Run(InnerHotplug2);
                // Log exceptions that might occur.
                Util.LogAssistBackgroundTask(hotplugTask);
            }

            return true;
        }

        internal bool HasManagedInputController()
        {
            ControlService service = Service;
            if (service?.DS4Controllers == null)
            {
                return false;
            }

            DS4Device[] controllers = service.DS4Controllers;
            for (int i = 0; i < controllers.Length; i++)
            {
                DS4Device controller = Volatile.Read(ref controllers[i]);
                if (controller != null && !controller.IsRemoving)
                {
                    return true;
                }
            }

            return false;
        }

        internal void StartBoundedHotplugRecovery()
        {
            if (!Service.running || !Global.runHotPlug ||
                HasManagedInputController())
            {
                return;
            }

            CancellationTokenSource recoveryCancellation;
            lock (hotplugRecoveryLock)
            {
                // Repeated Windows notifications must not extend the bounded window.
                if (hotplugRecoveryCancellation != null)
                {
                    return;
                }

                recoveryCancellation = new CancellationTokenSource();
                hotplugRecoveryCancellation = recoveryCancellation;
            }

            Task recoveryTask = RunBoundedHotplugRecovery(recoveryCancellation);
            Util.LogAssistBackgroundTask(recoveryTask);
        }

        private async Task RunBoundedHotplugRecovery(
            CancellationTokenSource recoveryCancellation)
        {
            CancellationToken cancellationToken = recoveryCancellation.Token;
            try
            {
                for (int completedAttempts = 0;
                    HotplugRecoveryPolicy.ShouldContinueRecovery(
                        Service.running && Global.runHotPlug,
                        HasManagedInputController(), completedAttempts);
                    completedAttempts++)
                {
                    await Task.Delay(
                        HotplugRecoveryPolicy.RecoveryIntervalMilliseconds,
                        cancellationToken).ConfigureAwait(false);

                    if (!HotplugRecoveryPolicy.ShouldContinueRecovery(
                        Service.running && Global.runHotPlug,
                        HasManagedInputController(), completedAttempts))
                    {
                        break;
                    }

                    // A fallback tick never queues work behind an active native scan.
                    QueueHotplugScan(queueBehindActiveScan: false);
                }
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
            {
            }
            finally
            {
                lock (hotplugRecoveryLock)
                {
                    if (ReferenceEquals(hotplugRecoveryCancellation,
                        recoveryCancellation))
                    {
                        hotplugRecoveryCancellation = null;
                    }
                }

                recoveryCancellation.Dispose();
            }
        }

        internal void CancelBoundedHotplugRecovery()
        {
            CancellationTokenSource recoveryCancellation;
            lock (hotplugRecoveryLock)
            {
                recoveryCancellation = hotplugRecoveryCancellation;
                hotplugRecoveryCancellation = null;
            }

            try
            {
                recoveryCancellation?.Cancel();
            }
            catch (ObjectDisposedException)
            {
                // The bounded task completed between the field swap and cancellation.
            }
        }
    }
}
