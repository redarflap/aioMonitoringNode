# Plan

What to build next, simplest first. `ARCHITECTURE.md` has the target design.

- One step at a time. Before starting a step, expand it here into small sub-steps, each with a check and a commit.
- When a decision changes, update `ARCHITECTURE.md` in the same commit.
- "Decide first" items need the user's answer before any code.
- For now only the firmware gets developed; all hardware tests come at the end. A step is checked with host tests and builds, and anything that needs a board goes straight to "Open hardware checks" instead of becoming a sub-step.

## 5. `eder` and `pyromat`

Decided: the field types of kinds 2 and 3 (see "Kinds" in `ARCHITECTURE.md`).

- The 5 Eder flags share one byte. The schema learns bit fields, so the decoder turns each flag into an on/off `binary_sensor`, like the legacy ones.
- The pyromat air flaps stay `u16` for now. The side-by-side check logs raw values; kind 3 can still narrow them before step 7, because nothing has sent it yet.
- `valveBuffer` keeps its name (`valve_buffer`). HA's "Holzkessel Status" (codes 100–401) is the only legacy sensor it could be; the side-by-side check compares them.
- Only the wire types are fixed. Names, divisors, units and thresholds are schema metadata and can change later without a new kind.

How it works:

- **Both sources only listen** and need `power = "always-on"`. Values older than 5 minutes are sent as missing (whole telegram for eder, per field for pyromat), so a cut cable shows up as unknown in HA instead of old values.
- **eder:** UART at 38400 8N1, RX only. A telegram ends after a few ms of silence on the line; exactly 192 bytes is a telegram, anything else is dropped. Each telegram is complete, so the task stores its section right away and wakes the report task.
- **pyromat:** TWAI at 125 kbit/s in listen-only mode, so the node never ACKs and can't disturb the boiler's bus. Each frame updates its fields; once a second the task stores the section and wakes the report task.
- **The send policy decides**, as for every source: a change by more than its threshold (at most every `min_interval`), else every `heartbeat`. No legacy "send every 30 s".
- **Board pins:** `uart = { rx }` and `can = { tx, rx }` in `boards.toml`, buses like `onewire`. New boards `feather-s3` (the eder gateway's, pins known) and `pyromat-s3` (placeholder pins); new nodes `eder-gateway` (node_id 3) and `pyromat-gateway` (node_id 4). They aren't flashed before step 7.

1. **Bit fields in `crates/proto`.** `Field` gets `bits` (key, bit number, HA `device_class`), exported to `schemas.json` and documented in `ARCHITECTURE.md`.
   Check: `cargo test`, `cargo xtask schemas` leaves `schemas.json` unchanged (no kind has bits yet). Commit.
2. **Bit fields in the decoder.** The state gets one `true`/`false`/`null` per bit, discovery one `binary_sensor` per bit.
   Check: `node --test decoder/decode.test.js`. Commit.
3. **Kind 2 in `crates/proto`.** An `Eder` section with all 18 fields, encoded straight from `FIELDS`, so schema and encoder can't drift apart.
   Check: golden bytes, threshold tests, a multi-section test. Commit.
4. **`crates/eder`.** A framer (bytes plus "line went quiet" in, 192-byte telegrams out) and `parse` (big-endian offsets from `ederbuffer.h` → `proto::Eder`, flags with `1 << bit`, out-of-range percentages → missing).
   Check: host tests with a made-up telegram, the legacy 120 + 72 chunks, a lone 72-byte tail and an overlong burst. Commit.
5. **Kind 3 in `crates/proto`.** A `Pyromat` section with 14 fields, like kind 2.
   Check: golden bytes, threshold tests. Commit.
6. **`crates/pyromat`.** A collector: CAN frames (ID strictly between 0x200 and 0x600, 8 data bytes) update the fields from the index table; `snapshot(now)` marks fields older than 5 minutes missing.
   Check: host tests per index, signed values, ignored frames, staleness. Commit.
7. **xtask.** `uart` and `can` pins (pin rules, `sources_have_pins`, `AIO_PIN_*`), a rule that listening sources need `always-on`, the `eder` and `pyromat` arms. The new boards and nodes, then `cargo xtask schemas`.
   Check: `cargo test`, `cargo xtask check` (fails with eder on a deep-sleep node), the diff of `schemas.json` shows kinds 2 and 3 and the two nodes. Commit.
8. **Firmware `eder`.** `src/board/` builds the async UART; the task frames, parses and stores; `Snapshot` and `config.rs` get the section and its thresholds.
   Check: `cargo xtask build eder-gateway`. Commit.
9. **Firmware `pyromat`.** `src/board/` builds the listen-only TWAI; the task collects frames and stores a snapshot every second.
   Check: `cargo xtask build --all`, `cargo xtask clippy` for both gateways. Commit.
10. **Wrap-up.** Update "Built so far" in `ARCHITECTURE.md`, move the side-by-side board check to "Open hardware checks", delete this step.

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
