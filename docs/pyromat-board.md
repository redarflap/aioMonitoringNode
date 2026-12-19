# Pyromat board

A new board for the Pyromat gateway, ordered at JLCPCB and soldered by hand. General part choices and the fixes from v1.0 are in `next-board.md`.

## Status (2026-12-20)

The design hasn't started: it waits for the measurements below and the user's go.

- **Tool:** EasyEDA Pro 4.1.128 with its command line client (`easyeda-pro`, guide: https://prodocs.easyeda.com/docs/cli-for-ai.md). Tried so far: only reading. The old project `SensorNodeC6` opens with all 66 parts. Drawing, autorouting and exporting are untested.
- **Where to work:** a new project, never in `SensorNodeC6`. The guide recommends a local project in half-offline mode; the editor currently runs online. Before the first write, make sure there's a backup of `Documents\EasyEDA-Pro`.
- **What to reuse:** only `SensorNodeC6` was ever built. USB flashing works, LoRa probably too; 1-Wire is untested. The buck converter of the old Eder and Pyromat designs was never built.

Steps, each reviewed by the user before the next:

1. Schematic.
2. Placement and board outline, then the 3D-printed case.
3. Routing, design check, Gerber files and order list. The user checks the JLCPCB preview, uploads and pays.
4. Order the minimum quantity, and fully test one board before soldering the rest. Test the buck converter first, without the ESP32.
5. Firmware: a `boards.toml` entry with the C6's CAN pins, and `pyromat-gateway` switched to it. So far, the `pyromat` source has only been built for the S3.

## Decided

- **Job:** read the boiler's CAN bus (listen-only) and send over LoRa. Plus one 1-Wire port for DS18B20s near the boiler.
- **Always on, never a battery.** So no charger, battery connector or voltage divider.
- **Place:** in a 3D-printed case at the back of the boiler, on the existing D-Sub 9 cable. The board size is free.
- **CAN and power:** D-Sub 9 socket on the board edge. A buck converter makes 5 V from the cable's supply; USB works too, and the LM66200 picks one.
- **CAN transceiver:** a 3.3 V type (like the SN65HVD230). Footprint for a 120 Ω termination, not fitted.
- **Antenna:** inside the case, on the IPEX socket.
- **Sensor port:** RJ11 jack, with v1.0's pinout so the daisy-chain boards fit, but 3.3 V instead of 5 V, and 100 Ω plus an ESD diode on data.
- **Regulators:** RT9080 for the main 3.3 V, a second one for the switched sensor supply.
- **LED:** WS2812B-2020-V6.
- **PCB:** 4 layers, 0805 resistors and capacitors, parts on one side.

## Parts

- **Left over from v1.0:** ESP32-C6-WROOM-1U, SX1276 module, USB-C, RJ11 jacks, buttons, resistors and capacitors. LM66200 and IPEX socket: to be checked.
- **To order:** RT9080, WS2812B-2020-V6, CAN transceiver, buck converter with inductor and diode, D-Sub 9, ESD protection.

## To measure first

1. **D-Sub plug on the cable:** pins or holes? The board gets the opposite.
2. **Pinout:** which pins are supply, GND, CAN-H and CAN-L? Easiest to read from the wiring of the board that's plugged in now.
3. **Supply voltage** against GND, with the boiler on. It decides the buck converter.
4. **Termination:** boiler off, current board unplugged, resistance between CAN-H and CAN-L. About 60 Ω: the bus is terminated. About 120 Ω: one end is missing, maybe because the current board provides it.
