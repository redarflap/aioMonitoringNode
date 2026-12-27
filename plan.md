# Plan

What to build next, simplest first. `ARCHITECTURE.md` has the target design.

- One step at a time. Before starting a step, expand it here into small sub-steps, each with a check and a commit.
- When a decision changes, update `ARCHITECTURE.md` in the same commit.
- "Decide first" items need the user's answer before any code.
- For now only the firmware gets developed; all hardware tests come at the end. A step is checked with host tests and builds, and anything that needs a board goes straight to "Open hardware checks" instead of becoming a sub-step.

## 7c. Poll the heat meter less often without flow

Answering costs the meter's battery, and 2-minute values only matter while the house is heating. The circulation pump runs only on demand, so the node decides from the meter's own readings:

| Situation | Poll every |
|---|---|
| Water flowing | `min_interval` (120 s) |
| No flow | `idle_interval` (600 s) |
| No flow for 2 days | `long_idle_interval` (3600 s) |

- **Water flowing** means: `flow` is above 0, or `volume` went up since the last good poll. The volume catches a short pump run between two slow polls.
- **A failed poll:** try again after `min_interval`, so a replugged cable recovers quickly. It doesn't restart the 2 days.
- **A missing value:** without `flow`, the volume decides, and the other way round. Without both, it counts as a failed poll.
- **After a restart** the 2 days start again.
- **Accepted downside:** the start of heating can show up to 10 minutes late, or up to an hour after 2 days without flow. Energy and volume stay correct, because the meter counts them itself.
- **Expected gain, a rough guess** from the battery lives Engelmann gives for its M-Bus module: 11–12 years when always polling every 2 minutes, about 14 with `idle_interval` (if water flows a quarter of the year), perhaps half a year more with `long_idle_interval`.
- The DS18B20s and the send policy don't change: sensors are still read every `min_interval`, and packets between two slow polls repeat the meter's last values.

Sub-steps, each with a commit:

1. The choice of the next interval in `crates/sensostar` (`Schedule` in `schedule.rs`; it remembers the last volume and the last flow). **Check:** host tests for all three cases, a volume rise with `flow` at 0, a failed poll, missing values, and a restart. **Done.**
2. The settings in `nodes.toml`: `sources.heatmeter = { idle_interval = 600, long_idle_interval = 3600 }`. The 2 days stay fixed in the code. Both are required, and the xtask rejects anything but `min_interval ≤ idle_interval ≤ long_idle_interval`. **Check:** xtask tests. **Done.**
3. `firmware/node/src/sources/heatmeter.rs` waits for the chosen interval instead of its fixed ticker, and logs when it changes. Update `ARCHITECTURE.md`, and "every 2 minutes" in the hardware checks below. **Check:** it builds; add to the hardware checks that the log shows the change to 10 minutes without flow and back to 2 minutes with it.

## 8. Reflash the legacy nodes

- First, give every board's flash two firmware slots (a partition table for `espflash`, smallest flash 4 MB). Updates over Wi-Fi (step 10) need them, and changing them later means another USB flash of every node.
- temp-stations = `battery` + `ds18b20`, deep sleep. The gateways are in `nodes.toml` already, on their new boards: `eder-gateway` and `pyromat-gateway`. To flash the old `pyromat-s3` instead, set its real pins in `boards.toml` first.
- One node at a time: reflash, then remove its ID from `reserved_node_ids`.
- When all are done: delete the legacy Node-RED flow and `docs/legacy-porting.md`.

**Check:** every node shows up in HA, and `reserved_node_ids` is empty.

## 8b. Firmware for the new boards

**Done** (2026-12-27): prepare the firmware while the ordered boards are on their way, so each one can be flashed as soon as it's soldered. Host tests and builds only.

Decided (user, 2026-12-27): switch the existing nodes to the new boards in `nodes.toml` right away. The old boards keep their entries in `boards.toml`, so flashing one of them again only takes changing its node's `board` line back.

Sub-steps, each with a commit:

1. **Pyromat board,** also the Eder's: one `boards.toml` entry `pyromat-c6` with `can`, `uart` and `onewire` pins (`docs/pyromat-board.md`, `docs/eder-board.md`), and both gateways switched to it. **Check:** both build for the C6; so far the `pyromat` source was only built for the S3. **Done.**
2. **Heat meter board:** its entry `heatmeter-c6` (`docs/heatmeter-board.md`), and the `heatmeter` node switched to it. Without the `battery` source for now. **Check:** it builds. **Done.**
3. **Switched 1-Wire supply in the config:** `onewire_power = <pin>` in `boards.toml` (high = on), checked by the xtask and passed to the firmware. **Check:** xtask tests. **Done.**
4. **Switched 1-Wire supply in the firmware:** the coprocessor switches it on for each poll and off afterwards, the main core for the search at cold boot. While it's off, nothing may feed the sensors through the data lines. A sensor starts every poll at its power-on value of 85 °C, so exactly 85 °C doesn't count. **Check:** host tests in `crates/lp-shared`, and the deep-sleep nodes build. **Done.**
5. **Keep the C6's low-power pins alive in deep sleep:** esp-hal powers them down whenever the coprocessor halts, which would cut the sensor supply during the conversion. **Check:** it builds; the rest needs a board. **Done.**
6. **Temp station:** its entry `temp-station-c6` (`docs/temp-station-board.md`) and a deep-sleep node `temp-station`, with the legacy feather-s3's intervals. **Check:** it builds, and `schemas.json` has the node. **Done.**
7. **Stop at a low battery** (`docs/temp-station-board.md`, "Firmware"): below 3.2 V, the node sends one last packet and stops polling, until the cell is charged again. **Check:** xtask tests, and it builds. **Done.**

**Check:** `cargo xtask check` passes, and every node builds for its new board.

## 9. New Pyromat board

A custom ESP32-C6 board to replace the S3 one in `pyromat-gateway`. Status, decisions and measurements: `docs/pyromat-board.md`. What to order for all new boards: `docs/order-list.md`. What each group of parts does and what to check, for all new boards: `docs/board-guide/README.md`. Start only when the user says so. Ideas for later boards: `docs/next-board.md`.

**Check:** the new board sends the same values as the old one.

## 9b. New temp-station board

A custom ESP32-C6 battery board for a deep-sleep temp station: 3 1-Wire buses, one 18650 cell, charged over USB. Status, decisions and open questions: `docs/temp-station-board.md`. It needs one firmware change: the coprocessor switches the sensor supply for each poll.

**Check:** the node sends all 6 temperatures and its battery voltage, from the cell and from USB.

## 9c. New heat meter board

A custom ESP32-C6 board for the `heatmeter` node, inside the meter: external 5 V. The meter keeps its own battery at first; later the board can power it too, with the battery as backup. Status, decisions and what to measure: `docs/heatmeter-board.md`. Step 7c isn't needed once the board powers the meter.

**Check:** the node sends the meter's values, and the meter keeps running with the 5 V unplugged.

## 9d. Eder gateway on a spare Pyromat board

A second Pyromat board without its CAN parts, inside the Eder's panel housing, with its own receiver parts fitted instead. Those five parts are on the board since 2026-12-25 (`docs/pyromat-board.md`, "Receiver for the Eder"). It replaces the FeatherS3 in `eder-gateway`. Status and wiring: `docs/eder-board.md`. It fits, and the supply is measured (11.2 V).

**Check:** the new board sends the same values as the old one, and keeps doing so after the Eder's power was off and on again.

## 10. Debug mode over Wi-Fi

Troubleshoot and update a node from a phone or laptop browser. How it behaves: "Debug mode" in `ARCHITECTURE.md`. In this order:

1. Update the pinned esp-* crates together: `esp-radio` 1.0.0-rc.0 needs `esp-hal` 1.3, we use 1.2.2. Take the final 1.0 if it's out by then. Wi-Fi also needs a heap. **Check:** every node builds.
2. The settings: `wifi_at_power_on` in `nodes.toml`, on only for `heatmeter`, and the password from `AIO_WIFI_PASSWORD`. **Check:** xtask tests, and CI builds with a dummy password.
3. Holding BOOT for 3 s starts the node's own Wi-Fi, with the password and the time limits. **Check:** it builds.
4. The same when the power comes back, on nodes with `wifi_at_power_on`. **Check:** it builds.
5. Status page: `GET /` and `GET /status` with the latest values, errors and uptime, and `POST /send` for "send a packet now". **Check:** host tests for the JSON.
6. Firmware upload into the second slot, `POST /update`, which rejects another node's firmware. Find out first whether the bootloader goes back to the old firmware by itself when the new one fails. **Check:** host tests for the node name check.

The live log stays on USB for now: it's compressed (`defmt`), so a phone browser can't read it.

Each node needs a 2.4 GHz antenna on its ESP32 module's own socket. On the heat meter board, try whether it fits under the lid before closing the meter.

**Check on the boards:**

- A phone updates a node, and the node then sends as before. A broken upload doesn't stop it, and neither does another node's firmware: it's rejected.
- LoRa packets keep coming while the Wi-Fi is on.
- `heatmeter` opens its Wi-Fi after replugging the 5 V, but not after an update. It doesn't restart while the Wi-Fi is on: on the C6, a brown-out can look like a power-on, so a weak charger could restart it over and over.

## Later: the heating pump over Modbus RTU

Read the Grundfos MAGNA3 next to the boiler (flow, head, power, energy, temperature, alarms) from the Pyromat node. Waits for its CIM 200 module (about 300 €). The board side is ready: holes for an RS-485 adapter (J6 in `docs/pyromat-board.md`, which also lists what the adapter needs). Then: the adapter, a small Modbus RTU master, and the register list from Grundfos's CIM 200 functional profile.

## Open hardware checks

Built and committed, but not yet tried on a board. Delete each line once it passes.

### `heatmeter` on the SensoStar U (step 7b)

Before wiring:
- Check that the meter has "Modul" on the top edge of its front cover. Without it, there's no module connector.
- These steps are for the `SensorNodeC6` v1.0, with its built-in LoRa: set `board = "c6-dev"` for `heatmeter` in `nodes.toml` before flashing it. The entry there, `heatmeter-c6`, is the new board, and it waits for a radio pin (DIO0) that the `SensorNodeC6` doesn't have wired, so every send would fail. Both use the same two pins for the meter. Fallback: the old FeatherS3, `board = "feather-s3-meter"` in `nodes.toml`, wired as in `docs/feather-s3-meter-wiring.png`.
- **Never connect the meter to the board's "MBUS" plug or to anything around it:** there are 30 V whenever the board has power.
- Count the connector's pins from [esphome-sensostar's photo](https://github.com/STB3/esphome-sensostar/blob/main/pictures/Sensostar_internal_connector.png): pin 1 is bottom right, pin 2 bottom left. Its schematics number the connector mirrored.
- The meter's logic level is about 3 V, not inverted: esphome-sensostar's boards supply the meter with 3.0–3.3 V and connect its UART straight to the ESP through 100 Ω. So no level shifter, and never a MAX3232: its RS-232 levels could damage the meter.
- The idle level of pin 6 (the meter's TX) is 3.17 V (measured 2026-12-22), but only with the 56 kΩ on pin 10. Without it, the pin stays at 0 V.
- Keep the meter's own battery plugged in. esphome-sensostar unplugs it only because its board supplies the meter through pin 3, and warns that the meter may stop working for good after a longer time without power.

Wire the connector, as in the picture `docs/c6-meter-wiring.png`:

| Meter pin | Connect to |
|---|---|
| 2 | GND: the lower pad of the empty resistor R712, next to "ADC1 CH5" (the top pad of that column, R713, has 3.3 V), or "−" of the VIN plug |
| 5 (meter RX) | "ADC1 CH5", square hole: IO5 (the ESP's TX), through 1 kΩ |
| 6 (meter TX) | "ADC1 CH4", square hole: IO4 (the ESP's RX), through 1 kΩ |
| 10 | a 56 kΩ resistor to GND, for example to pin 12 right next to it |
| 3 | nothing: the node never runs from the meter's battery |

Don't use the 1-Wire jacks: their 2.2 kΩ pull-ups are too strong for the meter's TX behind 1 kΩ, and they carry 5 V.

Power the board over USB. The meter's wires can stay connected while USB is off: the dead ESP32 draws no current from the meter's battery. Measured on 2026-12-24 with USB unplugged: 0 mV across both 1 kΩ resistors (1 mV would be 1 µA), with pin 6 still at 3.17 V. So ignore the picture's note about the order of unplugging. This wasn't measured on the FeatherS3: there, plug in USB before the wires, and unplug the wires before USB. The DS18B20s aren't part of this test, so the log shows 0 sensors, maybe after a warning about their bus.

Then paste the new `decoder/decode.js` into the Node-RED function node and run `cargo xtask run heatmeter`.

- **Passed on 2026-12-24** on the `SensorNodeC6`, with counters still at 0: the setup, the first reply (now a test in `crates/sensostar`) and the next poll. No inverted signals needed. The temperatures and their difference match the meter's display (22.82 / 22.24 °C, 0.58 K there; 23 / 22 °C, 0.57 K here).
- **`NoSetupAnswer { frame: 1 }` on every try:** the meter doesn't answer at all.
  - Check the wiring, whether TX and RX are swapped, and the 56 kΩ on pin 10.
  - Then try inverting TX and RX in `heatmeter_uart` (`firmware/node/src/board/mod.rs`) with esp-hal's `with_output_inverter` / `with_input_inverter`.
  - A later frame number means the meter stopped answering partway through the setup: compare with esphome-sensostar's sequence.
- **Set up, but the poll gives `NoReply` or `Bad`:** `received` shows how many bytes came, and the first reply's hex shows the frame.
- **The values in HA:** `heatmeter energy`, `volume`, `power`, `flow`, `temp_flow`, `temp_return` and `temp_diff` appear under the heatmeter device and match the meter's display. Energy is in whole kWh and volume in whole litres, both cut off. `temp_flow` and `temp_return` are estimates, up to 0.5 °C off the display.
  - A value that stays unknown means the meter sends it in a unit or coding that `crates/sensostar` doesn't read yet (energy in GJ, say). The first reply shows which.
- **The 8 error flags:** they're off, unless the meter's display shows an error (`H` and the flags in hex, 6th value of its main loop).
  - `flow_error` (`H 10`) is on until the meter is mounted: it means air in the pipe. It must go off once the pipe is filled, because the meter counts no energy or volume while it's on.
  - Flags that stay unknown mean the reply has no `FD 17` record.
- **The DS18B20s,** later on the new board: the log lists both ROM codes with their `sensor_id`, and they appear in HA as `ds18b20 <sensor_id>` under the heatmeter device.
- **Over a day:** the meter answers every poll (every 2 minutes), and after the first setup the log shows none again.
  - If the meter stops answering, raise `min_interval`: it runs on its own battery.
  - New values come only every 2 minutes, so `min_interval` is 120 s. esphome-sensostar gets them every 10 s with a 15 kΩ resistor between pins 12 and 14 of the meter's second connector (the display then shows a plug). Leave it out: it probably drains the meter's battery faster.
- **Unplugging:** with the cable unplugged, the values turn unknown within one `min_interval`. Plugged back in, the next try sets the meter up again and the values come back.

### Deep sleep on dev-c6-sleep and dev-s3-sleep (step 6)

First set the real 1-Wire pins of the board in `boards.toml` (GPIO 0–7 on the C6), wire 2–3 DS18B20s with VDD and a 4.7 kΩ pull-up to 3.3 V, then `cargo xtask run dev-c6-sleep`, and the same for `dev-s3-sleep` on the t3s3. The log shows only the HP core's wakes; the coprocessor doesn't log.

- The first boot logs the search, then the node sleeps; about a second later it wakes and sends the first packet with every sensor.
- With steady temperatures, a packet comes every `heartbeat` (up to `min_interval` late). Warming a sensor by hand sends one within about `min_interval`.
- Unplugging a sensor removes it from the next packet; plugging it back in brings it back, without a false 85 °C.
- A sensor found at boot but never in a packet means the coprocessor's 1-Wire reads fail: tune `WRITE_1_LOW_US`, `READ_LOW_US` and `READ_SAMPLE_US` in `firmware/lp-tempsense/src/c6.rs` or `s3.rs`. The delays assume a 17.5 MHz coprocessor clock.
- S3: packets come every `min_interval` when temperatures change, not every few ms or never. That shows the ULP sets its own timer period, which no ESP-IDF API does. If it doesn't, keep a fixed short period from the HP core and count wakes on the ULP instead.
- Pressing reset while the node sleeps gives a cold boot and a packet within about a second.
- The sleep current is low (tens of µA, plus the board's regulator and LEDs). If not: check the log for `radio didn't go to sleep`; then measure whether CS and RST stay at 3.3 V and SCK and MOSI at 0 V during the sleep (`hold_radio_pins` freezes them).

### `temp-station` on its new board (step 8b)

First test the charger and the battery protection (`docs/temp-station-board.md`). Then plug in 2–3 DS18B20s, `cargo xtask run temp-station`, and go through the deep-sleep checks above. New here:

- The sensor supply (IO1) is on only for the search at start-up and for about 0.8 s per poll, and 0 V in between, also at the 1-Wire pins. If the pin drops earlier, during the conversion, the C6's low-power pins lose their power in deep sleep (`keep_lp_peripherals_on` in `board/coprocessor.rs`). In HA, all sensors then go missing, because they have no power when they're read.
- Polls come every `min_interval`. If the node sends only at a cold boot and then every 2 × `heartbeat`, the coprocessor doesn't wake up: the same cause.
- The sleep current, measured at the cell: about 15 µA between polls.
- The stop at a low battery, with a lab supply instead of the cell: below 3.2 V the node sends one more packet, at the next heartbeat or change, and logs `battery too low`. Then nothing comes any more, and a reset at 3.3 V changes nothing. Above 3.4 V, it starts again with a reset, or by itself within 2 × `heartbeat` (1 hour).

### `eder` side by side with the legacy gateway (step 5)

On the new board (`pyromat-c6` with the receiver parts, see `docs/eder-board.md`), next to the legacy gateway: wire D-Sub pin 1 to the Eder's TXD, in parallel to the legacy gateway's MAX3232 input, and pin 3 to GND. Paste the new `decoder/decode.js` into the Node-RED function node, then `cargo xtask run eder-gateway`.

- The log shows an `eder:` line per telegram, and no `dropped` warnings after the first one. If every burst is dropped as too long, telegrams follow each other closer than `GAP_MS` (5 ms): lower it in `crates/eder`.
- HA shows `eder warning`, `error`, `refill`, `pump1` and `rapid_degassing` as on/off sensors that match the Eder's display (`pump1` on while the pump runs). The legacy ones differ: they decoded the flags wrongly.
- Pressure, target pressures, level, temperature and refill start/stop/rest match the legacy "Expansionsautomat" sensors.
- With the RX wire unplugged, the values turn unknown after 5 minutes.

### `pyromat` side by side with the legacy gateway (step 5)

On the new board (`pyromat-c6`, see `docs/pyromat-board.md`): connect CAN H, CAN L and GND to the boiler's bus next to the legacy gateway, paste the new `decoder/decode.js` into Node-RED, then `cargo xtask run pyromat-gateway`.

- Once a minute the log counts frames, those with values, and no errors. Errors but no frames: check CAN H/L and the bitrate.
- The legacy gateway keeps working (listen-only never touches the bus).
- Then unplug the legacy gateway: different frames must keep coming. It acknowledges frames and a listen-only node doesn't, so if nothing else on the bus does, the boiler repeats the same frame. In that case, switch TWAI to normal mode.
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
