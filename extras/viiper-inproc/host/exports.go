// SPDX-License-Identifier: GPL-3.0-or-later

package main

/*
#include <stdlib.h>
#include <string.h>

typedef void (*viiper_log_fn)(int level, const char *utf8);

static inline void viiper_call_log(viiper_log_fn fn, int level, const char *message) { fn(level, message); }
*/
import "C"

import (
	"encoding/json"
	"fmt"
	"time"
	"unsafe"
)

// Every exported function recovers: a panic must never unwind into the host.
func guard(result *C.int) {
	if p := recover(); p != nil {
		setLastError(fmt.Sprintf("panic: %v", p))
		*result = resultPanic
	}
}

//export ViiperSetLog
func ViiperSetLog(fn C.viiper_log_fn) {
	mu.Lock()
	defer mu.Unlock()
	if fn == nil {
		logSink = nil
		return
	}
	logSink = func(level int, message string) {
		text := C.CString(message)
		defer C.free(unsafe.Pointer(text))
		C.viiper_call_log(fn, C.int(level), text)
	}
}

// ViiperStart takes a JSON array with viiper.exe's arguments (UTF-8).
//
//export ViiperStart
func ViiperStart(argsJSON *C.char) (result C.int) {
	defer guard(&result)
	var args []string
	if err := json.Unmarshal([]byte(C.GoString(argsJSON)), &args); err != nil {
		setLastError("invalid arguments: " + err.Error())
		return resultFailed
	}
	return C.int(start(args))
}

//export ViiperStop
func ViiperStop(timeoutMilliseconds C.int) (result C.int) {
	defer guard(&result)
	return C.int(stop(time.Duration(timeoutMilliseconds) * time.Millisecond))
}

//export ViiperStatus
func ViiperStatus() (result C.int) {
	defer guard(&result)
	return C.int(status())
}

//export ViiperWait
func ViiperWait() (result C.int) {
	defer guard(&result)
	return C.int(wait())
}

// ViiperLastError copies the last failure, NUL terminated, and returns the
// number of bytes copied without the NUL.
//
//export ViiperLastError
func ViiperLastError(buffer *C.char, size C.int) (result C.int) {
	defer guard(&result)
	if buffer == nil || size <= 0 {
		return 0
	}
	out := unsafe.Slice((*byte)(unsafe.Pointer(buffer)), int(size))
	n := copy(out[:len(out)-1], readLastError())
	out[n] = 0
	return C.int(n)
}
