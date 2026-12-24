# Next board: ideas

Wish list for one compact, general-purpose node board that replaces `SensorNodeC6` v1.0 ("MBUS Sensor Hub"). Only ideas so far, nothing is designed yet.

- M-Bus is dropped: the SensoStar is read over serial.
- To stay compact, only small parts go on the main board. Parts that only some nodes need are optional footprints, and big or rarely used ones go on plug-on adapters.

## Always on the board

- **ESP32-C6-WROOM-1U and the same SX1276 module**, with v1.0's LoRa pins, plus DIO0 (not connected on v1.0, so the firmware polls the radio).
- **3 universal ports**, each with one GPIO, switched 3V3 and GND. `boards.toml` decides what a port does:
  - **1-Wire:** one port per bus. **Eder:** one port (RX only). **Serial, CAN or I²C:** two ports. **RS-485:** three (TX, RX and DE, which switches the transceiver between sending and listening).
  - That covers every node so far. The heat meter node needs all three: serial plus one 1-Wire bus.
  - The 4.7 kΩ pull-up of each port gets a solder jumper: closed for 1-Wire and I²C, open for serial, CAN and ADC.
  - 100 Ω in series on each port. The 1 kΩ for serial goes on the cable or adapter, because it's too much for 1-Wire.
  - One `boards.toml` entry per use, like `feather-s3` and `feather-s3-meter`: the xtask rejects a GPIO used twice.
  - Arranged as one 3 × 3 pin block, it takes single sensor cables as well as a plug-on adapter.
- **Ports on LP pins**, so deep-sleep nodes can poll 1-Wire there. v1.0 has its three buses on IO8, 10 and 11, which the LP core can't reach. The legacy FeatherS3 temp station uses 4 buses; on this board, two of them would have to share one.
- **Switchable 3.3 V rail** for everything external: sensors, pull-ups, ADC and ports.
  - Like the FeatherS3's second LDO, but switched by an LP pin, so the LP core can turn it on for each poll.
  - The pull-ups must be on this rail too. Otherwise the sensors stay powered through the data line.
  - It saves little on DS18B20s (about 1 µA idle each). The real gains are resetting hung sensors and switching off adapters.
  - Made by a second RT9080 (see below): EN on IO1, with 100 kΩ to GND so the rail is off by default. When off, it pulls its output to GND, so the sensors really reset.
  - Needs new firmware: a pin in `boards.toml`, and `lp-tempsense` has to switch it.
- **Main 3.3 V: RT9080-33GJ5** (LCSC C841192), EN tied to VIN. It replaces the NCP167, whose 1 × 1 mm package is barely solderable by hand.
  - TSOT-23-5 with visible legs, 600 mA, 2 µA idle current (NCP167: about 10 µA), VIN up to 5.5 V. 1 µF at the input. The output needs at least 1 µF even after tolerances: fit 10 µF.
- **Status LED: NeoPixel WS2812B-2020-V6** (LCSC C52917434), 2.2 × 2.0 mm, with solder pads on its outer edge.
  - It must be the V6: it runs from 3.3 V and draws under 1 µA when dark. Most others need at least 3.5 V, and many draw 0.5–1 mA all the time.
  - On the main 3.3 V with 100 nF, data on IO15 with 100 kΩ to GND, so it stays quiet in deep sleep. DO stays open.
  - Needs new firmware: there's no LED code yet.
- **USB-C and VIN**, with ESD and surge protection. The 5 V parts only take 5.5 V.
- **Low-power details:** no always-on power LED, a pull-up on LoRa CS (an SX126x would wake if CS floats), and a jumper for measuring the sleep current.

## Fit only if needed

- **2.4 GHz antenna** on the WROOM-1U's socket, for the debug mode over Wi-Fi (step 10 in `plan.md`).
- **Battery:** charger, connector, and a 2 × 1 MΩ divider with 100 nF (`divider = 2.0`).
- **ADC inputs:** one footprint that takes NTC, 4–20 mA, voltage or current clamp, depending on the resistors fitted.
- **I²C connector (Qwiic)** for humidity or pressure sensors, wired to ports 2 and 3 (IO6 and IO7 are the LP core's I²C pins).

## On a plug-on adapter

- **RS-232 (MAX3232) and the 36 V buck converter:** only the Eder needs them. The Pyromat board has holes for an RS-232 adapter (J7, see `pyromat-board.md`). Never connect the MAX3232 to the SensoStar: its levels could damage the meter.
- **CAN transceiver:** only the Pyromat needs it. Use a 3.3 V type (like the SN65HVD230), so RX never sees 5 V. No 120 Ω termination, because the node only listens on an existing bus: ready-made modules often have it fitted, so remove it.
- **RS-485 transceiver,** for Modbus RTU (e.g. the Grundfos MAGNA3 with its CIM 200 module): a 3.3 V type with a failsafe receiver, an SM712 surge diode on A and B, 120 Ω on a solder jumper, and a pull-down on DE so it listens while the ESP32 boots. The Pyromat board has holes for it (J6, see `pyromat-board.md`).
- **RJ11 jacks:** three of them take about 42 mm of board edge. The main board only has the port pins.

## Possible pin plan

| Pins | Use |
|---|---|
| IO0 | battery ADC |
| IO1 | rail switch |
| IO2, IO3, IO4 | ADC or pulse input |
| IO5–7 | universal ports 1–3 |
| IO8 | spare (boot pin: needs a 10 kΩ pull-up, it must be high while flashing) |
| IO9 | BOOT button |
| IO10, IO11 | spare, on solder pads (second serial or CAN; RS-485 needs one more pin for DE) |
| IO12, IO13 | USB |
| IO15 | status LED (NeoPixel data) |
| IO16, IO17 | debug log (the boot log goes out on IO16) |
| IO18, 19, 20, 21, 22 | LoRa MISO, MOSI, SCK, CS, RST, as on v1.0 |
| IO23 | LoRa DIO0 |

The LP core reaches only IO0–7, and the ADC only IO0–6.

## Fix from v1.0

- **1-Wire supply:** 3.3 V instead of 5 V. A crossed RJ11 cable puts the supply on the data line, because the daisy-chain board joins pins 2 and 4, and 5 V can destroy the GPIO. DS18B20s work from 3.0 V.
- **1-Wire protection:** 100 Ω in series and an ESD diode on each data line.
- **RJ11 pinout:** GND–3V3–DATA–GND would survive a crossed cable, but needs a matching daisy-chain board.
- **D501 (USB Schottky):** remove it. U301 (LM66200) already blocks reverse current. Keep D3, which protects against swapped VIN wires.
- **USB:** on the built v1.0 the connection drops when the cable is touched; flashing works. Most likely the connector's solder joints, so make its small pads 0.3–0.5 mm longer towards the outside. Also worth fixing:
  - **R1 (EN pull-up):** 10 kΩ instead of 100 kΩ, Espressif's usual value. With 100 kΩ, noise can reset the chip, and every reset drops USB.
  - **5 V input:** at least 10 µF near the USB connector. v1.0 has 1 µF near the LDO, and 4.7 µF more than 30 mm away.
  - **D+ and D−:** footprints for 22 Ω in series, close to the ESP32 (recommended by Espressif), and ESD protection at the connector.
- **Buttons:** v1.0's are tiny and flimsy, and the 6 × 6 mm Omron B3F looks too big. Use the 5.1 × 5.1 mm XKB TS-1187A (LCSC C318884, a JLCPCB Basic part), as on the Pyromat board.
- **U2 (LDO):** RT9080 instead of NCP167. The pins differ, so it needs a new footprint.
- **ADC connectors:** connect pin 2 to GND. It's unconnected on v1.0.
- **Antenna trace:** 14 mil instead of 6.2 mil for 50 Ω on the JLC04161H-7628 stackup. A small gain, since it's only 9 mm long.

## Don't copy the old battery draft as is

In the EasyEDA project `ESP32-C6`:

- USB can only power the board through R11 (100 kΩ), so it wouldn't run from USB.
- The charger's supply net isn't connected to the USB input.

The LM66200 from v1.0 can replace Q1, D2 and R11: it picks the higher input, so USB when plugged in, otherwise the battery. It needs 1 µF close to each input.

## More ideas

- **Pulse input:** count S0 pulses from water or electricity meters, even in deep sleep. Needs a new source and LP core code.
- **Case first**, then the board outline. v1.0 is 60 × 71 mm; about 50 × 50 mm looks realistic.
- **Mounting holes:** v1.0 seems to have none.
- **Silkscreen:** pin names, and a clear battery polarity, since it varies between suppliers.

## Leave out

- **Relays:** nodes only send, so nothing could switch them.
- **Display:** it costs space and power, and the firmware doesn't use one.
