# DS4 Zima core <-> UI protocol, v1

Transport: Windows named pipe `\\.\pipe\ds4zima-v1`, duplex, byte mode, one
client at a time (a second client gets `{"t":"busy"}` and is closed). Messages
are UTF-8 JSON, one object per line (`\n` terminated). Current user only (pipe
ACL: owner SID).

Every message has `t` (type). Requests from the UI carry `id` (u32); the core
answers with `{"t":"ok","id":N,...}` or `{"t":"err","id":N,"code":"...","msg":"..."}`.
Events from the core carry no `id`.

## Handshake
UI -> `{"t":"hello","id":1,"proto":1,"client":"ds4zima-ui/0.1"}`
core -> `{"t":"ok","id":1,"proto":1,"core":"5.0.102-zima.1"}` then a full `snapshot` event.

## Events (core -> UI)
- `snapshot`: `{"t":"snapshot","controllers":[Controller],"slots":[Slot],"profiles":[string],"settings":Settings,"running":bool}`
- `controllers`: `{"t":"controllers","controllers":[Controller]}` whenever the set or any field other than live input changes (max 4/s).
- `slots`: `{"t":"slots","slots":[Slot]}`
- `profiles`: `{"t":"profiles","profiles":[string]}`
- `input`: only while subscribed, 60 Hz max: `{"t":"input","index":0,"lx":0..255,"ly":..,"rx":..,"ry":..,"l2":0..255,"r2":..,"buttons":u32,"gyro":[p,y,r],"accel":[x,y,z]}`. `buttons` bit order: Cross, Circle, Square, Triangle, L1, R1, L3, R3, Share, Options, PS, Touch, DUp, DDown, DLeft, DRight, Mute, Capture, SL, SR (bit 0 upward).
- `log`: `{"t":"log","time":"ISO-8601","level":"info|warn|error","msg":"..."}` (also the last 500 lines on connect, as one `logbatch` `{"t":"logbatch","lines":[...]}`).
- `link`: per controller every 2 s: `{"t":"link","index":0,"latencyMs":f,"dropsLastHour":n}`

Controller = `{"index":0,"mac":"60:6B:..","name":"JoyCon (L)","kind":"DS4|DualSense|JoyConL|JoyConR|JoyConPair|SwitchPro|Switch2Pro|GameCube|DS3|GenericHid|Other","conn":"BT|USB|SONYWA","battery":0..100,"charging":bool,"profile":"Default","outputSlot":1|null,"outputType":"X360|DS4|DualSense|XboxOne|GenericJoystick|None","exclusive":bool,"color":"#RRGGBB"|null,"pairedWith":index|null}`
Slot = `{"slot":1,"type":"X360|DS4|...|Empty","permanent":bool,"inputIndex":0|null}`
Settings = flat object of the user-facing global settings (see core `ZimaSettingsMap.cs`): key -> bool|number|string.

## Requests (UI -> core)
- `start` / `stop` / `restart`: start or stop the controller service.
- `subscribeInput` `{"index":0}` / `unsubscribeInput` `{"index":0}`
- `setProfile` `{"index":0,"profile":"Xbox"}` (also persists like the WPF combo box)
- `profile.list` -> `{"profiles":[...]}`
- `profile.get` `{"name":"Xbox"}` -> `{"xml":"<full profile XML>"}`
- `profile.put` `{"name":"Xbox","xml":"..."}` (write + reload if in use)
- `profile.create|duplicate|rename|delete` `{"name":..,"newName":..}`
- `slot.set` `{"slot":1,"type":"X360","permanent":true}`
- `settings.set` `{"key":"...","value":...}`
- `controller.disconnect` `{"index":0}` (BT disconnect)
- `controller.identify` `{"index":0}` (short rumble/LED flash)
- `log.export` `{"path":"..."}`
- `ping` -> `ok`

Unknown `t` -> `err` code `unknown`. The core never blocks the controller
threads on the pipe: events go through a bounded queue (drop oldest `input`
first).

## Process model
`DS4Windows.exe --headless` starts the core with no WPF window and no tray, and
serves the pipe. The UI (`DS4Zima.exe`) starts the core if the pipe is absent,
and the core exits 5 s after the last client disconnects only if launched with
`--exit-with-ui`.
