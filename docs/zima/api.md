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
- `input`: only while subscribed, 60 Hz max: `{"t":"input","index":0,"lx":0..255,"ly":..,"rx":..,"ry":..,"l2":0..255,"r2":..,"buttons":u32,"gyro":[p,y,r],"accel":[x,y,z],"touch":[{"id":0..127,"x":0..1,"y":0..1}]}` (`touch`: v1.3, below). `buttons` bit order: Cross, Circle, Square, Triangle, L1, R1, L3, R3, Share, Options, PS, Touch, DUp, DDown, DLeft, DRight, Mute, Capture, SL, SR (bit 0 upward).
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
- `shutdown` -> `ok`, then the core process exits (the app's Quit and
  refresh). Not to be confused with `stop`, which only stops the controller
  service.

Unknown `t` -> `err` code `unknown`. The core never blocks the controller
threads on the pipe: events go through a bounded queue (drop oldest `input`
first).

## Process model
`DS4ZimaCore.exe --headless` starts the core with no WPF window and no tray, and
serves the pipe. The core exits 5 s after the last client disconnects only if
launched with `--exit-with-ui`.

The UI (`DS4Zima.exe`) owns the core for as long as it runs; there is no start
or stop button.

- At launch it asks any core already on the pipe to `shutdown`, then starts its
  own with `--headless --exit-with-ui`.
- The core is put in a Windows job object with kill-on-close and no breakaway,
  so the DualSense audio helper (the core relaunching itself) is in it too and
  ends when DS4Zima ends.
- VIIPER is not a process. The core loads `Runtime\DS4ZimaViiper.dll` and runs
  the server itself; it still talks to it over 127.0.0.1. If the server stops
  by itself after it was ready, or panics, the core exits and the next bullet
  applies.
- A core that stops on its own is started again after 1, 2, 5, 10, 20, then
  every 30 s. The delays start over after a session of 60 s.
- The refresh button sends `shutdown` and starts a new core. Quit sends
  `shutdown` and waits. Either way a core still running after 10 s is
  terminated.

The window's close button hides DS4Zima to the notification area (Settings,
"Close button minimises to tray", on by default). The tray icon opens the window
on click and has "Open DS4Zima" and "Quit". A second `DS4Zima.exe` shows the
running one's window and exits. `DS4Zima.exe --tray` starts hidden; the
`launchAtStartup` setting registers that in the current user's `Run` key.

Before starting a framework-dependent core (no `coreclr.dll` beside it), the UI
checks for the x64 .NET 10 Desktop Runtime. When it is missing the UI does not
launch the core; it offers Microsoft's installer download and Retry. This needs
no protocol message.

## v1.1: Joy-Con link / unlink

Controller gains an optional `joyCon` object (present for original Joy-Cons
and Joy-Con 2, absent for everything else):

```
"joyCon": {
  "side": "L" | "R",
  "linked": bool,              // part of a joined pair right now
  "partner": index | null,     // the other half's controller index when linked
  "owner": bool,               // linked: this half owns the pair's profile and virtual pad
  "canLink": bool,             // standalone and at least one opposite-side standalone Joy-Con exists
  "hold": "Vertical" | "Horizontal",   // standalone hold style (sideways = Horizontal)
  "generation": "Original" | "JoyCon2"
}
```

A joined pair is reported as two Controller entries that point at each other
(`partner`); the owner carries `profile`, `outputSlot`, `outputType`. The UI
shows them as one card.

Settings key `joyConPairing`: `"auto"` (core joins L+R by itself, uses the
saved pairs first) or `"manual"` (only explicit link requests and gestures).
Default `"auto"`.

Requests:
- `joycon.link` `{"index":2,"partner":3}` (`partner` optional: when omitted
  and exactly one opposite-side standalone Joy-Con exists, use it, else
  `err` code `ambiguous` with `"candidates":[indices]`). `index` keeps its
  profile and virtual pad. Works in either pairing mode: in `auto` mode a
  manual link is remembered as a saved pair.
- `joycon.unlink` `{"index":2}` (either half). Both halves become standalone
  controllers, each with its own virtual pad and profile; in `auto` mode the
  pair is forgotten so it is not rejoined automatically until linked again.
- `joycon.setHold` `{"index":2,"hold":"Horizontal"}`
- `controller.identify` on a Joy-Con flashes its player LEDs and rumbles.

Event `joyconGesture` `{"t":"joyconGesture","kind":"linked"|"unlinked","indices":[2,3]}`
when a pair changes because of a button gesture on the controllers (see
core: press L on a left and R on a right Joy-Con within 0.5 s to link;
hold SL+SR on one half for 2 s to unlink it), so the UI can toast it.

Core behaviour notes:
- Auto-mode rule: an explicit unlink (request, gesture or UI) deletes the saved
  pair and stops auto mode from re-joining exactly that left+right combination.
  Either half may still auto-pair with a different Joy-Con. Any explicit link
  that involves either half lifts the block. The block is kept in memory only,
  so it ends when the core exits. Saved pairs are joined before any other
  auto-pairing, in both modes.
- A joined Joy-Con 2 pair is a single device in the core, so it is reported as
  one Controller with `linked` true, `owner` true and `partner` null.
- Link and unlink button gestures are recognised on original Joy-Cons only.

### Sideways (Horizontal) standalone Joy-Con mapping

A standalone Joy-Con with `hold` = `Horizontal` maps by physical position as
the player holds it sideways (rail facing away, SL/SR on top):
- The four face buttons (A/B/X/Y on a right Joy-Con, the four arrow buttons
  on a left one) map by where they sit: top = Triangle, right = Circle,
  bottom = Cross, left = Square.
- The stick is rotated 90 degrees so pushing it away from the player is up
  and to the player's right is right.
- SL = L1, SR = R1. A single Joy-Con has no d-pad, so no d-pad output.
- Motion is rotated the same way (already implemented in
  LegacyJoyConProfileProjection).

## v1.2: controller types

The core ignores controllers whose family is switched off. v1.2 reports them
and lets the UI turn families on and off. The handshake `proto` stays 1; every
addition is a new field, event or request.

Families: `DS4`, `DualSense`, `SwitchPro`, `JoyCon`, `GenericHid`, `DS3`,
`GameCube`.

`snapshot` gains:
- `deviceSupport`: `{"DS4":true,"DualSense":false,...}` (all seven families).
- `blockedDevices`: `[{"family":"DualSense","name":"DualSense","conn":"BT"}]`,
  connected controllers that are ignored because their family is off. Empty
  while the service is stopped.

The `controllers` event carries `blockedDevices` too, and is also sent when
only that list changes. Event `deviceSupport`
`{"t":"deviceSupport","families":{...}}` is sent when a family changes (for
example when the core turns one on by itself).

Requests:
- `deviceSupport.get` -> `{"families":{...}}`
- `deviceSupport.set` `{"family":"DualSense","enabled":true}` ->
  `{"families":{...}}`. Saved at once. Turning a family on looks for
  connected controllers again. Turning it off applies the next time such a
  controller connects, and the core never turns it back on by itself. Errors:
  `badvalue` (unknown family), `badrequest`, `failed` (could not save).

Defaults (headless core): DS4, DualSense, SwitchPro, JoyCon and GenericHid are
on, and a detected controller's family is turned on automatically. DS3 (needs
a third-party driver) and GameCube (opt-in upstream) stay off until turned on.
Values already saved in `Profiles.xml` win: a family saved as off stays off,
and shows up in `blockedDevices`, unless the file has automatic enabling on and
the user never turned that family off.

A Switch 2 GameCube pad is listed until the service stops or the family is
turned on, even if it is unplugged first.

## v1.3: touchpad contacts

The `input` event gains `touch`: the fingers on a DS4 or DualSense touchpad,
up to two, empty when none are down and for every other controller.
`x` runs from the left edge and `y` from the top (far) edge, both 0..1; the core
normalises by the pad's size (DS4 1920x943, DualSense 1920x1080). `id` is the
controller's contact number: it changes with every new touch, so it tells a
continuing swipe from a new one. The physical click is still `buttons` bit
11 (Touch); the pad has one switch, and left/right/upper zones exist only in
profile mappings.

`Controller.color` (`"#RRGGBB"`, DS4 and DualSense only) is the colour the
light is showing now, including profile, battery and charging effects. A change
is sent in a `controllers` event.

Motion axes, for drawing: DS4Windows `accel` is x, y negated and z as reported,
so flat on a table is `[0,-1,0]`, `z` > 0 means the top edge is pitched away
from the player and `z` < 0 that it is raised.

## v1.4: lightbar colour and auto profiles

The handshake `proto` stays 1. A core older than v1.4 answers these with `err`
code `unknown`.

### Lightbar

- `lightbar.set` `{"profile":"Default","color":"#RRGGBB"}` -> `ok`. Writes a
  fixed colour into the profile: `Color`, `LightbarMode` = `DS4Win` and
  `Rainbow` = 0; everything else in the file is kept. Every controller using the
  profile shows it at once, without a profile reload, and the change arrives as
  `Controller.color` in a `controllers` event. Errors: `badvalue`, `badname`,
  `notfound`, `badxml`, `readonly`, `io`. A profile that shows the battery level
  keeps doing so, with `color` as its full-charge colour.

`Controller.color` includes dimming. The UI draws its hue at full brightness and
shows the brightness (largest channel / 255) as the length of the light.

### Auto profiles

The rules are the core's `Auto Profiles.xml`; the core watches the foreground
window and switches profiles itself.

Rule = `{"path":"C:\\Games\\game.exe","title":"","device":"Any|DualSense|DS4|DS3|SwitchPro|JoyCons","enabled":true,"applyToAll":false,"profiles":[8 strings],"turnOff":false}`

- `path` and `title` match ignoring case; a leading `^` means "starts with",
  a leading `*` "contains" and a trailing `$` "ends with". At least one of the
  two is set.
- `profiles[n]` is for controller n+1; `""` leaves it as it is. With
  `applyToAll`, `profiles[0]` is used for every controller.
- `turnOff` stops the controller service while the program is in front.

Requests:
- `autoProfile.get` -> `{"rules":[Rule]}`
- `autoProfile.set` `{"rules":[Rule]}` replaces the whole list and saves it ->
  `{"rules":[Rule]}`. Errors: `badrequest` (a malformed rule; nothing changes),
  `readonly`.

`profile.rename` renames the profile in the rules too; `profile.delete` sets
those entries to `""`. Whether leaving a matched program goes back to the
controller's own profile is the setting `autoProfileRevertDefaultProfile`.

## v1.5: gyro calibration

The handshake `proto` stays 1. A core older than v1.5 answers the request with
`err` code `unknown`.

The core keeps each controller's gyro bias up to date by itself: whenever the
controller has been still for 1.5 s, the bias moves towards the measured rate.
This needs no message.

- `gyro.calibrate` `{"slot":0}` -> `ok`. `slot` is the controller's `index`
  (not an output slot). Measures the bias afresh: 1 s to let go of the
  controller, then a 5 s still sample. A joined Joy-Con pair calibrates both
  halves. Errors: `badindex`, `notfound`.
- Event `gyroCalibration`
  `{"t":"gyroCalibration","slot":0,"state":"calibrating","progress":0.4}`.
  `state` is `idle`, `calibrating`, `done` or `failed` (the controller moved;
  the old bias stays). `progress` is 0..1. Sent when it changes (max 4/s), and
  again to a new client for any controller not `idle`. A later automatic
  calibration turns `failed` into `idle`. Switch 2 controllers use their own
  calibrator, which reports `failed` after 15 s without a still sample.
