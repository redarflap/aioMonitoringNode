# Plan

What to build next, simplest first. `ARCHITECTURE.md` has the target design.

- One step at a time. Before starting a step, expand it here into small sub-steps, each with a check and a commit.
- When a decision changes, update `ARCHITECTURE.md` in the same commit.
- "Decide first" items need the user's answer before any code.
- For now only the firmware gets developed; all hardware tests come at the end. A step is checked with host tests and builds, and anything that needs a board goes straight to "Open hardware checks" instead of becoming a sub-step.

## 7b. Heat meter: the SensoStar U instead of the Allmess

The heat meter will be an Engelmann SensoStar U with a module slot ("Modul" on the top edge of its front cover). The node takes a communication module's place on the meter's internal 12-pin connector and talks plain UART to it: 2400 baud 8E1, at the meter's logic level. There's no M-Bus master circuit and no bus voltage. On that UART the meter speaks M-Bus frames, but it wants Engelmann's own requests, the ones [esphome-sensostar](https://github.com/STB3/esphome-sensostar) (MIT) recorded from an original module. Everything that only served wired M-Bus or the Allmess goes.

Decided:
- **Requests:** 5 setup frames, then one poll frame per read, byte for byte as esphome-sensostar sends them. Nobody knows what the bytes mean. The meter answers a setup frame with `E5` or a frame, and the poll with its data (RSP_UD, CI 72). Leave 20 ms after an answer before the next request; give up 2 s after a request's end.
- **When to set up:** after boot and after every failed poll, so a meter reset or a replugged cable fixes itself.
- **Kind 5:** `status` (the M-Bus header's status bits) becomes `errors`, the meter's error-flag record (VIF `FD 17`). Its bits, as esphome-sensostar reads them: `sensor1_break` 0, `sensor1_short` 1, `sensor2_break` 2, `sensor2_short` 3, `flow_error` 4, `electronics_error` 5, `reset` 6, `battery_low` 7. 0xFF stays the missing value: a sensor can't be broken and shorted at once.
- **Parser:** the record walk stays generic, because the SensoStar sends standard records in kWh or MWh, depending on its setup. The header's status byte isn't read any more.
- **Names:** `crates/mbus` becomes `crates/sensostar`.
- **Pins:** the board's `mbus` pins become `uart = { rx, tx }`, where `tx` is optional: eder leaves it out, heatmeter needs it. `c6-dev` gets placeholder pins away from GPIO 16, because UART0's boot log would go into the meter.

Sub-steps:
1. **Kind 5's error flags.**
   - `crates/proto/src/heatmeter.rs`: `status` becomes `errors` with the 8 bits. `crates/mbus` reads them from the `FD 17` record instead of the header.
   - Regenerate `schemas.json`, and update the decoder test, the firmware's log line and ARCHITECTURE's kind 5 row.
   - **Check:** `cargo test`, `cargo xtask schemas`, `node --test decoder/decode.test.js`, `cargo xtask build heatmeter`. **Commit.**
2. **SensoStar requests.**
   - `crates/mbus` becomes `crates/sensostar`. The setup and poll frames replace `snd_nke`/`req_ud2`, and `Reply` also notices an `E5`. The wired bus's ack timeout and turnaround go.
   - The firmware task sets the meter up, then polls it. The power-up wait goes.
   - **Check:** `cargo test -p sensostar`, the RISC-V library build, `cargo xtask build heatmeter`, `cargo xtask clippy heatmeter`. **Commit.**
3. **Pins.**
   - `mbus` becomes `uart.tx` (xtask, `boards.toml`, firmware, `.vscode/settings.json`). `c6-dev` gets placeholder UART pins.
   - New reason why heatmeter needs `always-on`.
   - **Check:** `cargo test -p xtask`, `cargo xtask check`, `cargo xtask build --all`. **Commit.**
4. **Wrap up.**
   - Update the CLAUDE.md goal line and ARCHITECTURE.
   - Rewrite the heat meter's open hardware checks for the SensoStar, then delete this step.
   - **Check:** `git grep -i -E "m-bus|mbus|allmess"` finds only the M-Bus frame format. Everything builds and passes. **Commit.**

## 8. Reflash the legacy nodes

- temp-stations = `battery` + `ds18b20`, deep sleep. The gateways are in `nodes.toml` already: `eder-gateway` and `pyromat-gateway` (set the real pins of `pyromat-s3` first).
- One node at a time: reflash, then remove its ID from `reserved_node_ids`.
- When all are done: delete the legacy Node-RED flow and `docs/legacy-porting.md`.

**Check:** every node shows up in HA, and `reserved_node_ids` is empty.

## Open hardware checks

Built and committed, but not yet tried on a board. Delete each line once it passes.

### `heatmeter` on the heat meter (step 7)

On `c6-dev` with its M-Bus master circuit on GPIO 16/17 (TX/RX): wire the M-Bus pair to the meter's M-Bus terminals (either way round), paste the new `decoder/decode.js` into the Node-RED function node, then `cargo xtask run heatmeter`.

- 3 s after boot the log shows `heatmeter: first reply 68 ...`. Write down the meter model from its label, and copy the hex into a test in `crates/mbus`: it's the best test there is.
- No first reply: every try says `NoReply` with `received: 0`, or bytes but no frame, or `Bad`. Check the wiring and that the bus has its voltage at the meter (typically 24–36 V), then try inverting TX and RX in `mbus_uart` (`firmware/node/src/board/mod.rs`) with esp-hal's `with_output_inverter` / `with_input_inverter`. If that's it, make it an `invert` flag of `mbus` in `boards.toml`.
- HA shows `heatmeter energy`, `volume`, `power`, `flow`, `temp_flow` and `temp_return` under the heatmeter device, matching the meter's display (energy in whole kWh, volume in whole litres, both cut off). A value that stays unknown: the meter sends it in a unit or coding that `crates/mbus` doesn't read yet; the first reply shows which.
- The four status flags are off, unless the meter's display shows an error.
- Over a day, the meter answers every poll (every 30 s). Some battery meters limit M-Bus readouts: if it stops answering, raise `min_interval`.
- With the M-Bus pair unplugged, the values turn unknown within one `min_interval`.
- GPIO 16 is also UART0's TX, so the chip's boot log goes out on the bus at reset, at 115200 baud. The meter should ignore it; the first poll comes 3 s later.

### Deep sleep on dev-c6-sleep and dev-s3-sleep (step 6)

First set the real 1-Wire pins of the board in `boards.toml` (GPIO 0–7 on the C6), wire 2–3 DS18B20s with VDD and a 4.7 kΩ pull-up to 3.3 V, then `cargo xtask run dev-c6-sleep`, and the same for `dev-s3-sleep` on the t3s3. The log shows only the HP core's wakes; the coprocessor doesn't log.

- The first boot logs the search, then the node sleeps; about a second later it wakes and sends the first packet with every sensor.
- With steady temperatures, a packet comes every `heartbeat` (up to `min_interval` late). Warming a sensor by hand sends one within about `min_interval`.
- Unplugging a sensor removes it from the next packet; plugging it back in brings it back, without a false 85 °C.
- A sensor found at boot but never in a packet means the coprocessor's 1-Wire reads fail: tune `WRITE_1_LOW_US`, `READ_LOW_US` and `READ_SAMPLE_US` in `firmware/lp-tempsense/src/c6.rs` or `s3.rs`. The delays assume a 17.5 MHz coprocessor clock.
- S3: packets come every `min_interval` when temperatures change, not every few ms or never. That shows the ULP sets its own timer period, which no ESP-IDF API does. If it doesn't, keep a fixed short period from the HP core and count wakes on the ULP instead.
- Pressing reset while the node sleeps gives a cold boot and a packet within about a second.
- The sleep current is low (tens of µA, plus the board's regulator and LEDs). If not: check the log for `radio didn't go to sleep`; an SX126x also wakes when its NSS pin floats low, so hold the LoRa CS pin high during deep sleep.

### `eder` side by side with the legacy gateway (step 5)

On a spare board, next to the legacy gateway: give its `boards.toml` entry `uart = { rx = <pin> }`, wire that pin and GND to the Eder's TX line (in parallel to the legacy gateway's RX), add `sources.eder = {}` to its node, paste the new `decoder/decode.js` into the Node-RED function node, then `cargo xtask run <node>`.

- The log shows an `eder:` line per telegram, and no `dropped` warnings after the first one. If every burst is dropped as too long, telegrams follow each other closer than `GAP_MS` (5 ms): lower it in `crates/eder`.
- HA shows `eder warning`, `error`, `refill`, `pump1` and `rapid_degassing` as on/off sensors that match the Eder's display (`pump1` on while the pump runs). The legacy ones differ: they decoded the flags wrongly.
- Pressure, target pressures, level, temperature and refill start/stop/rest match the legacy "Expansionsautomat" sensors.
- With the RX wire unplugged, the values turn unknown after 5 minutes.

### `pyromat` side by side with the legacy gateway (step 5)

On a spare board with a CAN transceiver: give its `boards.toml` entry `can = { tx = <pin>, rx = <pin> }`, connect CAN H, CAN L and GND to the boiler's bus next to the legacy gateway, add `sources.pyromat = {}` to its node, paste the new `decoder/decode.js` into Node-RED, then `cargo xtask run <node>`.

- Once a minute the log counts frames, those with values, and no errors. Errors but no frames: check CAN H/L and the bitrate.
- The legacy gateway keeps working (listen-only never touches the bus).
- Temperatures, `rest_o2`, `rest_o2_target` and `fan_rpm` match the legacy "Holzkessel" sensors, without the legacy flips to 0 (like Rest-O2 Soll).
- Write down `air_primary`, `air_secondary`, `valve_return_mixing` and `valve_buffer` next to the legacy "Klappe primär/sekundär", "Mischer Rücklauf" and "Holzkessel Status". Then, in `crates/proto/src/pyromat.rs`, give them divisors and units, narrow the flaps to `u8` if their raw values stay at or below 254, and rename `valve_buffer` to `status` if it matches "Holzkessel Status".
- With the bus unplugged, the values turn unknown after 5 minutes.

When both pass, delete the eder-gateway and pyromat-gateway sections of `docs/legacy-porting.md`.

### `ds18b20` on dev-c6 (step 4)

First set the real 1-Wire pin of `c6-dev` in `boards.toml` (`onewire = [3]` is a placeholder), wire 2–3 DS18B20s with VDD and a 4.7 kΩ pull-up to 3.3 V, paste the new `decoder/decode.js` into the Node-RED function node, then `cargo xtask run dev-c6`.

- The log lists each sensor's ROM code with its `sensor_id`, and a temperature per sensor every `min_interval`.
- The sensors appear in HA as `ds18b20 <sensor_id>` under dev-c6.
- With steady temperatures, packets come only every `heartbeat`.
- Warming a sensor by hand sends a packet within `min_interval`.
- Unplugging a sensor removes it from the next packet (HA shows it as unknown); plugging it back in brings it back, without a false 85 °C.

### `battery` on dev-c6 (step 1)

First set the real battery pin and divider of `c6-dev` in `boards.toml`, then `cargo xtask run dev-c6`.

- The logged pin mV matches a multimeter at the ADC pin.
- The logged battery mV is within about 50 mV of a multimeter at the battery. If it's further off, fix `divider` in `boards.toml`.
- The gateway shows `64 04 xx` from dev-c6 every `heartbeat`, and `xx` × 20 mV matches the multimeter.
