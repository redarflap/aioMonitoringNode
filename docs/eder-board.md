# Eder board

A new board for the `eder-gateway` node, inside the Eder MultiControl ("Expansionsautomat"). It listens to the controller's RS-232 port and sends over LoRa. The plan: a spare Pyromat board (`pyromat-board.md`) without its CAN parts, but with five receiver parts that the boiler's board leaves out.

## Status (2026-12-27)

The user likes the spare Pyromat board, so no new board gets designed: it fits (user, 2026-12-27). The Eder has the older key panel. The receiver goes onto the Pyromat board itself instead of an adapter on J7 (agreed on 2026-12-24) and is drawn, routed and checked there since 2026-12-25, see "Receiver for the Eder" in `pyromat-board.md`. The supply is measured: 11.2 V. Nothing blocks the order any more. Ordered on 2026-12-27 with the other boards.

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
- **Supply:** 11.2 V, measured at the old gateway's converter while running (2026-12-27). The manuals don't state it. Eder's fieldbus modules hang on it and take 10–33 V DC. The web module, a small computer, has no other supply either, so there is far more power than this node needs. The old gateway runs from it as well.
- **Signal:** 38,400 baud, 8N1, 192 bytes once a second, no checksum. Has to be switched on in the panel (level 3: Einstellungen, Grundkonfiguration, Kommunikationszubehör).
- **Telegram:** the manual's table matches every field and flag that `crates/eder` reads, including the flags the legacy code got wrong. It also has pump 2, a second vessel, and one bit per warning and fault.
- **The Eder also listens,** if that's switched on (see "Later: sending to the Eder").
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

Power and GND checked in the board's netlist on 2026-12-24. The same circuit board serves the boiler and the Eder, only the fitted parts differ.

- **Fitted only here:** the receiver, Q1, D5, R17, R18 and R19.
- **Fitted as on the boiler's board:** the sensor port (RJ11 jack J5, regulator U8, D4, R12–R14, C18, C19), in case a DS18B20 is wanted later (user, 2026-12-27). None is planned yet.
- **Left off:** the CAN parts U1, D2, C2 and R16.
- **Wires,** with Eder's cable colours:

| Eder pin | Wire | Goes to |
|---|---|---|
| 1 "+" | white | D-Sub pin 9 (24 V input) |
| 2 TXD | yellow | D-Sub pin 1 (receiver) |
| 3 RXD | green | nothing: insulate it |
| 4 GND | brown | D-Sub pin 3 |

  Reuse the old gateway's cable: "+" from its converter, GND, and the wire to its MAX3232's input (TXD). It works there, so the pin order is proven. Go by where each wire ends, not by its colour. The D-Sub can stay off: solder the wires into its holes, with a strain relief.
- **Supply:** the same protected input as at the boiler: fuse, surge diode (limits spikes to about 53 V), converter for up to 65 V. The measured 11.2 V is well inside: the converter needs about 6 V to make its 5 V. The current is about twice that at the boiler: about 0.1 A while sending over LoRa, calculated. Only Wi-Fi and LoRa together (debug mode) reach 0.25 A for moments, above the fuse's 0.2 A, but it reacts slowly to heat, so that shouldn't trip it. If the node drops out in debug mode, look here first.
- **Everything runs from the Eder's plug,** no second power adapter. USB only for flashing.
- **Doesn't send for now:** the Eder accepts commands on RXD, so that wire stays open.

### The receiver

Without an RS-232 chip: one transistor, which inverts the signal just as a MAX3232 would. Its output goes to IO4.

| Part | From, to |
|---|---|
| R17, 22 kΩ | Eder TXD (D-Sub pin 1) to the base |
| R18, 10 kΩ | base to GND |
| D5, 1N4148W | cathode to the base, anode to GND: takes the negative half |
| Q1, NPN transistor MMBT3904 | emitter to GND, collector to RX |
| R19, 4.7 kΩ | RX to 3V3 |

- **Calculated:** switches between 1.65 and 2.7 V over all tolerances. RS-232 promises at least ±5 V at the sender and ±3 V at the receiver.
- **Hard to break:** with 33 V on the data line for good, only 1.5 mA flow, and the resistor makes 0.05 W.
- **Fast enough:** the output rises in about 0.5 µs, a bit takes 26 µs.
- **Not tried yet.** First run it next to the old gateway, on the same TXD wire.
- **Fallback:** a MAX3232EIDR (LCSC C193666) with only its receiver connected, as an adapter on J7. Then Q1 and R19 stay off.

### Later: sending to the Eder

The user wants to keep this possible (2026-12-24). Nothing is planned yet, and the board needs nothing extra: J7 has TX (IO5) and 3V3 for a small MAX3232 adapter. Leave the green wire (RXD) long enough to reach it, insulated until then.

**What the manual says** (fieldbus manual, pages 32–36 and 52–53). It allows this without Eder's own module too:

- Same port settings as for reading, always exactly 32 bytes, no checksum:

| Byte | Bit | Action |
|---|---|---|
| 0 | 0 | acknowledge faults |
| 0 | 1 | acknowledge warnings |
| 0 | 2 | reset the refill quantity |
| 0 | 3 | refill once |
| 0 | 4 | start rapid degassing |
| 1 | 0 | release the unit (1) or block it (0), only if "Externe Gerätefreigabe" is on |
| 4–5 | | pressure setpoint, TOPCONTROL units only, so not ours |
| 31 | | trigger for Eder's own module: it sends when this value changes |

  All other bytes are free.
- An action starts when its bit goes from 0 to 1. Set it back to 0 afterwards, for example after 2 s.
- Never send while the Eder is sending, and leave at least 1 s between transfers in either direction. But the Eder itself sends every second, so both can't hold exactly: aim for the pause between two telegrams (one takes 50 ms) and test it.
- Off by default. Switch it on in level 3: Einstellungen, Busmodul/Webmodul, "Empfang aktivieren". That menu is described for the touch panel: check that our key panel has it.
- The Eder doesn't check what it receives, and Eder warns of malfunctions. So leave "Externe Gerätefreigabe" off: then no message can block the unit.

**Still to design:**

- Adapter: connect only 3V3, GND and TX. Its receiver output must not go to J7 pin 4, where it would work against Q1. A 10 kΩ pull-up on its TX input keeps the line quiet while the ESP32 boots.
- LoRa towards the node. So far nodes only send. Our packets aren't protected, so commands need a secret key and a counter; otherwise anyone nearby could trigger a refill.

### Firmware

Done (2026-12-27): `eder-gateway` uses the Pyromat board's `boards.toml` entry, `pyromat-c6`, which has both the `uart` and the `can` pins. The `eder` source only takes RX, so nothing drives J7's TX pin.

### To order besides one more set of Pyromat parts

At LCSC, stock checked on 2026-12-24. All cheap, and none of them was in the old order.

| Part | LCSC | Package | Stock | Pack |
|---|---|---|---|---|
| Transistor MMBT3904 | C20526 | SOT-23 | 2,689,650 | 50 |
| Diode 1N4148W | C81598 | SOD-123 | 1,333,150 | 50 |
| 22 kΩ | C17560 | 0805 | 413,200 | 100 |
| 4.7 kΩ | C17673 | 0805 | 1,317,300 | 100 |

No new plug: the old gateway's cable gets reused.

## Open

Nothing before the order.
