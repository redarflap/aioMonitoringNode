# Heat meter board

A new board for the `heatmeter` node: one small board **inside** the Engelmann SensoStar U, plugged onto its module connector. It reads the meter, runs from external 5 V, and also powers the meter, whose battery then is only the backup. Ordered at JLCPCB and soldered by hand. It reuses parts of the Pyromat board (`pyromat-board.md`).

## Status (2026-12-25)

The schematic is drawn, the parts are placed, and the printed fit test passed. The board is routed (see "Routing"). A last check before ordering found no errors in circuit or layout, only mirrored text on the back, which is fixed (see "Last check"). On 2026-12-25 the user approved the routing by asking for the Gerber files, which are exported and checked (see "Gerber files" in `pyromat-board.md`). The order list for all three boards is done (`order-list.md`). Boards and parts were ordered on 2026-12-27 (`order-list.md`). Next: solder and test the first board.

- **Where to work:** the local EasyEDA Pro project `Documents\EasyEDA-Pro\projects\Heatmeter Node`. Scripts and pictures (`page1.png`, `page2.png`) in `Documents\EasyEDA-Pro\Heatmeter Node scripts\schematic`: `gen.py` holds the layout and a separate list of all nets, `draw.sh` draws it, `check.sh` checks it. In `pcb` next to it: `layout.py` holds the outline and all positions, `open.sh`, `run.sh` and `shut.sh` open the project, write the placement with checks, and close it. Pictures there: `placement.png`, and `overlay.png` (the board over the user's photo). Backups: `Documents\EasyEDA-Pro-backup-2026-12-22` (before the first write) and `Documents\EasyEDA-Pro\Heatmeter Node backup before text fix 2026-12-23`.
- **Fit test, passed on 2026-12-23:** the user printed the board and the spacer and put them into the meter. They fit easily, with free space underneath, and the lid closes. Files: `Documents\EasyEDA-Pro\Heatmeter Node scripts\fit-test` have the board with its tall parts and the spacer, as STEP (opens in Fusion 360) and STL. `model.py` makes them from `layout.py`.

Steps, each reviewed by the user before the next: questions and parts, schematic, placement, fit test, routing, then Gerber files and the order list.

## Decided

- **One board inside the meter.** Not an adapter plus a main board, and no case of its own.
- **The battery stays in the meter at first** (user, 2026-12-23). R16, a 0 Ω resistor in the supply line to the meter, is then **not fitted**: the meter runs from its own battery, and the board shares only GND, the two data lines and the 56 kΩ on pin 10 with it.
- **Later, if wanted: external 5 V also powers the meter,** with the battery on the board as backup, as in [esphome-sensostar](https://github.com/STB3/esphome-sensostar). See "Moving the battery".
- **One 1-Wire bus,** on one plug, for 2 DS18B20s.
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

## Moving the battery

Only if it becomes necessary. **Never fit R16 while the battery is still plugged into the meter:** the board would charge it.

1. Unplug the 5 V and take the board out. The meter keeps running from its battery.
2. Solder 0 Ω (0805) onto R16. Don't plug the board in yet.
3. Have the battery's extension cable ready, so that the meter is without power for less than a minute.
4. Unplug the battery from the meter. Then plug it into J3, plug the board onto the meter, and connect the 5 V.
5. Add the `battery` source to the node.

## Proposed

Drawn this way in the schematic.

- **Meter supply:** BAT54C as above, about 3.1 V at the meter, once R16 is fitted.
- **A buffer between meter and ESP32** (74LVC2G34, one chip for both directions). Without 5 V, the meter's TX could otherwise feed the dead ESP32 through its pin and drain the backup battery. This type blocks current when it has no supply. Plus 1 kΩ in series on each line.
- **Backup battery voltage** to IO0 through 2 × 1 MΩ and 100 nF, read by the existing `battery` source (`divider = 2.0`).
  - Kept although it's an extra: the meter can't notice an empty backup battery while the board powers it, and then the next power cut could kill it.
  - It draws about 1.5 µA, 13 mAh a year. Warn below about 2.7 V: esphome-sensostar's author quotes 2.5–2.7 V as the end for this battery type.
- **5 V and flashing over one cable:** a USB cable with its device end cut off, and its 4 wires soldered to a ready-made 4-pin JST SH cable (the Qwiic type), which plugs into J1.
  - Normally it sits in a phone charger. Plugged into a laptop, it flashes the node and shows its log, without opening the meter. The backup battery runs the meter meanwhile.
  - A USB-C socket would need its plug and cable bend inside the meter.
  - The battery gets a 2-pin plug, so the two can't be swapped.
- **1-Wire plug J5:** 3-pin JST SH, the same type as J1 (1 = 3.3 V, 2 = data, 3 = GND). Both sensors are joined in its cable. 2.2 kΩ pull-up, 100 Ω and an SD05 ESD diode, as on the Pyromat board. Always powered, from the main 3.3 V. It replaced 2 × 3 pins on 2026-12-23: upright pins are too tall for the lid, and there are only about 7 mm between the board's bottom edge and the case wall, too little for plugs on angled pins.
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

Numbered as in `plan.md` (step 7b) and esphome-sensostar's photo. **Its schematics swap the two rows** (1↔2, 3↔4 and so on). Our board follows the photo: 1 bottom right, 2 bottom left. `pcb\J4-pins.png` shows their photo, the user's meter and our J4 side by side, and the voltages measured on pins 3, 6 and 10 fit.

| Meter pin | Connect to |
|---|---|
| 2, 12 | GND |
| 3 | meter supply, from the BAT54C |
| 5 (meter RX) | IO5, through the buffer and 1 kΩ |
| 6 (meter TX) | IO4, through 1 kΩ and the buffer |
| 10 | 56 kΩ to GND: tells the meter that a module is there |

The socket is soldered on top, and the meter's pins come through holes in the board from below.

## Schematic (2026-12-22)

48 parts on two pages, "Power and meter" and "Node". The editor's netlist matches the separate list of all 33 nets. Its rule check gives one warning, about the library's IPEX socket, as on the other boards.

- **Designators:** U1 USB protection, U2 RT9080, U3 ESP32, U4 radio, U5 buffer. J1 USB cable, J2 antenna, J3 battery, J4 meter, J5 sensors. D2 is the BAT54C.
- **R8 (100 kΩ)** keeps the line to the meter idle while the ESP32 boots.
- **R16 (0 Ω), not fitted at first:** see "Moving the battery". Also printed on the bottom of the board.
- **R7 (100 kΩ), not fitted:** a pull-up for the meter's TX. Not needed: with a module resistor on pin 10, TX idles at 3.17 V by itself (measured).
- **J1 (JST SH):** 1 black GND, 2 red 5 V, 3 white D−, 4 green D+, the usual USB colours. Not every cable keeps to them: check with a multimeter before soldering. On a Qwiic cable, the same pins are black, red, blue, yellow. Never plug a Qwiic sensor into J1: it carries 5 V.
- **J3:** takes the meter's original battery plug, a JST PH (2 mm). Pin 2 is plus, as printed on brambo123's board for the same battery. That board uses the same plug type, and the user confirmed the 2 mm (2026-12-23). Check with a multimeter before the first use; the wrong way round, D2 blocks and nothing breaks.
- **J4:** the 5 mm high socket from brambo123's part list.

### New parts

At LCSC, stock checked on 2026-12-23. Still to choose: JST SH cables with 4 wires for J1 and 3 wires for J5 (the user may have some), and the extension for the battery cable.

| Part | LCSC | Package | Stock | Pack | Price |
|---|---|---|---|---|---|
| Buffer SN74LVC2G34DBVR (TI) | C347589 | SOT-23-6 | 330 | 5 | $0.17 |
| Double diode BAT54C (JSCJ) | C2135 | SOT-23 | 86,260 | 20 | $0.02 |
| Meter socket HC-PM254-5.0H-2x6PS | C42163134 | SMD | 8,702 | 19 | $0.19 |
| USB cable connector JST SM04B-SRSS-TB, side entry | C160404 | SMD, 1 mm pitch | 48,535 | 5 | $0.23 |
| Sensor connector JST SM03B-SRSS-TB, side entry | C160403 | SMD, 1 mm pitch | 28,695 | 5 | $0.19 |
| 0 Ω for R16 | C17477 | 0805 | 2,508,100 | 100 | under $0.01 |
| 56 kΩ | C17756 | 0805 | 162,400 | 100 | under $0.01 |
| Battery connector JST S2B-PH-K-S, side entry | C173752 | through hole | 107,920 | 20 | $0.04 |

## Placement (2026-12-22)

The board is 27 × 56 mm, with a stepped outline. Positions are in mm from the bottom left corner, seen from above as it sits in the meter.

- **Outline:** from brambo123's published board, with its cut-out lower right corner filled: it only made room for an ESP32 antenna, and ours is plugged in. The edge there stays 2 mm further in than above, because of a pillar that reaches in 2.4 mm from the case wall (the small one at the top right: 1 mm). The case ribs in that corner stay low (user, 2026-12-22). Laid over the user's photo, it clears the display, the case walls and the button's pusher (`overlay.png`). The photo's scale is exact only at the height of the meter's circuit board.
- **Top:** everything except the parts below. J1 (USB cable, pointing down) and J5 (sensors) sit side by side at the bottom edge, near the cable openings. J3 (battery) points left.
- **Bottom:** the radio U4 under the ESP32, its antenna socket J2, C11, C12 and C13. Plug in the antenna before mounting the board.
- **ESP32's ground pad:** it can't be soldered from below, because the radio is there. Espressif allows leaving it unsoldered; GND also goes through its pins.
- **J4's footprint is changed** inside `PCB1` (`fix_footprints.py`): shorter pads, further out, so that the 1.02 mm holes for the meter's pins fit. Also 1.5 mm test points. After importing the schematic again, check that both are still there.
- **Checked:** the editor's netlist still matches (32 nets), and its design check reports only the missing traces.

## Routing (2026-12-23)

Made by an own small router, `pcb\router.mjs`, because the editor's autorouter doesn't see pin holes. `manual.py` then checks every gap, hole and connection separately, and adds GND vias. The editor's design check finds 0 errors, and all 33 nets match the schematic.

- **To repeat it:** `plan_routes.sh` computes, checks and draws the routes without the editor. `open.sh`, `reroute.sh` and `shut.sh` write them into the project. After that, open the project again before trusting the design check: right after writing, it reports connections as missing that aren't.
- **Layers:** traces on top, inner 2 and bottom. Inner 1 is a solid GND plane without traces. The other three are filled with GND too.
- **Widths:** 5 V 0.6 mm, main 3.3 V 0.5 mm, meter supply 0.4 mm, battery 0.3 mm, signals 0.2 mm, narrower only at small pins. At least 0.19 mm between copper of different nets.
- **Antenna trace:** 12 mm on the bottom, 0.36 mm wide (50 Ω on the 7628 stackup), with no other trace below it on inner 2.
- **Under the modules:** on the bottom, only stubs at the radio's pads. Under the ESP32, a few short links.
- **Changed while routing:** J2 turned by 180°, which shortens the antenna trace. D3 and R15 swapped, so the 1-Wire line goes plug, diode, 100 Ω. C1 and D1 moved up by 0.3 mm. Neither affects the fit.
- **Vias:** 184 at 0.3 / 0.6 mm, plus the 9 at the ESP32's ground pad. No other via sits in a pad.
- **Labels:** R2 and R15 have theirs between their own pads, so the part covers it once soldered. The radio, J2 and C11 to C13 on the bottom have none, nor do U3 and J1. The pins of J1 and J5 are listed on the bottom.
- **Pictures** in `pcb`: `routing-top.png`, `routing-inner1.png`, `routing-inner2.png` and `routing-bottom.png`.
- **For the order:** 1.2 mm thick, 4 layers with the 7628 stackup, vias "plugged" (nothing has to flow through them here).

## Last check (2026-12-23)

Everything once more before ordering, on the finished board file and on exported Gerber files, as for the Pyromat board. No errors in circuit or layout.

- **Fixed: the text on the back** (board name, pins of J1 and J5, the warning about R16) would have been printed mirrored. Nothing else on the board changed.
- **Meter socket J4:** its drawing confirms that it's open at the bottom, so the meter's pins can come in from below.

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

- Done (2026-12-27): the entry `heatmeter-c6` in `boards.toml`, and the `heatmeter` node switched to it. Not tried on a board yet.
- Add `sources.battery = {}` to the node only once the battery sits on J3. Before that, J3 is empty and the reading means nothing.
- Step 7c in `plan.md` (polling less often without flow) only saves the meter's battery. It stays useful while the battery is in the meter, and is no longer needed once the board powers the meter.
- New values still come every 2 minutes. Getting them every 10 s needs a 15 kΩ resistor on the meter's second connector: left out, since LoRa packets don't go out that often.
