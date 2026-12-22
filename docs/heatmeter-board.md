# Heat meter board

A new board for the `heatmeter` node: one small board **inside** the Engelmann SensoStar U, plugged onto its module connector. It reads the meter, runs from external 5 V, and also powers the meter, whose battery then is only the backup. Ordered at JLCPCB and soldered by hand. It reuses parts of the Pyromat board (`pyromat-board.md`).

## Status (2026-12-22)

The schematic is drawn and all parts are placed (see "Placement"). Both wait for the user's review, with J1 changed and moved after the measurements (see "Below the board"). Nothing is routed or ordered yet.

- **Where to work:** the local EasyEDA Pro project `Documents\EasyEDA-Pro\projects\Heatmeter Node`. Scripts and pictures (`page1.png`, `page2.png`) in `Documents\EasyEDA-Pro\Heatmeter Node scripts\schematic`: `gen.py` holds the layout and a separate list of all nets, `draw.sh` draws it, `check.sh` checks it. In `pcb` next to it: `layout.py` holds the outline and all positions, `open.sh`, `run.sh` and `shut.sh` open the project, write the placement with checks, and close it. Pictures there: `placement.png`, and `overlay.png` (the board over the user's photo). Backup from before: `Documents\EasyEDA-Pro-backup-2026-12-22`.
- **Fit test before routing:** `Documents\EasyEDA-Pro\Heatmeter Node scripts\fit-test` has the board with its tall parts and the spacer, as STEP (opens in Fusion 360) and STL. `model.py` makes them from `layout.py`.

Steps, each reviewed by the user before the next: questions and parts, schematic, placement, fit test, routing, then Gerber files and the order list.

## Decided

- **One board inside the meter.** Not an adapter plus a main board, and no case of its own.
- **External 5 V,** which also powers the meter. The battery is only the backup, as in [esphome-sensostar](https://github.com/STB3/esphome-sensostar).
- **One 1-Wire bus,** on pins, for 2 DS18B20s.
- **5 V and flashing over one cut USB cable** (details under "Proposed").
- **No extras:** no RS-485, no ADC inputs, no second 1-Wire bus, no RJ11 jacks.

## How esphome-sensostar does it

From its schematics (V2 and V3), photos and [forum thread](https://community.home-assistant.io/t/engelmann-sensostar-heat-meter-integration-with-esphome/923774):

- It's a fork of [brambo123's project](https://github.com/brambo123/esphome-sensostar), which publishes the Gerber files and part list of its own board. Our outline and meter socket come from there.
- The meter's own battery is **unplugged** from the meter. A battery goes on their board instead (3 V lithium, CR123A or CR17345), and lies in the original battery's place.
- A double Schottky diode (BAT54C) feeds the meter's VCC pin from the board's 3.3 V or from the battery, whichever is higher. The battery never supplies the ESP32, and the 3.3 V doesn't charge the battery.
- Its author measured 1.1 µA from the battery with 5 V connected, and 2.7 µA without.
- The meter may stop working for good after a longer time without any power. At most 1 minute without power while changing over.
- One plastic rib in the meter's case has to be shortened. The 5 V cable leaves through one of the case's cable openings.

**Never feed the VCC pin while the battery is still plugged into the meter.** The pin is connected to that battery, and a lithium cell that isn't rechargeable can leak or burst when charged.

## Proposed

Drawn this way in the schematic.

- **Meter supply:** BAT54C as above, about 3.1 V at the meter.
- **A buffer between meter and ESP32** (74LVC2G34, one chip for both directions). Without 5 V, the meter's TX could otherwise feed the dead ESP32 through its pin and drain the backup battery. This type blocks current when it has no supply. Plus 1 kΩ in series on each line.
- **Backup battery voltage** to IO0 through 2 × 1 MΩ and 100 nF, read by the existing `battery` source (`divider = 2.0`).
  - Kept although it's an extra: the meter can't notice an empty backup battery while the board powers it, and then the next power cut could kill it.
  - It draws about 1.5 µA, 13 mAh a year. Warn below about 2.7 V: esphome-sensostar's author quotes 2.5–2.7 V as the end for this battery type.
- **5 V and flashing over one cable:** a USB cable with its device end cut off, and its 4 wires soldered to a ready-made 4-pin JST SH cable (the Qwiic type), which plugs into J1.
  - Normally it sits in a phone charger. Plugged into a laptop, it flashes the node and shows its log, without opening the meter. The backup battery runs the meter meanwhile.
  - A USB-C socket would need its plug and cable bend inside the meter.
  - The battery gets a 2-pin plug, so the two can't be swapped.
- **1-Wire pins:** 2 × 3 holes, 2.54 mm (3.3 V, data, GND, twice in parallel), so each sensor gets its own row. Solder the wires straight in, or fit angled pins: upright pins with plugs on them are too tall for the lid. 2.2 kΩ pull-up, 100 Ω and an SD05 ESD diode, as on the Pyromat board. Always powered, from the main 3.3 V.
- **Antenna:** IPEX socket for the 868 MHz antenna, inside the plastic case, away from the meter's circuit board. If reception is bad, its cable can go out through a cable opening.
- **From the Pyromat board:** ESP32-C6-WROOM-1U, SX1276 module, one RT9080, USB protection, status LED, BOOT button, 4 layers, 0805 parts.
- **Left out too:** LM66200 (one supply only), second RT9080, RESET button (unplug the 5 V instead). The debug pins J3 shrink to three test pads: GND, TX, RX.

### Pins

| ESP32-C6 pin | Use |
|---|---|
| IO0 | backup battery voltage (ADC) |
| IO3 | 1-Wire (right next to J5) |
| IO4, IO5 | meter RX, TX |
| IO8 | 10 kΩ pull-up, otherwise unused |
| IO9 | BOOT button |
| IO12, IO13 | USB D−, D+ |
| IO15 | LED |
| IO16, IO17 | test pads TX, RX |
| IO18, 19, 20, 21, 22, 23 | LoRa MISO, MOSI, SCK, CS, RST, DIO0 |

### Meter connector

Numbered as in `plan.md` (step 7b) and esphome-sensostar's photo. **Its schematics swap the two rows** (1↔2, 3↔4 and so on): check the footprint against the real meter before ordering.

| Meter pin | Connect to |
|---|---|
| 2, 12 | GND |
| 3 | meter supply, from the BAT54C |
| 5 (meter RX) | IO5, through the buffer and 1 kΩ |
| 6 (meter TX) | IO4, through 1 kΩ and the buffer |
| 10 | 56 kΩ to GND: tells the meter that a module is there |

The socket is soldered on top, and the meter's pins come through holes in the board from below.

## Schematic (2026-12-22)

47 parts on two pages, "Power and meter" and "Node". The editor's netlist matches the separate list of all 32 nets. Its rule check gives one warning, about the library's IPEX socket, as on the other boards.

- **Designators:** U1 USB protection, U2 RT9080, U3 ESP32, U4 radio, U5 buffer. J1 USB cable, J2 antenna, J3 battery, J4 meter, J5 sensors. D2 is the BAT54C.
- **R8 (100 kΩ)** keeps the line to the meter idle while the ESP32 boots.
- **R7 (100 kΩ), not fitted:** a pull-up for the meter's TX. Not needed: with a module resistor on pin 10, TX idles at 3.17 V by itself (measured).
- **J1 (JST SH):** 1 black GND, 2 red 5 V, 3 white D−, 4 green D+, the usual USB colours. Not every cable keeps to them: check with a multimeter before soldering. On a Qwiic cable, the same pins are black, red, blue, yellow. Never plug a Qwiic sensor into J1: it carries 5 V.
- **J3:** takes the meter's original battery plug, a JST PH (2 mm). Pin 2 is plus, as printed on brambo123's board for the same battery. Check with a multimeter before the first use; the wrong way round, D2 blocks and nothing breaks.
- **J4:** the 5 mm high socket from brambo123's part list.

### New parts

At LCSC, stock checked on 2026-12-22. Still to choose: a JST SH cable with 4 wires for J1 (the user may have some), and the extension for the battery cable.

| Part | LCSC | Package | Stock | Pack | Price |
|---|---|---|---|---|---|
| Buffer SN74LVC2G34DBVR (TI) | C347589 | SOT-23-6 | 390 | 5 | $0.17 |
| Double diode BAT54C (JSCJ) | C2135 | SOT-23 | 86,580 | 20 | $0.02 |
| Meter socket HC-PM254-5.0H-2x6PS | C42163134 | SMD | 8,835 | 19 | $0.19 |
| USB cable connector JST SM04B-SRSS-TB, side entry | C160404 | SMD, 1 mm pitch | 48,375 | 5 | $0.23 |
| 56 kΩ | C17756 | 0805 | 168,500 | 100 | under $0.01 |
| Battery connector JST S2B-PH-K-S, side entry | C173752 | through hole | 110,560 | 20 | $0.04 |

## Placement (2026-12-22)

The board is 27 × 56 mm, with a stepped outline. Positions are in mm from the bottom left corner, seen from above as it sits in the meter.

- **Outline:** from brambo123's published board, with its cut-out lower right corner filled: it only made room for an ESP32 antenna, and ours is plugged in. The edge there stays 2 mm further in than above, because of a pillar that reaches in 2.4 mm from the case wall (the small one at the top right: 1 mm). The case ribs in that corner stay low (user, 2026-12-22). Laid over the user's photo, it clears the display, the case walls and the button's pusher (`overlay.png`). The photo's scale is exact only at the height of the meter's circuit board.
- **Top:** everything except the parts below. J1 (USB cable, pointing down) and J5 (sensors) sit side by side at the bottom edge, near the cable openings. J3 (battery) points left.
- **Bottom:** the radio U4 under the ESP32, its antenna socket J2, C11, C12 and C13. Plug in the antenna before mounting the board.
- **ESP32's ground pad:** it can't be soldered from below, because the radio is there. Espressif allows leaving it unsoldered; GND also goes through its pins.
- **J4's footprint is changed** inside `PCB1` (`fix_footprints.py`): shorter pads, further out, so that the 1.02 mm holes for the meter's pins fit. Also 1.5 mm test points. After importing the schematic again, check that both are still there.
- **Checked:** the editor's netlist still matches (32 nets), and its design check reports only the missing traces.

## Measured (2026-12-22)

Heights above the meter's circuit board:

- Tips of the 12 pins: 11.5 mm. They stand in a plastic bar about 2.5 mm high.
- Lowest point of the closed lid: about 15.5 mm.
- Battery: CR17450E-R, 3 V, with a JST PH plug. It lies left of the display, and its cable is too short to reach J3 (about 7 cm away): it needs an extension.

The board sits on a spacer, 3.5 mm high, pushed onto the meter's pins: the 2.5 mm plastic bar of a 2 × 6 pin header with its pins pulled out, plus 1 mm. Or print it: `spacer.stl` in the fit test.

A normal socket under the board doesn't work: only 2.9 mm would be left between board and lid.

## Below the board (measured 2026-12-22)

Heights above the meter's circuit board, taken with a depth caliper:

- **Two case ribs:** 3.3 mm. Fine, 1.7 mm below the board.
- **Peg with the clear tip:** 2.5 mm, right below the radio. So the spacer is 3.5 mm instead of 2.5 mm: the board sits 6 mm above the meter's circuit board, and the peg ends 3.5 mm below it. The user's radio modules are 2 mm high (measured), so 1.5 mm stay free. The datasheet says 4 to 4.2 mm: measure any newly bought module, up to about 3 mm fits.
- **Push button:** 3.5 mm. A pusher, 5.8 mm thick, reaches from the lid down to it. It passes about 4.4 mm left of the board (position from the photo).

**Board thickness: 1.2 mm.** The meter's pins then reach 4.3 mm into J4, whose contacts are narrowest at about 3.3 mm (read from the datasheet's drawing). A 1.6 mm board would leave only 3.9 mm. About 8.3 mm stay free up to the lid. Set the thickness when ordering: the editor still has 1.6 mm.

Voltages on the meter connector: pin 3 against pin 2 is 3.1 V. Pin 6 (TX) against pin 2 is 0 V without a module, and 3.17 V with 61 kΩ between pins 10 and 2: the meter switches TX on once it detects a module.

## Firmware

- An entry in `boards.toml`, and the `heatmeter` node switched to it, with the `battery` source added.
- Step 7c in `plan.md` (polling less often without flow) only saves the meter's battery. With this board, it's no longer needed.
- New values still come every 2 minutes. Getting them every 10 s needs a 15 kΩ resistor on the meter's second connector: left out, since LoRa packets don't go out that often.
