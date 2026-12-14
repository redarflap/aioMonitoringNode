# Plan

What to build next, simplest first. `ARCHITECTURE.md` has the target design.

- One step at a time. Before starting a step, expand it here into small sub-steps, each with a check and a commit.
- When a decision changes, update `ARCHITECTURE.md` in the same commit.
- "Decide first" items need the user's answer before any code.
- For now only the firmware gets developed; all hardware tests come at the end. A step is checked with host tests and builds, and anything that needs a board goes straight to "Open hardware checks" instead of becoming a sub-step.

## 7. `heatmeter`: the Allmess heat meter over M-Bus

The node is the M-Bus master: it powers the bus and asks, the meter answers. Wired M-Bus over a UART at 2400 baud, 8E1, as in the `heatingCircuitMonitor` draft (UART1, TX 16, RX 17; it got as far as sending `SND_NKE`). The source is `heatmeter`, not `allmess`: the meter's data records are standard (EN 13757-3), so any M-Bus heat meter works.

Decided:

- **Generic, no meter model yet.** `crates/mbus` follows EN 13757-3, tested with two real heat-meter replies from libmbus's test frames (Kamstrup Multical 601, Landis+Gyr Ultraheat T230). Which records the Allmess really sends, how often it updates them and whether it limits readouts goes to "Open hardware checks". There, the node logs its first reply as hex, which then becomes a test.
- **Kind 5** as in "Kinds" in `ARCHITECTURE.md`: `energy`, `volume`, `power`, `flow`, `temp_flow`, `temp_return` and the reply's `status` flags, 17 bytes. Left out: ΔT (= flow − return, HA can compute it), serial number, date, and stored values like last year's energy.
- **One meter per bus,** asked at address 0xFE (whichever meter is there answers): nothing to configure.
- **Plain UART levels and an always-powered bus.** The schematic isn't at hand. If the meter never answers, the hardware check says to try inverting TX/RX (esp-hal can do that in software).

How it works:

- **Every poll is a reset plus a request:** `SND_NKE` (the meter acks with `E5`), then `REQ_UD2` with FCB = 1 (`10 7B FE 79 16`). Not "`SND_NKE` once at boot": a meter that follows the standard repeats its last reply unless FCB toggles, and one with a multi-part reply would hand out the next part at each poll. After `SND_NKE` the first request must have FCB = 1 (m-bus.com, data link layer, 5.4), so a reset before each poll always gets the first part, which holds the current values, and the node keeps no state.
- **Every `min_interval`** the task polls, stores the section and wakes the report task; the send policy decides what goes out. No reply or a bad one: one retry, then `Heatmeter::MISSING`, so HA shows unknown instead of old values.
- **Picking the values:** only current values count: function "instantaneous", storage 0, tariff 0, subunit 0, a primary VIF without VIFE. The first matching record per field wins. Integers (signed) and BCD (with the `F` sign nibble) are scaled to wire units with integers, cut off like the meter's display; a value that doesn't fit its type is missing. Floats, plain-text VIFs and manufacturer data end the walk: what was found so far is kept.
- **The node is the M-Bus master:** it powers the bus, so `heatmeter` needs `always-on`, like the listening sources. UART1 at 2400 baud 8E1, TX and RX: `mbus = { tx, rx }` in `boards.toml`. Not UART0: `esp-println` may log there. `eder` uses UART1 too, so a node runs only one of them.
- **The node:** `heatmeter`, node_id 5, on `c6-dev`, with `mbus = { tx = 16, rx = 17 }` from the `heatingCircuitMonitor` draft, which ran on the same board (its LoRa pins match). `heartbeat` 300 s, `min_interval` 30 s.

1. **Kind 5 in `crates/proto`.** A `Heatmeter` section with 7 fields, encoded straight from `FIELDS`, and `STATUS_MASK` for the 4 flags.
   Check: golden bytes, missing values, thresholds (energy and volume ride along, power > 1 kW, temperatures > 0.5 °C, any flag), a multi-section test. Commit.
2. **`crates/mbus`.** `snd_nke` and `req_ud2` build the requests; `Reply` collects the bytes of the answer (skipping an echo before the `68` start byte) until the long frame is complete; `is_ack` spots the `E5`; `parse` checks the frame (start, length, checksum, stop, C field `RSP_UD`, CI `72`), takes the status byte, walks the records (DIF, DIFEs, VIF, VIFEs, data) and fills `proto::Heatmeter`.
   Check: host tests with both libmbus replies (expected values from their decodings), each unit conversion, BCD with sign, skipped records (stored, tariff, maximum, error state), the walk ending at manufacturer data, and bad frames (checksum, length, stop byte, wrong CI). Commit.
3. **xtask.** `mbus` pins (pin rules, `sources_have_pins`, `AIO_PIN_MBUS_*`), the `heatmeter` arms, `listens` becomes `needs_always_on` with a reason per source, a rule against `eder` + `heatmeter` on one node, the board's pins and the node, then `cargo xtask schemas`; the decoder test expects the new node.
   Check: `cargo test`, `cargo xtask check` (fails with heatmeter on a deep-sleep node, or next to eder), the diff of `schemas.json` shows kind 5 and the node, `node --test decoder/decode.test.js`. Commit.
4. **Firmware `heatmeter`.** `src/board/` builds the async UART; the task polls, logs the first reply as hex and each poll's values, stores and signals; `Snapshot` and `config.rs` (and `.vscode/settings.json`) get the section and its thresholds.
   Check: `cargo xtask build --all`, `cargo xtask clippy heatmeter`. Commit.
5. **Wrap-up.** Update "Built so far" in `ARCHITECTURE.md`, move the board check to "Open hardware checks", delete this step.

## 8. Reflash the legacy nodes

- temp-stations = `battery` + `ds18b20`, deep sleep. The gateways are in `nodes.toml` already: `eder-gateway` and `pyromat-gateway` (set the real pins of `pyromat-s3` first).
- One node at a time: reflash, then remove its ID from `reserved_node_ids`.
- When all are done: delete the legacy Node-RED flow and `docs/legacy-porting.md`.

**Check:** every node shows up in HA, and `reserved_node_ids` is empty.

## Open hardware checks

Built and committed, but not yet tried on a board. Delete each line once it passes.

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
