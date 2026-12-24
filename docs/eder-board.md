# Eder board

A new board for the `eder-gateway` node, inside the Eder MultiControl ("Expansionsautomat"). It listens to the controller's RS-232 port and sends over LoRa. The plan: a spare Pyromat board (`pyromat-board.md`) without its CAN parts, plus a small receiver on J7.

## Status (2026-12-24)

The user likes the spare Pyromat board, so no new board gets designed unless it doesn't fit. The Eder has the older key panel. Next: the user's photo of the opened housing, then the measurements under "Open". Nothing is ordered yet.

## The Eder's RS-232 port

From Eder's manuals for its own plug-in modules: [fieldbus modules](https://ametechnik.com/mediafiles/Sonstiges/Walter/08-Eder-Expansionstechnik/25-EDER_Expansionsautomaten/25.8-BDA_BUS-Module_Feldbus.pdf) (wiring on pages 26–30, telegram from page 39), [web module](https://ametechnik.com/mediafiles/Sonstiges/Walter/08-Eder-Expansionstechnik/25-EDER_Expansionsautomaten/25.9-BDA_WEB-Module.pdf), [touch panel](https://ametechnik.com/mediafiles/Sonstiges/Walter/08-Eder-Expansionstechnik/25-EDER_Expansionsautomaten/25.10-BDA_TOUCH-Bedieneinheit.pdf).

- **Where:** a 4-pin socket marked "RS232" on the back of the control panel. The socket next to it, "RS485", connects the panel to the main board: leave it alone.
- **Place for the board:** Eder's modules sit on a small metal plate in the lower half of the panel's housing. The web module uses Wi-Fi from there, so radio gets out.
- **One plug carries power and data.** The pin order depends on the panel. Ours is the key panel (user, 2026-12-24):

| Pin | Key panel (ABCO10) | Touch panel (BCE49) | Wire colour in Eder's cable |
|---|---|---|---|
| 1 | + | + | white |
| 2 | TXD (Eder sends) | **RXD** | yellow = TXD, green = RXD |
| 3 | RXD | **TXD (Eder sends)** | |
| 4 | GND | − | brown |

  The circuit diagram in the main manual lists the pins in yet another order (+, GND, TXD, RXD). So measure before connecting anything.
- **Supply:** the voltage isn't stated. Eder's fieldbus modules hang on it and take 10–33 V DC. The web module, a small computer, has no other supply either, so there is far more power than this node needs. The old gateway runs from it as well.
- **Signal:** 38,400 baud, 8N1, 192 bytes once a second, no checksum. Has to be switched on in the panel (level 3: Einstellungen, Grundkonfiguration, Kommunikationszubehör).
- **Telegram:** the manual's table matches every field and flag that `crates/eder` reads, including the flags the legacy code got wrong. It also has pump 2, a second vessel, and one bit per warning and fault.
- **The Eder also listens.** 32 bytes sent to it can, among other things, block the whole unit. That's off by default. Eder warns that it doesn't check what it receives and may malfunction.
- **Switch the Eder off before plugging in,** says Eder's manual.

## The destroyed MAX3232

It failed after about a year in operation, not while plugging in, maybe when the power came back after an outage (user, 2026-12-24). So the wiring was right, and slips while plugging in are ruled out. The old gateway runs from the Eder's plug alone (user, 2026-12-24), so a spike between two power supplies is ruled out too. What's left, neither proven:

- **A spike on the Eder's "+"** when the power came back, passed on by the old gateway's converter. The chip takes at most 6 V. Against it: only the MAX3232 is known to have died, not the converter or the FeatherS3.
- **The chip itself:** cheap modules often carry copies, and those can fail early.

Its transmitter outputs are the weakest pins towards the cable: ±13.2 V, the receiver inputs take ±25 V (TI's datasheet).

Don't copy the protection from the old designs:

- `EderToLora`: the two 15 V surge diodes are in series with the data lines instead of from the line to GND. Below about 16 V they block, so no data would get through.
- `EderToLoraC6`: no protection on the data lines at all.
- Both: the 36 V surge diode is in series with the supply. It blocks swapped wires, but doesn't limit spikes.

## Plan: a spare Pyromat board

Checked in the board's netlist on 2026-12-24. The circuit board stays as it is.

- **Left off:** the CAN parts U1, D2, C2 and R16. RJ11 and the second regulator too, unless a DS18B20 gets added.
- **Wires,** with Eder's cable colours:

| Eder pin | Wire | Goes to |
|---|---|---|
| 1 "+" | white | D-Sub pin 9 (24 V input) |
| 2 TXD | yellow | the receiver's input |
| 3 RXD | green | nothing: insulate it |
| 4 GND | brown | D-Sub pin 3 |

  To save height, leave the D-Sub off and solder the wires into its holes, with a strain relief.
- **Supply:** the same protected input as at the boiler: fuse, surge diode (limits spikes to about 53 V), converter for up to 65 V. Eder's own modules take at most 33 V, so "+" should stay below the surge diode's 33 V: measure it.
- **Everything runs from the Eder's plug,** no second power adapter. USB only for flashing.
- **Never sends:** the Eder accepts commands on RXD, so that wire stays open.

### The receiver on J7

Without an RS-232 chip: one transistor, which inverts the signal just as a MAX3232 would. J7 has 3V3 (pin 1), GND (2) and RX = IO4 (4). Pin 3 stays open.

| Part | From, to |
|---|---|
| 22 kΩ | Eder TXD to the base |
| 10 kΩ | base to GND |
| 1N4148 | cathode to the base, anode to GND: takes the negative half |
| NPN transistor, MMBT3904 | emitter to GND, collector to RX |
| 4.7 kΩ | RX to 3V3 |

- **Calculated:** switches between 1.65 and 2.7 V over all tolerances. RS-232 promises at least ±5 V at the sender and ±3 V at the receiver.
- **Hard to break:** with 33 V on the data line for good, only 1.5 mA flow, and the resistor makes 0.05 W.
- **Fast enough:** the output rises in about 0.5 µs, a bit takes 26 µs.
- **Not tried yet.** First run it next to the old gateway, on the same TXD wire.
- **Fallback:** a MAX3232EIDR (LCSC C193666) with only its receiver connected.

### Firmware

The `eder` source is done. The Pyromat board's `boards.toml` entry gets `uart = { tx = 5, rx = 4 }` besides its `can` pins, so both nodes share one entry.

### To order besides one more set of Pyromat parts

At LCSC, stock checked on 2026-12-24. All cheap, and probably left over in part.

| Part | LCSC | Package | Stock | Pack |
|---|---|---|---|---|
| Transistor MMBT3904 | C20526 | SOT-23 | 2,689,650 | 50 |
| Diode 1N4148W | C81598 | SOD-123 | 1,333,150 | 50 |
| 22 kΩ | C17560 | 0805 | 413,200 | 100 |
| 4.7 kΩ | C17673 | 0805 | 1,317,300 | 100 |

The plug for the Eder's socket: type still unknown.

## Open

1. Photo of the opened housing with today's gateway (user, planned for 2026-12-25), with the markings on its voltage converter and MAX3232 module.
2. Does the board fit? 66 × 53 mm. The D-Sub (12 mm tall, sticks out 6.5 mm) and the RJ11 (sticks out 2.5 mm) can stay off.
3. Voltage between pin 1 and GND, also while the pump runs.
4. TXD against GND: should idle at about −5 to −12 V. This also proves the pin order.
5. Plug type and pin spacing. Eder's own cable is a spare part ("Anschlussverkabelung für Busmodul").
6. A DS18B20 port in use here too?
