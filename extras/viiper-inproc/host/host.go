// SPDX-License-Identifier: GPL-3.0-or-later

// Package main runs VIIPER's server inside another process (DS4 Zima's core).
// build.sh copies this folder into the pinned VIIPER source tree as
// cmd/ds4zimahost, because it uses VIIPER's internal packages.
package main

import (
	"context"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"os"
	"runtime/debug"
	"strings"
	"sync"
	"time"

	"github.com/Alia5/VIIPER/internal/cmd"
	"github.com/Alia5/VIIPER/internal/config"
	viiperlog "github.com/Alia5/VIIPER/internal/log"

	_ "github.com/Alia5/VIIPER/internal/devicecatalog" // Register all device handlers

	"github.com/alecthomas/kong"
)

// Results of start and wait. 70..76 are VIIPER's own startup exit codes.
const (
	resultOK      = 0
	resultFailed  = 1
	resultRunning = 2
	resultPanic   = 3
	resultTimeout = 4
)

type run struct {
	cancel context.CancelFunc
	done   chan struct{}
	code   int // valid once done is closed
}

var (
	mu        sync.Mutex
	current   *run
	lastError string
	logSink   func(level int, message string)
)

func setLastError(message string) {
	mu.Lock()
	lastError = message
	mu.Unlock()
}

func readLastError() string {
	mu.Lock()
	defer mu.Unlock()
	return lastError
}

// parse reads the same arguments viiper.exe takes. No configuration file is
// loaded: DS4 Zima's launch contract fixes every setting on the command line
// and its --config file is an empty object.
func parse(args []string) (cli *config.CLI, err error) {
	for _, entry := range os.Environ() {
		if name, _, _ := strings.Cut(entry, "="); strings.HasPrefix(strings.ToUpper(name), "VIIPER_") {
			_ = os.Unsetenv(name)
		}
	}
	cli = &config.CLI{}
	exited := false
	parser, err := kong.New(cli, kong.Name("VIIPER"),
		kong.Writers(io.Discard, io.Discard),
		kong.Exit(func(int) { exited = true }))
	if err != nil {
		return nil, err
	}
	context, err := parser.Parse(args)
	if err != nil {
		return nil, err
	}
	if exited || context.Command() != "server" {
		return nil, errors.New("only the server command can run in-process")
	}
	// A tray icon would belong to the host process; never create one.
	noTray := true
	cli.Server.NoTray = &noTray
	return cli, nil
}

// start launches the server and returns at once. Listener and prerequisite
// failures are reported by wait, as viiper.exe reported them by exiting.
func start(args []string) int {
	mu.Lock()
	defer mu.Unlock()
	if current != nil {
		select {
		case <-current.done:
		default:
			return resultRunning
		}
	}
	lastError = ""
	cli, err := parse(args)
	if err != nil {
		lastError = err.Error()
		return resultFailed
	}
	logger, closer, err := newLogger(cli.Log.Level, cli.Log.File)
	if err != nil {
		lastError = err.Error()
		return resultFailed
	}
	ctx, cancel := context.WithCancel(context.Background())
	r := &run{cancel: cancel, done: make(chan struct{})}
	current = r
	go func() {
		code, message := resultOK, ""
		defer func() {
			if p := recover(); p != nil {
				code, message = resultPanic, fmt.Sprintf("panic: %v", p)
				logger.Error("VIIPER panicked", "error", message, "stack", string(debug.Stack()))
			}
			cancel()
			if closer != nil {
				_ = closer.Close()
			}
			mu.Lock()
			r.code, lastError = code, message
			mu.Unlock()
			close(r.done)
		}()
		if err := serve(ctx, &cli.Server, logger); err != nil {
			code, message = resultFailed, err.Error()
			if startup, ok := cmd.StartupExitCode(err); ok {
				code = startup
			}
			logger.Error("VIIPER stopped", "error", err)
		}
	}()
	return resultOK
}

// serve is replaced by tests.
var serve = func(ctx context.Context, server *cmd.Server, logger *slog.Logger) error {
	return server.StartServer(ctx, logger, viiperlog.NewRaw(nil))
}

// stop cancels the server and waits until its listeners are closed.
func stop(timeout time.Duration) int {
	mu.Lock()
	r := current
	mu.Unlock()
	if r == nil {
		return resultOK
	}
	r.cancel()
	select {
	case <-r.done:
		return resultOK
	case <-time.After(timeout):
		return resultTimeout
	}
}

// status is -1 while the server runs, otherwise how it ended.
func status() int {
	mu.Lock()
	r := current
	mu.Unlock()
	if r == nil {
		return resultOK
	}
	select {
	case <-r.done:
		return r.code
	default:
		return -1
	}
}

// wait blocks until the current server ends and returns its status.
func wait() int {
	mu.Lock()
	r := current
	mu.Unlock()
	if r == nil {
		return resultOK
	}
	<-r.done
	return r.code
}

func newLogger(levelName, file string) (*slog.Logger, io.Closer, error) {
	level := viiperlog.ParseLevel(levelName)
	handlers := []slog.Handler{sinkHandler{}}
	var closer io.Closer
	if file != "" {
		f, err := os.OpenFile(file, os.O_CREATE|os.O_TRUNC|os.O_WRONLY, 0o644)
		if err != nil {
			return nil, nil, err
		}
		closer = f
		handlers = append(handlers, slog.NewTextHandler(f, &slog.HandlerOptions{Level: level}))
	}
	logger := slog.New(multi(handlers))
	slog.SetDefault(logger)
	return logger, closer, nil
}

// sinkHandler passes warnings and errors to the host's log.
type sinkHandler struct{ attrs []slog.Attr }

func (sinkHandler) Enabled(_ context.Context, level slog.Level) bool { return level >= slog.LevelWarn }

func (h sinkHandler) Handle(_ context.Context, record slog.Record) error {
	mu.Lock()
	sink := logSink
	mu.Unlock()
	if sink == nil {
		return nil
	}
	var text strings.Builder
	text.WriteString(record.Message)
	add := func(a slog.Attr) bool {
		fmt.Fprintf(&text, " %s=%v", a.Key, a.Value)
		return true
	}
	for _, a := range h.attrs {
		add(a)
	}
	record.Attrs(add)
	sink(int(record.Level), text.String())
	return nil
}

func (h sinkHandler) WithAttrs(attrs []slog.Attr) slog.Handler {
	return sinkHandler{append(append([]slog.Attr{}, h.attrs...), attrs...)}
}
func (h sinkHandler) WithGroup(string) slog.Handler { return h }

type multi []slog.Handler

func (m multi) Enabled(ctx context.Context, level slog.Level) bool {
	for _, h := range m {
		if h.Enabled(ctx, level) {
			return true
		}
	}
	return false
}
func (m multi) Handle(ctx context.Context, record slog.Record) error {
	for _, h := range m {
		if h.Enabled(ctx, record.Level) {
			_ = h.Handle(ctx, record.Clone())
		}
	}
	return nil
}
func (m multi) WithAttrs(attrs []slog.Attr) slog.Handler {
	out := make(multi, len(m))
	for i, h := range m {
		out[i] = h.WithAttrs(attrs)
	}
	return out
}
func (m multi) WithGroup(name string) slog.Handler {
	out := make(multi, len(m))
	for i, h := range m {
		out[i] = h.WithGroup(name)
	}
	return out
}

func main() {}
