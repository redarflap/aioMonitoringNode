# Plan

What to build next, simplest first. `ARCHITECTURE.md` has the target design.

- One step at a time. Before starting a step, expand it here into small sub-steps, each with a check and a commit.
- When a decision changes, update `ARCHITECTURE.md` in the same commit.
- "Decide first" items need the user's answer before any code.
- For now only the firmware gets developed; all hardware tests come at the end. A step is checked with host tests and builds, and anything that needs a board goes straight to "Open hardware checks" instead of becoming a sub-step.

## 6. Deep sleep and the coprocessor

Decided (see "Each node has a power mode" and "Targets" in `ARCHITECTURE.md`):

- **Who does what.** At cold boot the HP core searches the 1-Wire buses, starts the coprocessor and deep-sleeps. The coprocessor polls the DS18B20s and runs the send policy. When a packet is due, it wakes the HP core and halts. The HP core reads the battery, sends, restarts the coprocessor and sleeps again.
- **The HP core restarts the coprocessor on every wake.** esp-hal re-arms the coprocessor's wake-up only through `LpCore::new` / `UlpCore::new`, and both clear the coprocessor's RAM. So the coprocessor keeps all its state in the `lp-shared` block at the top of its RAM: the HP core copies the block out, reloads the program, and writes the block back. After waking the HP core, the coprocessor halts without a timer, so the two never run at the same time and need no locking.
- **One poll is two wakes of the coprocessor:** start the conversion on every bus and halt for 750 ms, then read, decide and halt until the next poll. The legacy ULP busy-waited the 750 ms.
- **Time** since the last packet is the sum of the coprocessor's sleeps. The heartbeat is checked at each poll, so it can come up to `min_interval` late, as in the legacy code.
- **Every wake that isn't the coprocessor's is a cold boot:** power-on, reset, panic and the backup timer (2 × `heartbeat`). They all search the buses again and reload the coprocessor, which also repairs a hung coprocessor.
- **A deep-sleep node needs `ds18b20`,** because the coprocessor is what wakes it. The battery is read only when the node is awake to send, so the xtask rejects battery thresholds on deep-sleep nodes.
- **Test nodes** `dev-c6-sleep` (board `c6-dev`, node_id 102) and `dev-s3-sleep` (board `t3s3`, node_id 103), both `battery` + `ds18b20`, so CI builds the deep-sleep firmware for both chips. `dev-c6` and `dev-s3` stay always-on, and so do their open hardware checks.

1. **`crates/lp-shared`: the block.** `ds18b20::Sensor` learns to save and restore its "answered" flag, so the 85 °C rule survives a restart. `#[repr(C)] Shared<N>` holds the ROM table with bus numbers and answered flags, the latest and the last sent temperatures (`i16::MIN` = none), ms since the last packet, whether one went out, the poll phase, and the node's values the coprocessor needs. HP-side helpers: a fresh block at cold boot, the `ds18b20` section of the latest poll, and "packet sent (or failed), restart". Fixed address and size per chip.
   Check: `cargo test -p lp-shared`, a test that the largest possible block fits. Commit.
2. **`crates/lp-shared`: the coprocessor's step.** `step(shared, buses, config)` runs one wake (start the conversion, or read and decide with `crates/policy`) and returns "sleep n ms" or "wake the HP core". A sleep longer than the chip's timer allows is split.
   Check: host tests with a fake 1-Wire bus: the first poll sends; steady temperatures wait for the heartbeat; a change before and after `min_interval`; a sensor that leaves and comes back (no false 85 °C across restarts); a failed send; a long sleep. Commit.
3. **xtask rules.** Reject on deep-sleep nodes: no `ds18b20`, battery thresholds, 1-Wire pins that aren't LP/RTC-capable (C6: GPIO 0–7, S3: 0–21).
   Check: `cargo test`, `cargo xtask check`. Commit.
4. **`firmware/lp-tempsense`.** The coprocessor program on `esp-lp-hal`: its own linker script that keeps the `lp-shared` block free, a 1-Wire bus on the LP/RTC IO registers with cycle-counted delays, and the chip glue (C6: LP-timer wake and halt via the PAC; S3: the ULP timer), calling `lp_shared::step`. The node's values (intervals, threshold, 1-Wire pins) come in the block, so the program is the same for every node of a chip. The xtask builds it before the HP firmware of a deep-sleep node (`riscv32imac` for C6, `riscv32imc` for S3, added to `rust-toolchain.toml`), and the HP firmware gets an empty `deep-sleep` feature. The two test nodes, then `cargo xtask schemas`.
   Check: `cargo xtask build --all` (the coprocessor program fits), the diff of `schemas.json` shows the two nodes. Commit.
5. **Firmware: the deep-sleep cycle.** Behind `deep-sleep`: `src/sleep.rs` picks cold boot or send from the wake cause; `src/board/` loads and restarts the coprocessor (`load_lp_code!`), hands the 1-Wire pins to LP/RTC IO, arms the backup timer and deep-sleeps. It reuses the boot search, the battery reading and the packet builder. `.vscode/settings.json` gets the new vars.
   Check: `cargo xtask build --all`, `cargo xtask clippy` for both test nodes. Commit.
6. **Wrap-up.** Update "Built so far" in `ARCHITECTURE.md`, add the coprocessor build to CI, move the board check below to "Open hardware checks", delete this step.

**Check (on a board, at the end):** the sleep current is low, and the node sends on change and on heartbeat.

## 7. Reflash the legacy nodes

- temp-stations = `battery` + `ds18b20`, deep sleep. The gateways are in `nodes.toml` already: `eder-gateway` and `pyromat-gateway` (set the real pins of `pyromat-s3` first).
- One node at a time: reflash, then remove its ID from `reserved_node_ids`.
- When all are done: delete the legacy Node-RED flow and `docs/legacy-porting.md`.

**Check:** every node shows up in HA, and `reserved_node_ids` is empty.

## Open hardware checks

Built and committed, but not yet tried on a board. Delete each line once it passes.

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
