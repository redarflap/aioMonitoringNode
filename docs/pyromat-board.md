# Pyromat board

A new board for the Pyromat gateway, ordered at JLCPCB and soldered by hand. General part choices and the fixes from v1.0 are in `next-board.md`.

## Status (2026-12-20)

The schematic is approved. Next: placement (step 2), and the user gave the go for it. Nothing is placed, routed or ordered yet.

- **Tool:** EasyEDA Pro 4.1.128 with its command line client (`easyeda-pro`, guide: https://prodocs.easyeda.com/docs/cli-for-ai.md). Drawing a schematic, the rule check and the netlist export work. Placement, autorouting and Gerber export are untested.
- **Where to work:** the local project `Documents\EasyEDA-Pro\projects\Pyromat Node`, with the editor in half-offline mode. Never in `SensorNodeC6`. Backup from before the first write: `Documents\EasyEDA-Pro-backup-2026-12-20`.
- **What to reuse:** only `SensorNodeC6` was ever built. USB flashing works, LoRa probably too; 1-Wire is untested. The buck converter of the old Eder and Pyromat designs was never built.

Steps, each reviewed by the user before the next:

1. Schematic: done. The editor's netlist matches a separately written list of all 39 nets. Its rule check gives one warning, about the library's IPEX socket, which v1.0 already used.
2. Placement and board outline (see "Placement notes"), then the 3D-printed case.
3. Routing, design check, Gerber files and order list. The user checks the JLCPCB preview, uploads and pays.
4. Order the minimum quantity, and fully test one board before soldering the rest. Test the buck converter first, without the ESP32.
5. Firmware: a `boards.toml` entry with the pins below, and `pyromat-gateway` switched to it. So far, the `pyromat` source has only been built for the S3.

## Schematic

Two pages: "Power and CAN" and "Node".

| ESP32-C6 pin | Use |
|---|---|
| IO1 | sensor supply: low = off |
| IO6 | 1-Wire |
| IO8 | 10 kΩ pull-up, otherwise unused |
| IO9 | BOOT button |
| IO10, IO11 | CAN TX, CAN RX |
| IO12, IO13 | USB D−, D+ |
| IO15 | LED |
| IO16, IO17 | debug pins TX, RX |
| IO18, 19, 20, 21, 22, 23 | LoRa MISO, MOSI, SCK, CS, RST, DIO0 |

Added or changed while drawing:

- **IO8 pull-up:** IO8 must be high for flashing, and the chip has no pull-up there. v1.0 had one only because a 1-Wire bus was on that pin.
- **Sensor supply on by default** (100 kΩ pull-up on its enable pin), so the sensors work before the firmware can switch it.
- **1-Wire pull-up 2.2 kΩ** instead of 4.7 kΩ: left over from v1.0, and better for long cables.
- **118 kΩ made of 100 kΩ + 18 kΩ,** both left over. LCSC has only 200 of the single resistor.
- **100 nF, 100 V:** one at the converter's input, as its datasheet asks. A second one connects the D-Sub's metal shell to GND for interference only.
- **Debug pins:** four holes for 3.3 V, GND, TX and RX. They show the boot log and allow flashing if USB drops out, as on v1.0.
- **Second SD05** on the USB supply, against spikes when plugging in.
- **Test points:** 24 V, converter output, 3.3 V and GND.

## Placement notes

The project has an empty board, `PCB1`, linked to the schematic. Start by importing the schematic into it.

- **Not in the schematic:** mounting holes. Add them on the board.
- **Outline:** still open, and so is which edge each plug goes on (D-Sub, USB-C, RJ11). Propose both to the user.
- **D-Sub footprint:** checked, it's numbered for a socket (pin 1 top right, seen from the front).
- **Converter (U2):** C5 and C4 right at VIN and GND, short SW trace, C6 close by. R3 and R4 next to the FB pin, away from L1.
- **Protection parts next to their plug:** F1, D1 and D2 at the D-Sub, U3, D3 and C8 at the USB-C, D4 at the RJ11.
- **Next to the ESP32:** C12 to C14, and the 22 Ω resistors R7 and R8.
- **Regulators (U5, U8):** capacitors right at the pins, and copper around them for the heat.
- **Radio:** short trace from U7 to J4, 14 mil wide (50 Ω on the JLC04161H-7628 stackup), away from the converter.
- **USB-C pads:** 0.3–0.5 mm longer towards the outside, so they're easier to solder.
- **Diode direction:** the cathode is pad 1 on D1 (SMAJ33A) and pad 2 on D3 and D4 (SD05). Check that the silkscreen shows it.
- **Not fitted:** R1 and J3.

## Decided

- **Job:** read the boiler's CAN bus (listen-only) and send over LoRa. Plus one 1-Wire port for DS18B20s near the boiler.
- **Always on, never a battery.** So no charger, battery connector or voltage divider.
- **Place:** in a 3D-printed case at the back of the boiler, on the existing D-Sub 9 cable. The board size is free.
- **CAN and power:** D-Sub 9 socket on the board edge. A buck converter makes 5 V from the cable's supply; USB works too, and the LM66200 picks one.
- **CAN transceiver:** a 3.3 V type. Footprint for a 120 Ω termination, not fitted: the bus is already terminated. Wire its TX to the ESP32 too, although the node only listens: if no other controller acknowledges the boiler's frames, the node has to, and then that's only a firmware change.
- **Antenna:** inside the case, on the IPEX socket.
- **Debug mode over Wi-Fi** (step 10 in `plan.md`): a small 2.4 GHz antenna on the WROOM-1U's own socket, and a 22 µF capacitor next to the ESP32 for Wi-Fi's current peaks.
- **Case:** no buttons or light guides. BOOT sits under a 3 mm hole in the lid, to press with a pen. The LED sits under a spot where the lid is only about 0.6 mm thick, so it shines through. RESET stays inside: unplugging the cable restarts the node too.
- **Sensor port:** RJ11 jack, with v1.0's pinout so the daisy-chain boards fit, but 3.3 V instead of 5 V, and 100 Ω plus an ESD diode on data.
- **Regulators:** RT9080 for the main 3.3 V, a second one for the switched sensor supply.
- **LED:** WS2812B-2020-V6.
- **Buttons (BOOT and RESET):** Omron B3F-1000, 6 × 6 mm, instead of v1.0's tiny flimsy ones. Its legs go through the board, so it can't tear off.
- **PCB:** 4 layers, 0805 resistors and capacitors, parts on one side.

## Parts

**Left over from v1.0:** ESP32-C6-WROOM-1U, SX1276 module, USB-C, RJ11 jacks, resistors and capacitors, 868 MHz antennas. Plenty of IPEX sockets, but only one LM66200: enough for the first board.

**To order at LCSC** (JLCPCB's parts supplier), stock and smallest pack checked on 2026-12-20. Check again before ordering.

| Part | LCSC | Package | Stock | Pack |
|---|---|---|---|---|
| Buck converter LMR51610XDBVR | C20539658 | SOT-23-6 | 24,587 | 1 |
| Coil 33 µH, 2 A (YSPI0630A-330M) | C497874 | 7.1 × 6.6 mm | 7,060 | 5 |
| Input capacitor 4.7 µF, 100 V | C697607 | 1210 | 37,460 | 5 |
| Capacitor 22 µF, 25 V (converter output, and next to the ESP32) | C6119968 | 1206 | 200,470 | 10 |
| Feedback resistor 22.1 kΩ | C17552 | 0805 | 8,800 | 100 |
| Resettable fuse 0.2 A, 60 V | C47753339 | 1210 | 78,340 | 10 |
| Surge diode SMAJ33A | C86820 | SMA | 17,540 | 10 |
| CAN transceiver TCAN3413DR | C22433320 | SOIC-8 | 2,170 | 1 |
| CAN ESD diode NUP2105LT1G | C14486 | SOT-23 | 204,840 | 10 |
| D-Sub 9 socket, right angle (DS1037-09FNAKT74-0CC) | C75749 | through hole | 6,895 | 1 |
| Power switch LM66200DRLR | C3235556 | SOT-583 | 37,355 | 5 |
| 3.3 V regulator RT9080-33GJ5 (2 per board) | C841192 | TSOT-23-5 | 4,310 | 5 |
| LED WS2812B-2020-V6 | C52917434 | 2 × 2 mm | 929,870 | 5 |
| Button Omron B3F-1000 (2 per board) | C93157 | through hole | 9,815 | 5 |
| 2.4 GHz antenna with IPEX plug (KH-FPC2.4G-1.13IPEX-240), sticks into the case | C4943394 | 46 × 7 mm | 115 | 1 |
| USB ESD protection USBLC6-2SC6 | C7519 | SOT-23-6 | 36,885 | 5 |
| ESD diode SD05 (1-Wire and USB supply) | C502527 | SOD-323 | 701,780 | 20 |
| Capacitor 100 nF, 100 V (2 per board) | C28233 | 0805 | 1,078,490 | 10 |
| 10 kΩ (3 per board) | C17414 | 0805 | 25,641,900 | 100 |
| 100 Ω, 22 Ω (2 per board) | C17408, C17561 | 0805 | over 400,000 each | 100 |

- **Check the leftovers:** per board 3 × 100 kΩ, 1 × 18 kΩ, 1 × 2.2 kΩ, 2 × 5.1 kΩ, 6 × 100 nF, 5 × 1 µF, 3 × 10 µF, 1 × 22 µF (0805).
- **Scarce leftovers:** LCSC has no ESP32-C6-WROOM-1U at all, and only 76 of the SX1276 module (C718834, about $8). Other leftovers are in stock there (RJ11 jack C189737: 860).
- **If the WROOM-1U runs out:** buy it elsewhere, or use the ESP32-C6-WROOM-1-N4 (C6034714, 452 in stock, the N8 is sold out). It has the same pads and is 6 mm longer (built-in antenna), so leave room for it.

## Measured (2026-12-20)

- **D-Sub 9:** the board gets a socket (holes), like the old one.
- **Pinout,** traced on the old board: 2 = CAN-L, 3 = GND, 7 = CAN-H, 9 = +24 V. This is the usual CAN pinout. Leave the other pins open: in the [forum thread](https://www.holzheizer-forum.de/forum/thread/55272-k%C3%B6b-pyromat-eco-4-visualisierung/), two other owners have 24 V on pin 8 and its minus on pin 5.
- **Supply:** 24 V at idle. An old manual allows a wider range. Other owners also run their boards from it; nobody knows its maximum current.
- **CAN-H to CAN-L:** 54 Ω at the boiler with nothing attached, so the bus is already terminated.

## Why these parts

- **Buck converter: LMR51610X,** 4–65 V in, 1 A, visible legs, no external diode. Its datasheet gives 33 µH, 22 µF and 118 kΩ / 22.1 kΩ for 5 V.
- **Input protection:** a fuse, then an SMAJ33A surge diode, which limits spikes to about 53 V. An overvoltage has already destroyed the boiler's own board once. The input capacitor has to take that too, so 100 V instead of the leftover 50 V ones.
- **CAN transceiver: TCAN3413** instead of the SN65HVD230 (VP230), which the user's old design used (confirmed 2026-12-20). Its bus pins survive ±58 V, those of the SN65HVD230 only −4 to 16 V, and the same plug carries 24 V. Pins 5 and 8 differ: VIO to 3.3 V, STB to GND.
- **CAN protection:** a NUP2105L ESD diode on CAN-H and CAN-L.
