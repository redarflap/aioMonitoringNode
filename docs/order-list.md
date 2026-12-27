# Order list

Parts for **one of each new board** (Pyromat, temp station, heat meter), plus one set for the Eder gateway, which is a second Pyromat board. Counted from the finished board files on 2026-12-25, without the parts that stay unfitted. LCSC stock and prices are from 2026-12-27.

**Status (2026-12-27):** parts and boards are ordered and paid, combined into one parcel from LCSC. Still open: the things from part 4.

1. Leftovers (part 1): done, enough of everything.
2. Parts and circuit boards (parts 2 and 3): ordered.
3. **Next:** get the rest elsewhere (part 4).

## 1. Leftovers: enough of everything

Nothing to order here. Counted on 2026-12-27: the old LCSC order (`old_lcsc-order.csv`) minus the parts on the one `SensorNodeC6` board built from it, taken from its board file. Parts lost or broken while soldering aren't counted, but every value has spares.

**Not in that order, but enough there** (user, 2026-12-27): 4 ESP32-C6-WROOM-1U, 4 SX1276 radio modules, 4 antennas for 868 MHz with IPEX plug, and 4 for 2.4 GHz (optional, only for the later debug mode over Wi-Fi).

**From the old order:**

| Part | LCSC | Pyromat | Temp | Heat | Eder | Total | Left |
|---|---|---|---|---|---|---|---|
| IPEX antenna socket | C411563 | 1 | 1 | 1 | 1 | **4** | 9 |
| USB-C socket | C393939 | 1 | 1 | – | 1 | **3** | 9 |
| RJ11 jack | C189737 | 1 | 3 | – | 1 | **5** | 37 |
| Green LED, 0603 | C125102 | – | 1 | – | – | **1** | 49 |
| 1 kΩ | C17513 | – | 2 | 2 | – | **4** | 99 |
| 2.2 kΩ | C17520 | 1 | 3 | 1 | 1 | **6** | 97 |
| 2.7 kΩ | C17530 | – | 1 | – | – | **1** | 99 |
| 5.1 kΩ | C27834 | 2 | 2 | – | 2 | **6** | 98 |
| 18 kΩ | C17506 | 1 | – | – | 1 | **2** | 99 |
| 100 kΩ | C149504 | 3 | 3 | 2 | 3 | **11** | 92 |
| 100 nF, 50 V | C1711 | 6 | 5 | 5 | 5 | **21** | 49 |
| 1 µF | C28323 | 6 | 6 | 4 | 6 | **22** | 45 |
| 10 µF | C2932476 | 4 | 6 | 3 | 4 | **17** | 26 |
| 22 µF, 0805 | C296720 | 1 | 1 | 1 | 1 | **4** | 9 |
| 2-pin JST PH connector, side entry (J3) | C157932 | – | – | 1 | – | **1** | 4 |

- Resistors and capacitors are 0805 unless noted.
- **10 µF** has the fewest spares, and LCSC is sold out of it. The replacement is C15850, 20 for $0.44. The count includes C19 (Pyromat, Eder) and C17 (temp station). The schematics say 1 µF there, but solder 10 µF.
- **J3** is only for moving the meter's battery later. The left-over S2B-PH-K-S-GW is the same connector as the planned S2B-PH-K-S (C173752), from the same datasheet.
- **Radio for the heat meter:** at most 3 mm high, or it touches the meter. Yours measured 2 mm.
- **Daisy-chain boards** for the temp station's sensors, if you build 3: 9 more RJ11 jacks and 3 more 10 µF, both still covered, and 3 more 100 Ω from part 2.

## 2. Parts to order at LCSC

About $31 before shipping and VAT. On 2026-12-27 everything was in stock. To fill the cart at once, upload `lcsc-order.csv` (next to this file) to LCSC's BOM tool.

| Part | LCSC | Pyromat | Temp | Heat | Eder | Total | Order | Price |
|---|---|---|---|---|---|---|---|---|
| **All boards** | | | | | | | | |
| 3.3 V regulator RT9080-33GJ5 | C841192 | 2 | 2 | 1 | 2 | **7** | 10 | $1.19 |
| Power switch LM66200DRLR (you have 1 more) | C3235556 | 1 | 1 | – | 1 | **3** | 5 | $1.91 |
| LED WS2812B-2020-V6 | C52917434 | 1 | 1 | 1 | 1 | **4** | 10 | $0.92 |
| Button TS-1187A-B-A-B | C318884 | 2 | 2 | 1 | 2 | **7** | 20 | $0.40 |
| USB protection USBLC6-2SC6 | C7519 | 1 | 1 | 1 | 1 | **4** | 5 | $0.84 |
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
| CAN transceiver TCAN3413DR | C22433320 | 1 | – | – | – | **1** | 2 | $3.28 |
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
- **Order now:** from 2026-12-25 to 2026-12-27, the converter fell from 2,073 to 476, the CAN transceiver from 665 to 442, and the buffer from 285 to 175.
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
- ☐ Via covering: "Plugged". The form no longer offers "Tented" and upgrades it for free (2026-12-27). Not "Untented", not epoxy or copper filled.
- ☐ Pyromat and temp station only, as order remark: `Please plug only the 0.3 mm vias. Leave the nine 0.4 mm vias open, without ink: solder must flow through them.`
- ☐ The preview shows 4 copper layers and the right size.
- ☐ Everything else stays at the default. No assembly, no stencil.

**Ship everything together:**

- Parcels to the EU worth up to €150 cost [€3 duty per kind of goods](https://trade.ec.europa.eu/access-to-markets/en/news/eu-applies-eu3-customs-duty-item-low-value-e-commerce-consignments) since July 2026, plus a [€2 handling fee](https://www.lcsc.com/help-center/notice/eu-union-handling-fee) per kind since November 2026, plus VAT. LCSC counts its top categories. The LCSC order has 8 of them, so €40 (its checkout shows €24 duty + €16 handling fee, no VAT); the boards should add one more. So one complete order is cheaper than two.
- **Shipping method:** one that already includes the tax. With DHL, UPS, FedEx or Singapore Post, the same charges come at delivery, and DHL, UPS and FedEx add [about €15](https://jlcpcb.com/help/article/eu-customs-reform-faq) for collecting them.
- LCSC can [add the JLCPCB boards to its parcel](https://www.lcsc.com/faqs/notice/combine-lcsc-jlcpcb-orders):
  1. At JLCPCB, put all three boards into **one** order (LCSC can't combine several), with LCSC's Hong Kong warehouse from that page as the shipping address. It can't be changed afterwards.
  2. **Pay it.** LCSC only shows JLCPCB orders that are paid and not packed yet.
  3. At LCSC's checkout, tick the order in the table "Combine Orders", between the address and the shipping method. Same account for both, and the home address here. The same currency too (JLCPCB takes euros, 2026-12-27), and the same customer ID.
  4. Not in the table? Wait and try again: on 2026-12-27 it took a while to show up. If it stays missing, write to support@lcsc.com with both order numbers.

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
