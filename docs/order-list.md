# Order list

Parts for **one of each new board** (Pyromat, temp station, heat meter), plus one set for the Eder gateway, which is a second Pyromat board. Counted from the finished board files on 2026-12-25, without the parts that stay unfitted. LCSC stock and prices are from the same day.

1. Go through the leftovers (part 1) and add whatever is missing to the order.
2. Order parts and circuit boards (parts 2 and 3).
3. Get the rest elsewhere (part 4).

## 1. Leftovers to check

You need the number in **Total**; a few spares are good. Look for the ESP32 and radio modules first: they're the only ones that are hard to buy.

| ☐ | Part | Pyromat | Temp | Heat | Eder | Total | If missing: LCSC number, smallest pack |
|---|---|---|---|---|---|---|---|
| ☐ | ESP32-C6-WROOM-1U | 1 | 1 | 1 | 1 | **4** | not at LCSC; DigiKey has the N4 and N8 |
| ☐ | Radio module SX1276 | 1 | 1 | 1 | 1 | **4** | C718834, $8.00 each |
| ☐ | IPEX antenna socket | 1 | 1 | 1 | 1 | **4** | C411563, 10 for $0.68 |
| ☐ | USB-C socket | 1 | 1 | – | 1 | **3** | C393939, 10 for $0.63 |
| ☐ | RJ11 jack | 1 | 3 | – | 1 | **5** | C189737, 5 for $0.85 |
| ☐ | Green LED, 0603 | – | 1 | – | – | **1** | C125102, 20 for $0.42 |
| ☐ | 1 kΩ | – | 2 | 2 | – | **4** | C17513, 100 for $0.28 |
| ☐ | 2.2 kΩ | 1 | 3 | 1 | 1 | **6** | C17520, 100 for $0.35 |
| ☐ | 2.7 kΩ | – | 1 | – | – | **1** | C17530, 100 for $0.54 |
| ☐ | 5.1 kΩ | 2 | 2 | – | 2 | **6** | C27834, 100 for $0.27 |
| ☐ | 18 kΩ | 1 | – | – | 1 | **2** | C17506, 100 for $0.28 |
| ☐ | 100 kΩ | 3 | 3 | 2 | 3 | **11** | C149504, 100 for $0.35 |
| ☐ | 100 nF, 50 V | 6 | 5 | 5 | 5 | **21** | C1711, 20 for $0.17 |
| ☐ | 1 µF | 6 | 6 | 4 | 6 | **22** | C28323, 10 for $0.18 |
| ☐ | 10 µF | 4 | 6 | 3 | 4 | **17** | **C15850**, 20 for $0.44 (the usual C2932476 is sold out) |
| ☐ | 22 µF, 0805 | 1 | 1 | 1 | 1 | **4** | C296720, 2 for $0.15 |
| ☐ | 868 MHz antenna with IPEX plug | 1 | 1 | 1 | 1 | **4** | any that fits inside the case |
| ☐ | 2.4 GHz antenna, optional | 1 | 1 | 1 | 1 | **4** | only for the later debug mode over Wi-Fi |
| ☐ | 2-pin JST PH connector, side entry (J3) | – | – | 1 | – | **1** | C173752, 20 for $0.80. Only for moving the meter's battery later |

- Resistors and capacitors are 0805 unless noted.
- **10 µF:** the count includes C19 (Pyromat, Eder) and C17 (temp station). The schematics say 1 µF there, but solder 10 µF.
- **Radio for the heat meter:** at most 3 mm high, or it touches the meter. Yours measured 2 mm.
- **Daisy-chain boards** for the temp station's sensors, if you build 3: 9 more RJ11 jacks, 3 more 10 µF and 3 more 100 Ω.

## 2. Parts to order at LCSC

About $30 before shipping and VAT. To fill the cart at once, upload `lcsc-order.csv` (next to this file) to LCSC's BOM tool, then add what part 1 was missing.

| Part | LCSC | Pyromat | Temp | Heat | Eder | Total | Order | Price |
|---|---|---|---|---|---|---|---|---|
| **All boards** | | | | | | | | |
| 3.3 V regulator RT9080-33GJ5 | C841192 | 2 | 2 | 1 | 2 | **7** | 10 | $1.19 |
| Power switch LM66200DRLR (you have 1 more) | C3235556 | 1 | 1 | – | 1 | **3** | 5 | $1.91 |
| LED WS2812B-2020-V6 | C52917434 | 1 | 1 | 1 | 1 | **4** | 10 | $0.92 |
| Button TS-1187A-B-A-B | C318884 | 2 | 2 | 1 | 2 | **7** | 20 | $0.40 |
| USB protection USBLC6-2SC6 | C7519 | 1 | 1 | 1 | 1 | **4** | 5 | $0.82 |
| ESD diode SD05 | C502527 | 2 | 4 | 2 | 2 | **10** | 20 | $0.65 |
| 22 µF, 25 V, 1206 | C6119968 | 2 | 1 | – | 2 | **5** | 10 | $0.57 |
| 10 kΩ | C17414 | 3 | 3 | 3 | 4 | **13** | 100 | $0.32 |
| 100 Ω | C17408 | 1 | 4 | 1 | 1 | **7** | 100 | $0.32 |
| 22 Ω | C17561 | 2 | 2 | 2 | 2 | **8** | 100 | $0.41 |
| 1 MΩ | C17514 | – | 2 | 2 | – | **4** | 100 | $0.28 |
| **Pyromat and Eder** | | | | | | | | |
| Buck converter LMR51610XDBVR | C20539658 | 1 | – | – | 1 | **2** | 3 | $1.70 |
| Coil 33 µH, YSPI0630A-330M | C497874 | 1 | – | – | 1 | **2** | 5 | $0.67 |
| 4.7 µF, 100 V, 1210 | C697607 | 1 | – | – | 1 | **2** | 5 | $0.89 |
| 100 nF, 100 V | C28233 | 2 | – | – | 2 | **4** | 10 | $0.12 |
| 22.1 kΩ | C17552 | 1 | – | – | 1 | **2** | 100 | $0.29 |
| Fuse 0.2 A, SMD1210-020-60 | C47753339 | 1 | – | – | 1 | **2** | 10 | $0.44 |
| Surge diode SMAJ33A | C86820 | 1 | – | – | 1 | **2** | 10 | $0.57 |
| D-Sub 9 socket | C75749 | 1 | – | – | 1 | **2** | 2 | $0.81 |
| CAN transceiver TCAN3413DR | C22433320 | 1 | – | – | – | **1** | 2 | $2.28 |
| CAN protection NUP2105LT1G | C14486 | 1 | – | – | – | **1** | 10 | $0.70 |
| 0 Ω | C17477 | 1 | – | – | – | **1** | 100 | $0.23 |
| **Eder receiver** | | | | | | | | |
| Transistor MMBT3904 | C20526 | – | – | – | 1 | **1** | 50 | $0.52 |
| Diode 1N4148W | C81598 | – | – | – | 1 | **1** | 50 | $0.61 |
| 22 kΩ | C17560 | – | – | – | 1 | **1** | 100 | $0.51 |
| 4.7 kΩ | C17673 | – | – | – | 1 | **1** | 100 | $0.24 |
| **Temp station** | | | | | | | | |
| Charger MCP73831T-2ACI/OT | C424093 | – | 1 | – | – | **1** | 2 | $1.54 |
| Battery protection DW01A | C351410 | – | 1 | – | – | **1** | 20 | $0.50 |
| Dual MOSFET FS8205A | C908265 | – | 1 | – | – | **1** | 10 | $0.72 |
| P-MOSFET AO3401A | C15127 | – | 2 | – | – | **2** | 5 | $0.40 |
| 18650 holder BH-18650-A6AJ012 | C19184084 | – | 1 | – | – | **1** | 1 | $1.35 |
| **Heat meter** | | | | | | | | |
| Buffer SN74LVC2G34DBVR | C347589 | – | – | 1 | – | **1** | 5 | $0.86 |
| Double diode BAT54C | C2135 | – | – | 1 | – | **1** | 20 | $0.48 |
| Meter socket HC-PM254-5.0H-2x6PS | C42163134 | – | – | 1 | – | **1** | 19 | $3.66 |
| USB cable connector SM04B-SRSS-TB (J1) | C160404 | – | – | 1 | – | **1** | 5 | $1.14 |
| Sensor connector SM03B-SRSS-TB (J5) | C160403 | – | – | 1 | – | **1** | 5 | $0.94 |
| 56 kΩ | C17756 | – | – | 1 | – | **1** | 100 | $0.30 |

- **Order** is the smallest pack that covers all four boards. The converter, CAN transceiver and charger are sold singly, so one spare each is included. The LED is two packs, because it's easily overheated when soldering.
- **Order soon:** the CAN transceiver fell from 1,093 to 665 in two days, the converter from 3,807 to 2,073. The buffer is down to 285.
- **Without the Eder:** leave out its four receiver parts. That saves only about $2, so it's not worth a second order later.
- **Only one temp station is counted.** Each more takes one more holder and charger, and its share of the leftovers.

## 3. Circuit boards to order at JLCPCB

Upload each ZIP from `Documents\EasyEDA-Pro\Gerber 2026-12-25` as it is. Smallest quantity: 5 of each.

| ☐ | File | Size | Layers | Thickness | Stackup |
|---|---|---|---|---|---|
| ☐ | `Pyromat Node Gerber.zip` (also the Eder's) | 66 × 53 mm | 4 | 1.6 mm | JLC04161H-7628 |
| ☐ | `Temp Node Gerber.zip` | 92 × 33 mm | 4 | 1.6 mm | JLC04161H-7628 |
| ☐ | `Heatmeter Node Gerber.zip` | 27 × 56 mm | 4 | **1.2 mm** | the 1.2 mm one with 7628 |

For every board:

- ☐ Thickness and stackup ("Specify Stackup") as in the table. The files don't contain them.
- ☐ Vias covered by solder mask ("tented"), not plugged or filled.
- ☐ The preview shows 4 copper layers and the right size.
- ☐ Everything else stays at the default. No assembly, no stencil.

**Ship everything together:**

- Parcels to the EU worth up to €150 cost [€3 duty per kind of goods](https://trade.ec.europa.eu/access-to-markets/en/news/eu-applies-eu3-customs-duty-item-low-value-e-commerce-consignments) since July 2026, on top of VAT. So one complete order is cheaper than two.
- LCSC can [add the JLCPCB boards to its parcel](https://www.lcsc.com/faqs/notice/combine-lcsc-jlcpcb-orders). For that, order the boards first, with LCSC's Hong Kong warehouse as the shipping address, then pick them at LCSC's checkout. Same account and currency for both. Read that page before paying: the address can't be changed afterwards.

## 4. Not from LCSC

**Temp station**

- ☐ 18650 cell, 65 mm long, without its own protection circuit (protected ones are often too long)
- ☐ 6 DS18B20s with RJ11 plugs and cable
- ☐ 3 daisy-chain boards. **Never built and not checked yet,** no Gerber files. Until then, one sensor per jack works without them
- ☐ 4 M3 standoffs, at least 15 mm long and at most 6 mm wide

**Heat meter**

- ☐ JST SH cable with 4 wires (Qwiic type), and a USB cable to cut up
- ☐ JST SH cable with 3 wires, for 2 DS18B20s
- ☐ Spacer, 3.5 mm: print `spacer.stl`
- ☐ Extension for the battery cable: only when the battery moves to the board

**Pyromat**

- ☐ 2 nuts for the D-Sub's hex screws
- ☐ DS18B20s with an RJ11 plug, if wanted near the boiler

**Eder**

- Nothing: the old gateway's cable gets reused, see `eder-board.md`
