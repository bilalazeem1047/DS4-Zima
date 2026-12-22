// SPDX-License-Identifier: GPL-3.0-or-later

package main

import (
	"context"
	"log/slog"
	"net"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/Alia5/VIIPER/internal/cmd"
	"github.com/Alia5/VIIPER/viiperclient"
)

func freeAddress(t *testing.T) string {
	t.Helper()
	l, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer l.Close()
	return l.Addr().String()
}

func readKey(t *testing.T, path string) string {
	data, err := os.ReadFile(path)
	if err != nil {
		return "" // not generated yet
	}
	return strings.TrimSpace(string(data))
}

// The arguments DS4 Zima's core passes (PortableBrokerContext.BuildStartInfo).
func coreArguments(t *testing.T, key, usb, api string) []string {
	config := filepath.Join(t.TempDir(), "viiper.json")
	return []string{
		"--config-only", "--config", config, "--update-notify=none",
		"server",
		"--key-file", key, "--usb.addr=" + usb, "--api.addr=" + api,
		"--api.require-local-host-auth=true", "--api.auto-attach-local-client=false",
		"--usb.retained-import-authority-id=1", // plus --api.auto-attach-windows-native on Windows
		"--usb.write-batch-flush-interval=0", "--usb.retained-input-service-ms=0",
		"--connection-timeout=30s", "--api.device-handler-connect-timeout=5s", "--usb.endpoint-diagnostics=false",
		"--log.level=warn", "--log.file=", "--log.raw-file=", "--no-tray=false",
	}
}

// Linux has no usbip-win2 prerequisite, so the real server starts here.
func TestStartStopAndRestartServeTheAPIAndFreeThePorts(t *testing.T) {
	key := filepath.Join(t.TempDir(), "viiper.key.txt")
	usb, api := freeAddress(t), freeAddress(t)
	for attempt := range 3 {
		if code := start(coreArguments(t, key, usb, api)); code != resultOK {
			t.Fatalf("start %d: %d %s", attempt, code, readLastError())
		}
		if code := start(coreArguments(t, key, usb, api)); code != resultRunning {
			t.Fatalf("second start: %d", code)
		}
		var bus uint32
		var err error
		for deadline := time.Now().Add(5 * time.Second); ; time.Sleep(10 * time.Millisecond) {
			client := viiperclient.NewWithPassword(api, readKey(t, key))
			created, e := client.BusCreate(0)
			if err = e; e == nil {
				bus = created.BusID
				break
			}
			if time.Now().After(deadline) {
				t.Fatalf("API did not answer: %v %s", err, readLastError())
			}
		}
		if bus == 0 || status() != -1 {
			t.Fatalf("bus %d status %d", bus, status())
		}
		if code := stop(5 * time.Second); code != resultOK {
			t.Fatalf("stop: %d", code)
		}
		if status() != resultOK || wait() != resultOK {
			t.Fatalf("status after stop: %d %s", status(), readLastError())
		}
		for _, address := range []string{usb, api} {
			l, err := net.Listen("tcp", address)
			if err != nil {
				t.Fatalf("port still held: %v", err)
			}
			_ = l.Close()
		}
	}
}

func TestBusyPortReportsVIIPERsStartupCode(t *testing.T) {
	busy, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer busy.Close()
	key := filepath.Join(t.TempDir(), "viiper.key.txt")
	if code := start(coreArguments(t, key, busy.Addr().String(), freeAddress(t))); code != resultOK {
		t.Fatalf("start: %d %s", code, readLastError())
	}
	if code := wait(); code != cmd.StartupUSBListener || readLastError() == "" {
		t.Fatalf("code %d %q", code, readLastError())
	}
}

func TestPanicIsContainedAndReported(t *testing.T) {
	original := serve
	defer func() { serve = original }()
	serve = func(context.Context, *cmd.Server, *slog.Logger) error { panic("boom") }
	var logged []string
	logSink = func(_ int, message string) { logged = append(logged, message) }
	defer func() { logSink = nil }()
	key := filepath.Join(t.TempDir(), "viiper.key.txt")
	start(coreArguments(t, key, freeAddress(t), freeAddress(t)))
	if code := wait(); code != resultPanic || !strings.Contains(readLastError(), "boom") {
		t.Fatalf("code %d %q", code, readLastError())
	}
	if len(logged) == 0 {
		t.Fatal("nothing reached the host's log")
	}
}

func TestBadArgumentsDoNotStartOrExit(t *testing.T) {
	for _, args := range [][]string{{"--help"}, {"server", "--nope"}, {"uninstall"}} {
		if code := start(args); code != resultFailed {
			t.Fatalf("%v: %d", args, code)
		}
	}
}
