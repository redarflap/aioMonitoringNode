# Plan

What to build next, simplest first. `ARCHITECTURE.md` has the target design.

- One step at a time. Before starting a step, expand it here into small sub-steps, each with a check and a commit.
- When a decision changes, update `ARCHITECTURE.md` in the same commit.
- "Decide first" items need the user's answer before any code.
- A check that needs a board can wait: the step gets committed anyway, and the check moves to "Open hardware checks" at the end.

## 4. `ds18b20` (always-on)

Decided: `sensor_id` is the serial number folded to 16 bits (see kind 1 in `ARCHITECTURE.md`).

How it works:

- **At cold boot,** the node searches each bus once and remembers the DS18B20s it finds (family code 0x28, at most `max_per_bus`). After that it never searches again, to save energy. A newly added sensor shows up after a reset, like in the legacy code.
- **Every `min_interval`,** it polls: Skip-ROM + Convert-T on every bus, wait 750 ms, then Match-ROM + read all 9 scratchpad bytes of each known sensor. A sensor that doesn't answer is left out of the packet and comes back once it answers again.
- **Polling isn't sending.** The send policy from step 2 decides, exactly like the legacy temp stations: a packet only when a temperature moved by more than its threshold (at most once per `min_interval`), otherwise every `heartbeat`. Legacy `POLL_RATE` → `min_interval`, `MINIMUM_REPORT_PERIOD` → `heartbeat`, `MIN_CHANGE` − 1 → `temp` threshold.
- **1-Wire and DS18B20 stay apart.** `crates/onewire` knows only the bus; `crates/ds18b20` builds on it. `boards.toml` lists 1-Wire buses, so a later 1-Wire device just gets its own crate next to `ds18b20`.
- 1-Wire is bit-banged on an open-drain GPIO, each time slot inside a critical section. That's the same approach the LP core will need in step 6.

1. **`crates/onewire`, the basics** (nothing DS18B20-specific). A `Bus` trait (`reset() -> presence`, `write_bit`, `read_bit`) with byte helpers on top, `crc8`, a `Rom` type (family code, serial, CRC check), Skip-ROM and Match-ROM.
   Check: host tests with datasheet CRC vectors and real ROM codes. Commit.
2. **ROM search** (Maxim AN187) in `crates/onewire`. It returns one ROM per call, so the caller can filter by family and stop when it has enough.
   Check: host tests against a fake bus with 0, 1 and several devices, including ROMs that differ only in the last bit. Commit.
3. **`crates/ds18b20`** on top of `onewire`, added to the workspace and to CI's RISC-V build. Convert-T, reading the scratchpad, `sensor_id(&Rom)`. A reading counts only if the CRC is OK, the scratchpad isn't all `00` or all `FF` (all `00` passes the CRC), and it's within −55..125 °C. A sensor that missed the last poll and now reads exactly 85.0 °C is skipped once: that's the power-on value of a sensor that was just plugged back in.
   Check: host tests against a fake bus. Commit.
4. **Kind 1 in `crates/proto`.** A `Ds18b20` section: entries sorted by `sensor_id`, duplicates dropped. The schema describes the repeated group (key `sensor_id`, field `temp`: `i16`, divisor 16, °C, default threshold 7 = legacy `MIN_CHANGE` 8 − 1). `changed` also counts a sensor appearing or disappearing.
   Check: golden bytes, a multi-section test with battery, policy tests. Commit.
5. **`schemas.json` and xtask config.** The repeated group goes into `schemas.json`; `ds18b20` gets its arms in `Source::kind` and `Source::fields`; `temp` threshold overrides work.
   Check: `cargo xtask schemas`; the diff of `schemas.json` shows only kind 1. Commit.
6. **Decoder.** It decodes the repeated group into `{"ds18b20": {"3fa2": 21.5, ...}}`. Discovery gets one sensor per `sensor_id` (`ds18b20 3fa2`, `unique_id` `aio_<node_id>_ds18b20_3fa2`), and is republished when a new `sensor_id` shows up. A sensor missing from a packet shows as unknown in HA.
   Check: `node --test decoder/decode.test.js`. Commit.
7. **Pins and parameters in the xtask.** A list of 1-Wire buses per board in `boards.toml` (`onewire = [pin, ...]`; placeholders are fine), checked by the pin rules and `sources_have_pins`. `sources.ds18b20 = { max_per_bus = N }` in `nodes.toml`. Reject a worst-case packet over 255 bytes (buses × `max_per_bus`), and more than one repeated-group source per node. Print the worst-case airtime and the duty cycle at `min_interval`; warn above 1 %.
   Check: `cargo xtask check` passes, and fails with a test config that is too big. Commit.
8. **Firmware.** `src/board/` turns each 1-Wire pin into an open-drain `onewire::Bus`; it knows nothing about DS18B20. The `ds18b20` task searches at boot and logs each ROM with its `sensor_id`, so you can tell which HA sensor is which physical one. Then it polls as described above, writes the snapshot after every poll and signals the report task. Add `ds18b20` to dev-c6 in `nodes.toml`.
   Check: `cargo xtask build --all`. Commit.
9. **Board check and wrap-up.** On dev-c6 with 2–3 sensors and a 4.7 kΩ pull-up per bus:
   - The sensors appear in HA.
   - With steady temperatures, packets come only every `heartbeat`.
   - Warming a sensor by hand sends a packet within `min_interval`.
   - Unplugging a sensor removes it from the next packet; plugging it back in brings it back, without a false 85 °C.

   Then update "Built so far" in `ARCHITECTURE.md` and delete this step. If no board is at hand, move the check to "Open hardware checks".

## 5. `eder` and `pyromat`

- **Decide first:** the field types of kinds 2 and 3.
- `crates/eder` and `crates/pyromat`, with host tests from the facts in `docs/legacy-porting.md`.
- Firmware sources over UART and TWAI. xtask: reject a listening source on a deep-sleep node.

**Check:** the values match the legacy flow side by side. Then delete their sections in `docs/legacy-porting.md`.

## 6. Deep sleep and the coprocessor

- HP core: wake, sample, policy, send, sleep; backup timer of 2 × `heartbeat`.
- `crates/lp-shared` layout (the ROM table from the boot search, the last sent values); `firmware/lp-tempsense` (S3 ULP via esp-hal, C6 LP core with its own LP-timer wake and halt).
- xtask: build `lp-tempsense` first; reject 1-Wire pins that aren't LP/RTC-capable on deep-sleep nodes.

**Check:** the sleep current is low, and the node sends on change and on heartbeat.

## 7. Reflash the legacy nodes

- temp-stations = `battery` + `ds18b20`, deep sleep; eder gateway = `eder`; pyromat gateway = `pyromat`.
- One node at a time: reflash, then remove its ID from `reserved_node_ids`.
- When all are done: delete the legacy Node-RED flow and `docs/legacy-porting.md`.

**Check:** every node shows up in HA, and `reserved_node_ids` is empty.

## Open hardware checks

Built and committed, but not yet tried on a board. Delete each line once it passes.

### `battery` on dev-c6 (step 1)

First set the real battery pin and divider of `c6-dev` in `boards.toml`, then `cargo xtask run dev-c6`.

- The logged pin mV matches a multimeter at the ADC pin.
- The logged battery mV is within about 50 mV of a multimeter at the battery. If it's further off, fix `divider` in `boards.toml`.
- The gateway shows `64 04 xx` from dev-c6 every `heartbeat`, and `xx` × 20 mV matches the multimeter.
