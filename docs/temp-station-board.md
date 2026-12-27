# Temp-station board

A new battery board for a temp-station node: 3 1-Wire buses with DS18B20s, deep sleep, one 18650 cell. Ordered at JLCPCB and soldered by hand, like the Pyromat board. General part choices and the fixes from v1.0 are in `next-board.md`; this board reuses most of the Pyromat board (`pyromat-board.md`).

## Status (2026-12-25)

The schematic is done, all parts are placed on a 92 × 33 mm board (see "Placement"), and the board is routed (2026-12-21, see "Routing"). On 2026-12-22 a sanity check of parts and schematic found one fault, in the reverse-polarity protection. It's fixed with Q3 and R22, on the board too. A second check, of placement and routing, added C18, C19 and a no-copper area at the cell's minus pin (see "Sanity check"). On 2026-12-23 a last check before ordering found no errors in circuit or layout, only mirrored text on the back, which is fixed (see "Last check"). On 2026-12-25 the user approved the routing by asking for the Gerber files, which are exported and checked (see "Gerber files" in `pyromat-board.md`). The order list for all three boards is done (`order-list.md`). Boards and parts were ordered on 2026-12-27 (`order-list.md`). Next: solder and test the first board.

- **Tool and scripts:** EasyEDA Pro with its command line client, as for the Pyromat board. Scripts and pictures in `Documents\EasyEDA-Pro\Temp Node scripts`: `schematic`, and `pcb` for placement and routing. `pcb\open.sh` opens the project in a hidden window, `run.sh` writes the placement, `reroute.sh` the routing (always after `run.sh`), `shut.sh` closes it.
- **Where to work:** the local project `Documents\EasyEDA-Pro\projects\Temp Node`. Backups: `Documents\EasyEDA-Pro-backup-2026-12-21` (before the first write), `Documents\EasyEDA-Pro\Temp Node backup before placement 2026-12-21` `… before routing 2026-12-21` `Temp Node backup before reverse-cell fix 2026-12-22` `… before input caps 2026-12-22` and `… before text fix 2026-12-23` (project and scripts each).
- **Old drafts:** `TempNodeC6` and `ESP32-C6` have a charger but no battery protection, and USB can't power the board (see `next-board.md`). Don't copy them.
- **LCSC stock and prices:** LCSC's product pages don't show them to a plain download, and EasyEDA's library has none. `https://wmsc.lcsc.com/ftps/wm/product/detail?productCode=<C number>` returns them as JSON (`stockNumber`, `minBuyNumber`, `productPriceList`).

Steps, each reviewed by the user before the next:

1. Open questions and parts: done.
2. Schematic: done.
3. Placement and board outline: done. The 3D-printed case comes after it.
4. Routing, design check and Gerber files: done. Order list: done (`order-list.md`).
5. Order the minimum quantity, and fully test one board before soldering the rest. Test charging and the battery protection first, without the ESP32.
6. Firmware: done (2026-12-27), not tried on a board yet (see "Firmware").

## Decided

- **Job:** 3 1-Wire buses, 2 DS18B20s each for now. All sensors within 1.5 m of the board.
- **Power:** one 18650 Li-ion cell, charged over USB-C. With USB plugged in, the board runs from USB and the cell charges. Unplugged, it runs from the cell. The LM66200 switches by itself, picking the higher of the two.
- **Deep sleep:** the coprocessor (LP core) polls the sensors, the main core wakes only to send. So the 3 buses must be on LP pins (IO0–7).
- **Indoors:** the cell may only charge above 0 °C, and the charger has no temperature sensor.
- **Cell holder under the board:** a through-hole holder on the bottom side, under the electronics (MYOUNG BH-18650-A6AJ012, 77 × 20.7 × 14.9 mm). The board is 92 × 33 mm, with the 3 RJ11 jacks and USB-C along one long edge (see "Placement").
  - Flame-retardant plastic (PA46, UL94 V-0), metal contacts at both ends, and plastic pegs that locate it in holes in the board.
  - Its two contact pins come through to the top and are soldered there: keep those spots free of parts.
  - It covers the bare square under the WROOM's ground pad, so solder the WROOM and test the board first, and the holder last.
  - The other through-hole parts (RJ11 jacks, J3, J6, J7) go outside the holder's area. Their leads would stick out underneath, and the holder wouldn't sit flat.
- **Battery protection:** a DW01A and a dual MOSFET (FS8205A) in the cell's minus line, as on every TP4056 module. So a plain cell without its own protection is fine, and the better choice: the holder is made for 65 mm cells (69 ± 0.5 mm in its drawing), and protected ones are often 68–70 mm long. It cuts the cell off at 2.5 V (2.4–2.6 V) and on a short, and draws about 3 µA (at most 6 µA). 2.5 V is only the last resort: the firmware should warn long before.
- **Reverse polarity:** a P-MOSFET (AO3401A, Q1) in the cell's plus line, and a second one (Q3) that keeps it off while USB is plugged in. A cell put in the wrong way round then switches nothing on, instead of destroying the chips.
- **Charger: MCP73831,** SOT-23-5. 2.7 kΩ on PROG sets 370 mA, so a 3000 mAh cell charges in about 9 hours. With USB unplugged it draws 0.15 µA (typical) from the cell.
  - At the start of a charge it turns up to about 0.6 W into heat, and slows down by itself if it gets too hot. Place it away from the cell, outside the holder's area.
- **Charge LED:** a green LED from USB's 5 V through 1 kΩ into the charger's status pin. It's on while charging, off when the cell is full, and never draws from the cell.
- **Battery measurement:** 2 × 1 MΩ divider with 100 nF to IO0 (`divider = 2.0`). It draws about 2 µA, under 1 % of the cell per year: not worth switching off.
- **Sensor supply off by default:** the second RT9080's EN on IO1, with 100 kΩ to GND. The coprocessor switches it on for each poll and off afterwards.
  - The 1-Wire pull-ups (2.2 kΩ, left over, as on the Pyromat board) go to this supply too, so nothing powers the sensors through the data line.
  - It saves about 0.75 µA per sensor (4.5 µA for 6), about a third of the board's idle current, and resets a hung sensor.
  - A pull-up on EN would waste 33 µA whenever the supply is off, so it's a pull-down here. Unlike on the Pyromat board, the sensors then only work once the firmware switches the supply.
- **Sensor plugs:** one RJ11 jack per bus (3 jacks, about 42 mm of board edge), with v1.0's pinout but 3.3 V, as on the Pyromat board. Each bus gets a `DS18B20 Daisy-Chain` board for its 2 sensors, and the sensors get RJ11 plugs.
  - The daisy-chain board was designed but never built: check it before ordering it with this board (3 needed).
  - A crossed RJ11 cable puts 3.3 V on the data line (see `next-board.md`). At 3.3 V the pin then sees no more than its own supply, unlike v1.0's 5 V, and the 100 Ω limits the current when it pulls low.
- **J6 and J7:** holes for a later RS-485 or RS-232 adapter, not fitted, with the same pin order as on the Pyromat board. They keep the board flexible (user's choice). Two changes for the battery:
  - Their 3.3 V comes from the switched sensor supply, so an adapter draws nothing from the cell while it's off. A MAX3232 alone takes up to 1 mA, over 60 times the board's idle current.
  - When that supply is off, the firmware must not drive TX or DE high: the pin would power the adapter through its inputs.

## Pins

| ESP32-C6 pin | Use |
|---|---|
| IO0 | battery voltage (ADC) |
| IO1 | sensor supply: high = on |
| IO2, IO3, IO6 | 1-Wire buses 1–3 |
| IO4, IO5 | RS-232 RX, TX (J7), as on the Pyromat board |
| IO7 | RS-485 DE (J6) |
| IO8 | 10 kΩ pull-up, otherwise unused |
| IO9 | BOOT button |
| IO10, IO11 | RS-485 TX, RX (J6) |
| IO12, IO13 | USB D−, D+ |
| IO15 | LED |
| IO16, IO17 | debug pins TX, RX |
| IO18, 19, 20, 21, 22, 23 | LoRa MISO, MOSI, SCK, CS, RST, DIO0 |

No pin stays free. Why this order:

- The coprocessor reaches only IO0–7. It needs the 3 buses and the sensor supply. The battery needs an ADC pin (IO0–6).
- J7 keeps IO4 and IO5, the fixed pins of the low-power UART. So J6 and J7 work at the same time, with the log on J3. And the coprocessor could even read a serial device on J7 in deep sleep.
- J6 uses the second normal UART, which can sit on any pin: IO10 and IO11. DE takes IO7, the last free pin.

## Same as the Pyromat board

- ESP32-C6-WROOM-1U and the SX1276 module (both left over), LoRa pins as on the Pyromat board, DIO0 on IO23.
- RT9080 for the main 3.3 V, and a second one for the switched sensor supply.
- LM66200 for the supply.
- USB-C with USBLC6-2SC6, an SD05 on the USB supply, and 22 Ω in D+ and D−.
- LED WS2812B-2020-V6, buttons XKB TS-1187A (BOOT and RESET), debug pins J3.
- 868 MHz antenna on the IPEX socket, inside the case. A 2.4 GHz antenna fits on the WROOM-1U's own socket, for the debug mode over Wi-Fi (step 10 in `plan.md`), with a 22 µF capacitor next to the ESP32.
- 100 Ω and an SD05 ESD diode on each 1-Wire data line.
- 4 layers, 0805 resistors and capacitors, parts on one side (here: all but the cell holder).

Left out: the buck converter, CAN and the D-Sub.

## Parts

**New for this board,** at LCSC (JLCPCB's parts supplier), stock and smallest pack checked on 2026-12-23. Check again before ordering.

| Part | LCSC | Package | Stock | Pack | Price |
|---|---|---|---|---|---|
| Charger MCP73831T-2ACI/OT | C424093 | SOT-23-5 | 15,779 | 1 | $0.77 |
| Battery protection DW01A (PUOLOP) | C351410 | SOT-23-6 | 41,120 | 20 | $0.03 |
| Dual MOSFET FS8205A (FUXINSEMI) | C908265 | SOT-23-6 | 46,520 | 10 | $0.07 |
| P-MOSFET AO3401A (2 per board), JLCPCB Basic part | C15127 | SOT-23 | 1,122,260 | 5 | $0.08 |
| 18650 holder MYOUNG BH-18650-A6AJ012 | C19184084 | through hole | 1,942 | 1 | $1.35 |
| 1 MΩ (2 per board), JLCPCB Basic part | C17514 | 0805 | 699,100 | 100 | under $0.01 |

- **Cost:** the smallest packs come to about $4 per first board. Each more board adds a holder ($1.35) and a charger ($0.77).
- **FS8205A:** several different parts are sold under that name, with different pinouts. Take the pinout from the datasheet of exactly C908265, not from a TP4056 module.
- **From the Pyromat board's order:** LM66200, RT9080 (2 per board), WS2812B-2020-V6, TS-1187A (2), USBLC6-2SC6, SD05 (4: 3 for 1-Wire, 1 for USB), 22 Ω (2), 100 Ω (4: 3 for 1-Wire, 1 for the DW01A), 10 kΩ and 22 µF. Ordered together, add this board's counts to the packs.
- **Left over** (from v1.0 or bought before): ESP32-C6-WROOM-1U, SX1276 modules, 868 MHz and 2.4 GHz antennas, USB-C, plenty of RJ11 jacks (C189737, the same as on the daisy-chain board), green LED LTST-C193KGKT-5A (0603), and the resistors and capacitors below.
- **Check the leftovers,** per board (counted on the schematic): 3 × 2.2 kΩ, 1 × 2.7 kΩ, 2 × 1 kΩ (charge LED, DW01A), 2 × 5.1 kΩ (USB-C), 3 × 100 kΩ (sensor supply EN, LED data, Q1's gate), 5 × 100 nF, 6 × 1 µF, 6 × 10 µF (one of them as C17), 1 × 22 µF (0805).
- **Other 18650 holders at LCSC:** BH-18650-A1AJ006 (C5290175, $0.70, 1,258 in stock) is cheaper, with a coil spring, but 18.2 mm tall and of PP, which isn't flame-retardant. BH-18650-B1BA002 (C2988620) is SMD only.

## Schematic (2026-12-21)

Drawn by script (`gen.py` holds the layout and a separately written list of all nets, `draw.sh` draws it, `check.sh` runs the editor's check, compares its netlist and saves `page1.png` and `page2.png`). The editor's netlist matches the separate list (48 nets since 2026-12-22). Its rule check gives one warning, about the library's IPEX socket, as on the Pyromat board.

- **Page "Power":** cell and protection, charger, USB-C, power selection and 3.3 V. **Page "Node":** ESP32-C6 with the status LED, buttons and headers, LoRa, the 1-Wire ports with the switched supply.
- **Designators:** J3 (debug), J6 (RS-485) and J7 (RS-232) as on the Pyromat board. J1 is USB-C, J2 the antenna socket, J4, J5 and J8 the RJ11 jacks of buses 1–3. U4–U8 as on the Pyromat board (LM66200, main RT9080, ESP32, radio, sensor RT9080). U1 DW01A, U2 MCP73831, U3 USBLC6, Q1 and Q3 AO3401A, Q2 FS8205A, BT1 the holder, LED2 the charge LED.
- **Cell plus:** holder + → Q1's drain. Its source is VBAT: charger, LM66200 VIN2, the divider, and the DW01A's VCC (through 100 Ω, with 100 nF to the cell minus). Q1's gate is on the holder's minus through R22 (100 kΩ). A cell the right way round turns it on, so it also carries the charging current back. A reversed cell keeps it off, and its body diode blocks. Q3 (source VBAT, gate holder +, drain Q1's gate) turns on when VBAT is about 1 V above the cell's plus, and so holds Q1 off.
- **Cell minus:** holder − → Q2 → board GND. The charger, USB and everything else use board GND, after the protection, so the DW01A can stop charging too.
- **Charger:** VDD from USB's 5 V, 10 µF at its input and at VBAT, PROG 2.7 kΩ to GND. The charge LED runs from USB's 5 V through 1 kΩ into STAT.
- **LM66200** as on the Pyromat board: VIN1 = USB's 5 V, VIN2 = VBAT. 1 µF right at each input (C18 on USB's 5 V, C19 on VBAT). Its output (VSYS) feeds both RT9080s. **3V3_SENS** feeds the 3 RJ11 jacks, the 3 pull-ups, and pin 1 of J6 and J7.

Checked against the datasheets while drawing:

- **Holder:** pin 2 is plus, on the footprint ("+") and on the symbol (long plate). A note on the schematic says so.
- **FS8205A (C908265):** 1 S1, 2 D, 3 S2, 4 G2, 5 D, 6 G1, the same as the library symbol. Its two drain pins are joined inside the chip, so they stay unconnected.
- **DW01A (C351410):** 1 OD, 2 VM (current sense), 3 OC, 4 TD (test pin, unconnected), 5 VCC, 6 GND. It cuts the cell off at 2.5 V (2.4–2.6 V) and lets it back on at 2.9 V, stops charging at 4.3 V, and trips at 150 mV across Q2 (about 3 A).

Added while drawing:

- **Test points:** TP1 (VBAT), TP2 (3V3) and TP3 (GND), as on the Pyromat board. For testing the charger and the protection without the ESP32.
- **22 µF at the LM66200's output** (C6, 0805) and **100 nF at the LED** (C12), as on the Pyromat board.
- **A note:** a new cell may leave the DW01A off until USB is plugged in once. Some protection chips start that way; this datasheet doesn't say.

## Placement (2026-12-21)

The board is 92 × 33 mm, seen from above with the plugs at the bottom. Positions are in mm from the bottom left corner. Pictures: `pcb\placement.png` (layout with connections and labels), `pcb\editor.png`, `pcb\placement-3d.png`.

- **Size:** the holder is 77.3 mm long, so 7.35 mm stay free at each end for the M3 holes and the charger (user's choice: 4 holes, about 92 × 32 mm). It became 1 mm taller than planned, so every part label fits next to its part.
- **Holder (BT1)** on the bottom, centre (46, 22.15), plus at the left (x = 10.3), minus at the right (x = 81.7).
  - EasyEDA mirrors a part on the bottom top to bottom, so BT1 needs rotation 180 to have its plus on the left.
  - Its 3 plastic pegs come through the board at (10.2, 14.15), (18.4, 30.15) and (73.6, 14.15): nothing sits on them.
- **Plug strip** (bottom edge, outside the holder): USB-C, then J7 (RS-232) and J3 (debug) in one row, with J6 (RS-485) above J7, then the jacks for buses 1–3 (J4, J5, J8).
  - J6's pins 1–4 line up with J7's, so one row of pin names between them serves both. J3 has its own row above it.
  - All through-hole parts are here, at least 1 mm from the holder's outline, so their leads don't stop the holder sitting flat.
- **Groups:**
  - Left end, beside the holder (not above the cell): the charger U2 with its parts and the charge LED.
  - Left, above the holder: USB protection, Q1 right at the cell's plus pin, Q3 and R22 to its right, the 3 test points in one row (VBAT, 3V3, GND), the battery divider, RESET.
  - Between the headers and the ESP32: the LM66200 and both RT9080s in one row (main 3.3 V, sensor supply). C18 sits right below the LM66200, between USB-C and J6, and C19 right above it.
  - ESP32 in the middle, the radio to its right with its SPI pins facing it (as on the Pyromat board), the antenna socket J2 right of the radio's RF pin.
  - Above each jack, in one row: its ESD diode, 100 Ω and pull-up.
  - Right end: the battery protection (Q2, U1) next to the cell's minus pin. BOOT and the status LED at the top right.
- **For the case:**
  - M3 holes at (3.8, 3.8), (88.2, 3.8), (3.8, 29.2) and (88.2, 29.2), each with 7 mm kept free on top. The standoffs stand beside the holder, which starts 3.55 mm from each hole's centre. The holder is 14.9 mm tall: make the standoffs at least that tall.
  - The plugs' centres: USB-C x = 13, RJ11 x = 50.8, 64.4 and 78.0. They stick out past the edge: USB-C 1.1 mm, RJ11 2.65 mm (as on the Pyromat board).
  - BOOT at (74.2, 29.0) and the status LED at (80.0, 29.6), next to each other for the lid. RESET at (11.4, 28.9), the charge LED at (4.0, 20.7).
  - EasyEDA has no 3D model of the WROOM: add its height by hand.
- **Checked:** every pin in the editor sits within 0.01 mm of the script's position, the netlist still matches the schematic (47 nets), and the design check reports only the missing traces.
- **Changed footprints,** as on the Pyromat board: USB-C pads 0.4 mm longer, test points 1.5 mm.
- **Labels:** 1 mm high; R8, C3, C9, C11, C13, Q3, R12, R22 and SW2 got 0.8 mm (JLCPCB still prints that). The two modules and USB-C have no label. Each jack has its designator and bus number ("J4 BUS 1"). The board name sits on the bottom side, in the plug strip.
- **Changed while routing:** U3 turned by 180°, so D+ and D− don't cross. R1 and R2 moved 0.3–0.4 mm apart, so the USB pair fits between them.
- `pcb\clearvias.js` deletes all vias: only for use before routing, when they're all the ESP32's ground-pad vias (`place.js` makes them again).

## Routing (2026-12-21)

All routes are made by hand in `pcb\manual.py`, without the autorouter: it doesn't see through-hole pins and pegs, and this board has many. The script checks gaps, holes and that every net is complete before it writes anything. The editor's design check then finds no errors and no missing connections, and the netlist still matches the schematic (48 nets since 2026-12-22). After importing a changed schematic, close and open the project before trusting the design check: until then it reported 121 missing connections that weren't real.

- **Layers:** short links at the parts on top, long runs left to right on inner 2, runs up and down on the bottom. Inner 1 is a solid GND plane without traces. The other three are filled with GND too.
- **Widths:** cell plus 1.0 mm, VBAT and the main 3.3 V 0.5–0.8 mm, USB's 5 V 0.5–0.6 mm, sensor supply 0.3–0.4 mm, signals 0.2 mm. Narrower only right at U4's and U5's pins. At least 0.18 mm between copper of different nets.
- **Protection parts sit in the path:** USB's 5 V reaches D1 before C1 and the charger, D+ and D− run straight through U3, and each 1-Wire line goes jack, diode, 100 Ω.
- **Main 3.3 V:** from U5 on the bottom up to C9 and the ESP32, then along the top edge to the radio and the LED.
- **Long, but harmless:** BAT_N to R22 (at Q1's gate) and VBAT to R5 run across the board on inner 2. They carry only µA.
- **Sensor supply:** on inner 2 above the jacks' pins, to J6 and J7 on top between the two header rows.
- **Under U6 and U7:** no traces on the top layer, only stubs of about 1 mm from a pad to its via.
- **Antenna trace** from U7 to J2: about 1 mm between the pads, 0.36 mm wide (50 Ω on JLC04161H-7628), GND all around.
- **Vias:** 206, all 0.3 / 0.6 mm except the 9 in U6's ground pad. No other via sits in a pad. None of the extra GND vias sits under a screw head or near the holder's metal contacts.
- **Cell pins, plus and minus:** no GND copper within about 1 mm of them on any layer, because the holder's metal contacts lie right below. GND touching the minus contact would bypass the battery protection. Q2's three GND vias stand just outside that area.
- **Labels:** D4, R11, R13, C6, C9 and U4 print over a (covered) via: there was no better spot.
- **Pictures** in `pcb`: `routing-top.png`, `routing-inner1.png`, `routing-inner2.png` and `routing-bottom.png` from the editor; `m-top.png`, `m-in2.png` and `m-bottom.png` drawn by script, with one colour per supply.
- **For the order,** as on the Pyromat board: vias "plugged" except the nine under the ESP32 (`order-list.md`, part 3), and stackup JLC04161H-7628.

## Sanity check (2026-12-22)

Parts and schematic, checked against the datasheets of the DW01A, FS8205A, AO3401A, MCP73831, LM66200, RT9080, WS2812B and the holder.

- **Found: a reversed cell with USB plugged in.** With Q1 alone, the charger's voltage on VBAT turned Q1 on. The charger would have drained the reversed cell at about 37 mA, and after some days charged it backwards, a fire risk. The DW01A allows charging from 0 V, so it might not have stopped that. Analog Devices describes the fault and the fix in [AN-171](https://www.analog.com/en/resources/app-notes/an-171.html).
- **Fixed with Q3 and R22.** R22 also keeps a broken Q1 gate from shorting the cell. Not tried on hardware yet.
- **Side effect:** a fairly empty cell put in while USB is plugged in may stay blocked (the node runs from USB). Replugging USB frees it.
- **Everything else is fine:** pinouts, charge current, charge LED, power selection, sensor supply (it pulls its output to GND when off), ESP32 pins. All new parts are in stock.

**Placement and routing,** checked on the finished board file the same day:

- **Added: C18 and C19,** 1 µF at each LM66200 input. TI wants them close to the chip. The nearest capacitors were 24 mm (USB) and 29 mm (cell) of trace away.
- **Added: the no-copper area at the cell's minus pin.** Only the plus pin had one.
- **Everything else is fine:** the holder's pins and pegs match its drawing, and no through-hole pin sits under it. The footprints of the ESP32, radio and USB-C were checked against their drawings on 2026-12-23.
- **When soldering:** the holder's minus pad is only 0.43 mm from Q2's GND pad, and a solder bridge there bypasses the protection: check it before putting a cell in. Keep the solder on the bare square under the ESP32 flat, or the holder won't sit flush.
- **Standoffs:** at most 6 mm wide, because the holder starts 3.55 mm from the hole centres.

## Last check (2026-12-23)

Everything once more before ordering, on the finished board file and on exported Gerber files, as for the Pyromat board. No errors in circuit or layout.

- **Fixed: the text on the back** (board name and date) would have been printed mirrored. Nothing else on the board changed.
- **C17: solder 10 µF instead of 1 µF,** for the same reason as C19 on the Pyromat board. Same footprint. The schematic still says 1 µF.
- **Holes for plastic pegs** (cell holder, RJ11, USB-C): GND copper ended 0.15 mm from them, and JLCPCB wants 0.2 mm. Fixed on 2026-12-25, see "Gerber files" in `pyromat-board.md`.

## Battery life, rough

- **The board idles at about 16 µA:** ESP32-C6 in deep sleep about 7 µA, battery protection about 3 µA, main RT9080 2 µA, divider 2 µA, LM66200 1.3 µA, the rest under 1 µA. That's about 140 mAh per year, under 5 % of a 3000 mAh cell.
- **The firmware decides the rest:**
  - Each poll converts on all 6 sensors for 750 ms at about 1 mA each. Every 2 minutes, that's about 38 µA on average, more than the whole board's idle current.
  - Each packet costs a wake of the main core and the radio. Every 10 minutes on average, that's about 30–40 µA.
- So roughly 2 years per charge, with the legacy feather-s3's poll interval (120 s), and counting the cell's own loss of a few % per month.

## Firmware

- Done (2026-12-27): the entry `temp-station-c6` in `boards.toml`, and the node `temp-station` in `nodes.toml` (deep sleep, 2 sensors per bus, battery). Not tried on a board yet.
- **Stop at a low battery,** done (2026-12-27): `stop_below_mv = 3200` in `boards.toml`. Below 3.2 V at the cell, the node sends one last packet, then stops polling and sending until the cell is back above 3.4 V. The 3.3 V would sag towards 3.0 V, the minimum of the ESP32 and the DS18B20s, and the DW01A cuts off only at 2.5 V: in between, the node could reset over and over.
- **Switched sensor supply,** done (2026-12-27): `onewire_power` in `boards.toml`, passed to the coprocessor in the `lp-shared` block. The main core switches it on for the search at cold boot, the coprocessor for each poll; a few ms after switching on, the sensors are ready. While it's off, no pin on it may be driven high: the 1-Wire pins stay released (open drain), like TX and DE on J6 and J7.

## Test the first board (later, under "Open hardware checks")

- Charging: the LED goes off when the cell is full, at about 4.2 V.
- Unplug USB while the node sends: it keeps running without a reset.
- The battery protection cuts off a nearly empty cell at about 2.5 V (with a lab supply instead of a cell).
- A new cell starts the board without USB. If it doesn't, check that plugging in USB once frees it (see "Schematic").
- A cell put in the wrong way round, without USB **and with USB plugged in** (put in before and after the plug): no current flows, and the board works afterwards. Use a lab supply with a low current limit instead of a cell.
- A fairly empty cell put in while USB is plugged in: if it doesn't charge, unplug and replug USB (see "Sanity check").
- The sleep current, measured at the cell: about 15 µA between polls.
