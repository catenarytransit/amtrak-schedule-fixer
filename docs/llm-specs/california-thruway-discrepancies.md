# California Thruway bus data: sources, discrepancies and decisions

*Written 2026-11-26. Companion document: [california-thruway-implementation.md](california-thruway-implementation.md), which says how the decisions below are implemented.*

## Why this document exists

Amtrak's public GTFS feed has California Thruway buses (the buses that connect Amtrak, Gold Runner, Capitol Corridor and Pacific Surfliner trains to places without a train), but:

- Its Thruway routes have **no route numbers**. Amtrak's GTFS has one route per bus operator, with an empty `route_short_name`.
- Some of its stop times are **garbage** (Routes 5 and 40).
- Several other sources (Gold Runner's GTFS, 511.org's GTFS, the Redding and El Dorado Transit feeds, many timetables) describe the same buses, and they disagree with each other.

Passengers see the route number and the trip number (`trip_short_name`) in Catenary, and they board buses by looking for the number on the timetable or the signage. So we need to decide, **route by route, which source is correct and which we deliberately ignore**. This document records the evidence for each route. It is the basis for the implementation spec.

## Sources and abbreviations

**Feeds (machine-readable)**

| Abbreviation | Source |
|---|---|
| **AG** | Amtrak's public GTFS (`content.amtrak.com/content/gtfs/GTFS.zip`). Times are Eastern (see conventions). |
| **GR-GTFS** | Gold Runner's GTFS (`GRGTFS.zip`, published by the San Joaquin Joint Powers Authority at `d34tiw64n5z4oh.cloudfront.net`; the Trillium feed for the same agency is rail only). Times are Pacific. Currently used here for Gold Runner trains; its Thruway buses overlap AG's. |
| **511-GTFS** | 511.org (MTC) regional GTFS, agency `AM` ("Amtrak" in the `GTFSTransitData_RG.zip` feed, which includes Capitol Corridor trains and the CC buses). Route IDs and trip IDs have prefixes like `AM:SF`. Trips have no `trip_short_name`. |
| RABA | Redding Area Bus Authority GTFS. |
| El Dorado | El Dorado Transit GTFS. |
| YARTS | Yosemite Area Regional Transportation System GTFS. |

**Timetables and websites (human-readable, possibly stale or inconsistent)**

| Abbreviation | Source |
|---|---|
| **GR-PT** | Gold Runner public timetable PDF (`GR-Schedule.pdf`). |
| **GR-Web** | The Gold Runner website's per-route HTML timetables (goldrunner.com, saved under `references/gr-public-website/`). |
| **CC-PT** | Capitol Corridor public bus timetable PDF (`capitol-corridor-bus-schedule-1.pdf`). Some pages say "Effective December 2025", but it was published well after that. |
| **PS-RPT** | Pacific Surfliner regular public timetable (effective 11/1/2026). |
| **PS-EPT** | Pacific Surfliner emergency bus bridge timetable, revision 11/16/2026, valid for a short period. |
| El Dorado website | El Dorado Transit's public schedule for the Sacramento–South Lake Tahoe bus. |

**Amtrak internal data**

| Abbreviation | Source |
|---|---|
| **IP** | "Internal PDF": timetables Amtrak generates from its internal database (`Gold Runner.pdf`, `Capitol Corridor.pdf`, `Pacific Surfliner.pdf`). Poor quality, and the date printed is only the generation date. IP and AG come from the same database, so their agreement is **not** independent evidence. |
| **AB** | Amtrak booking portal (amtrak.com). We queried specific journeys and dates (usually Dec 4, 5, 9, 12, 2026) to see which bus numbers and times are actually sold. Many bus-only trips can't be queried or bought (bus-only is forbidden on Route 15A, for example), so AB can only confirm trips that appear as part of a rail+bus itinerary. |

## Conventions

- **Times** are Pacific unless stated. **AG times are Eastern** (agency timezone America/New_York): add 3 hours to Pacific, with values of 24:00 or more after midnight, and service days are on the Eastern clock.
- **Trip numbers** are the `trip_short_name` (for example 3646). They are not unique across Amtrak nationally.
- **Dual names.** Where two public sources print different numbers for the same bus and both are real public sources, we show both, separated by a slash (for example `3646/3644`). Boarding signage may use either, and the booking portal can't tell us which.
- **Holiday variants.** AG has separate calendar variants for Thanksgiving week and other holidays (about 85 short names have more than one variant). GR-GTFS is daily with no holiday exceptions.
- Counts like "AG (28)" are the number of distinct trip numbers in that source for the route. They are approximate for PDFs.

## Summary table

| Route | Corridor | Source we use | Public sources we ignore |
|---|---|---|---|
| 1 | Fresno/Bakersfield–LA–San Diego | AG | none for regular trips |
| 1C | Bakersfield–LA–Santa Monica | AG | GR-PT's "5914" |
| 3 | Redding–Sacramento–Stockton | AG | none |
| 5 | Sacramento–Redding | RABA | CC-PT (wrong times); AG's garbled times |
| 6 | Stockton–San Jose | AG | GR-Web's San Jose → Stockton column |
| 7 | Martinez–Santa Rosa–Arcata | AG | CC-PT's extra 6:10 AM trip |
| 10 | Las Vegas–Bakersfield–Santa Barbara | AG | none |
| 15A/B/C | Merced–Yosemite | YARTS | holiday "Daily" in GR sources; IP's extra trips |
| 17 | Santa Barbara–San Luis Obispo–Oakland | AG, retimed to PS-EPT for three buses | PS-RPT for those buses, until May 2027 |
| 18 | Hanford–San Luis Obispo (seasonal) | AG | GR-PT (entirely) |
| 19 | Bakersfield–Pasadena–San Bernardino | AG | none |
| 20 | Sacramento–Roseville–Auburn–Reno | AG | 511-GTFS's `AM:Shuttle` (deleted) |
| 20C | Sacramento–South Lake Tahoe | El Dorado | El Dorado's own 5:50 PM arrival (see route) |
| 21 | Capitol Corridor San Jose–Santa Barbara–LA | CC-PT, hand-built | n/a |
| 39 | Fullerton–Palm Springs–Indio | AG | none |
| 40 | Merced–Los Banos–Gilroy–San Jose | GR-GTFS | AG (garbled times) |
| 99 | Emeryville–San Francisco | 511-GTFS (51 CC trips) + AG (13 others) | GR-Web/GR-PT's 6614/6616 |
| none | Carmel–Salinas, Kingman–Las Vegas, SF–Stockton, others | AG | n/a |

## Per-route detail

### Route 1 (Fresno/Bakersfield–LA–San Diego)
- **Sources:** AG (28 numbers), GR-GTFS (22), GR-PT (22), GR-Web (22), IP (28).
- **Agreement:** AG, GR-GTFS, GR-PT and GR-Web agree on times for the 22 shared trips. The stop lists for 5713 (LAX, BUR, NHL, BFD) and 5813 (LAX, GDL, BFD) match in GR-Web, GR-PT and AG. GR-GTFS has them swapped, so it is wrong.
- **Discrepancies:**
  - 6 buses are only in AG and IP (5711, 5718, 5803, 5814, 5816, 5819).
  - AG's Thanksgiving-week variants (for example 5719 leaving LAX at 12:10 PM on 11/24, 11/25 and 11/29 instead of 12:55 PM) appear in no public source.
- **Use:** AG, including its Thanksgiving-week variants (uncorroborated; they expire 11/29).

### Route 1C (Bakersfield–LA–Santa Monica)
- **Sources:** AG (8), GR-GTFS (4), GR-PT, GR-Web, IP (8), AB.
- **Agreement:** GR-Web, GR-PT, AG and AB (Bakersfield → Santa Monica 12/4: 5910 at 2:45 PM, 5912 at 4:45 PM) agree on times. GR-Web, AG, IP and AB all call the second bus **5912**.
- **Discrepancies:**
  - Only GR-PT calls it "5914".
  - GR-GTFS has two trips wrong (the 4:45 PM bus at 6:45 PM, and the 9:55 AM Santa Monica bus replaced by the 6:50 AM one) and ends 5910 at Los Angeles instead of Santa Monica.
  - AG and IP have holiday-only extras (5902, 5903, 5914 at 6:45 PM, 5915 at 6:50 AM) that no public source lists.
- **Use:** AG, plain `5912` (no dual name).
- **Ignored:** GR-PT's "5914".

### Route 3 (Redding–Sacramento–Stockton)
- **Sources:** AG (26), GR-GTFS (24), GR-PT (27 numbers), GR-Web, CC-PT (7), IP (a few).
- **Agreement:** GR-Web and GR-PT list the same trips, all daily, and agree on times with AG.
- **Dual numbers:** `3711/3761`, `3713/3763`, `3716/3766` and `3718/3788` appear in both GR-PT and GR-Web. AG, GR-GTFS, IP and CC-PT only have the first number.
- **Discrepancies:**
  - GR-GTFS typos: 3704 Oroville at 3:15 PM instead of 3:10; 3713 at 1:30 AM instead of 1:30 PM; 3712 Sacramento arrival used as departure.
  - GR-Web typo: "12:05a" for 712 at Stockton.
  - 3719 and 3818 are Thanksgiving extras (AG and IP only).
  - CC-PT shows Red Bluff and Redding as "No Stop" for all Route 3 trips.
  - AB confirms 3816 (Sacramento 2:00 PM, Lodi 2:40, Stockton 3:05 PM).
- **Use:** AG, with the four dual names. No sources ignored.

### Route 5 (Sacramento–Redding)
- **Sources:** AG (4 trips, **garbled** times), GR-GTFS (right times, wrong short names), GR-PT, GR-Web (updated 9/14/26), IP (right times), CC-PT (wrong), AB, RABA.
- **Agreement:** RABA's "Gold Runner Rt 5" (route_id 6447, short name `5X`, valid through 2027-04-30) has all four trips daily including holidays. It matches GR-Web, GR-PT and IP exactly. AB confirms 8514 (Redding 9:00 AM) and 8504 (1:05 PM). 8501 and 8517 are corroborated by every source except AB.
- **Discrepancies:** AG's times are garbage (for example 8504 at Old Redding 38:15, 8517 at Sacramento 44:40). CC-PT's Redding 1:20 PM, Williams 3:25 PM and airport 4:20 PM are wrong.
- **Use:** RABA, with the Thruway route name added in the RABA feed (`Thruway 5`).
- **Ignored:** CC-PT (deliberately), and AG's times.
- **Loses:** RABA's trips have no trip numbers (8501, 8504, 8514, 8517), so we add them back by matching trips to a small table.

### Route 6 (Stockton–San Jose; ACE and Santa Cruz METRO are handled by their own feeds)
- **Sources:** AG (8), GR-GTFS (4), GR-PT, GR-Web, IP (8), AB.
- **Agreement:** AG, GR-GTFS, GR-PT and IP agree. AB (San Jose → Modesto, Fri 12/4) shows bus **3910** departing San Jose 6:25 AM, Fremont 7:00, Dublin-Pleasanton 7:20, Livermore 7:35, Tracy 8:00, arriving Stockton 9:00 AM, exactly as AG has it. 3911 runs daily everywhere (AG's two variants sum to daily).
- **Discrepancies:**
  - GR-Web's San Jose → Stockton column is wrong: it has 3916 at 6:10 AM (arriving 8:25 AM) and 3910 at 12:25 PM, with intermediate stops 15 minutes early.
  - 3912, 3913, 3918 and 3919 (Wed 11/25 to Sun 11/29) are in AG and IP only.
- **Use:** AG (3910 at 6:25 AM, 3916 at 12:25 PM).
- **Ignored:** GR-Web's San Jose → Stockton column.

### Route 7 (Martinez–Santa Rosa–Arcata)
- **Sources:** AG (8), GR-GTFS (8), GR-PT, GR-Web, CC-PT (9), IP (8), AB.
- **Agreement:** GR-Web, GR-PT, AG, IP and AB (Santa Rosa → Martinez 12/4: 6510 at 6:20, 6514 at 11:00, 6316 at 12:55, 6318 at 3:15) agree. All are daily.
- **Discrepancies:**
  - CC-PT alone shows a 6:10 AM Santa Rosa → Martinez trip.
  - GR-Web and GR-PT both have a "Vallejo 12:15a" typo on 6514.
  - GR-Web has a stop relocation notice for Ukiah, effective 10/30/2026: the new stop is the bus shelter between Hobby Lobby and Kohl's off North Orchard Ave.
- **Use:** AG; move AG's `UKH` stop (currently 39.15194, -123.198704) to **39.1540719, -123.1988252** ([OSM node 13060005297](https://www.openstreetmap.org/node/13060005297)).
- **Ignored:** CC-PT's 6:10 AM trip.

### Route 10 (Las Vegas–Bakersfield–Santa Barbara)
- **Sources:** AG (8), GR-GTFS (2), GR-PT (2), GR-Web (2). No IP.
- **Agreement:** all agree on 5612 and 5619, daily.
- **Discrepancy:** AG's six extras (5602, 5603, 5610, 5614, 5615, 5617) are Thanksgiving-only and in no public source.
- **Use:** AG. No sources ignored.

### Routes 15A, 15B, 15C (Merced–Yosemite, Fresno–Yosemite, Highway 120E/395)
- **Sources:** YARTS GTFS, GR-Web, GR-PT, GR-GTFS, IP, AB.
- **Agreement (15A):** YARTS "Merced HWY 140" (winter, 10/1/2026–5/28/2027, route_id 580) matches six trips in GR-Web, GR-PT and GR-GTFS: 8400, 8412, 8416, 8403, 8419, 8413 (YARTS 140-3, 5, 7, 2, 4, 6). AB (from Turlock) confirmed 8400, 8412 and 8416.
- **Discrepancies:**
  - IP lists five more numbers (8402, 8415, 8417, 8448, 8457) that match nothing in YARTS or the web pages.
  - YARTS has no service 11/26, 12/25, 1/1/2027 and 3/28/2027, while GR-Web, GR-PT and GR-GTFS say Daily.
  - YARTS 140-1 (Merced 4:15 AM) isn't on GR-Web or GR-PT.
  - 15B and 15C are summer only and have expired (9/25 and 9/30/2026). GR-PT doesn't mention the season.
- **Use:** YARTS. The Thruway route numbers (15A, 15B, 15C) are added to the YARTS feed's route short names (done outside this repo). We remove the Amtrak Thruway trips for these routes from our output.
- **Ignored:** IP's extra trips, and GR-Web/GR-PT/GR-GTFS "Daily" (we follow YARTS's holiday closures).

### Route 17 (Santa Barbara–San Luis Obispo–Oakland)
This is the same physical bus route that Pacific Surfliner calls 17 and Capitol Corridor calls 21 (the 47xx bus numbers).
- **Sources:** AG (8), PS-RPT (8), PS-EPT, IP (8), CC-PT (6, labelled "21"), AB (nothing, bus-only).
- **Agreement:** PS-RPT, IP and AG agree on regular times. PS-EPT and CC-PT agree with each other on later southbound times for 4770, 4790 and 4794. Northbound is the same everywhere.
- **Southbound times (Pacific):**

  | Bus | PS-RPT / AG now | PS-EPT / AG from May 2027 |
  |---|---|---|
  | 4790 | Oakland 6:45 AM (San Jose 8:45) | Oakland 7:10 AM (San Jose 9:15) |
  | 4794 | Oakland 9:15 AM | Oakland 9:35 AM |
  | 4770 | Oakland 9:55 PM | Oakland 10:00 PM |

  (4790 also differs in later stops: Salinas 10:05→10:15, King City 11:35→11:45, Paso Robles 12:35→12:45, SLO 1:10→1:15. 4794: San Jose 11:10→11:25, Salinas 12:30→12:40. 4770: EMY 10:10→10:15 PM, SFC 10:30→10:35 PM.)
- **AG's own change:** AG has variants starting 5/1/2027 (4770: 5/2/2027) with exactly the PS-EPT times, minus the Gilroy stop. That suggests the emergency times may become permanent.
- **Thanksgiving week:** AG has Tue/Wed/Sun 11/22–29 variants with times earlier still (4790 Oakland 5:45 AM, 4794 8:15 AM). They appear in no public source. AG's Thu–Sat 11/26–28 variant uses the regular times.
- **Use (decided):** AG as published through 11/29. **From 11/30 until AG's May 2027 variants take over**, retime southbound 4770, 4790 and 4794 to PS-EPT. AG for everything else.
- **Ignored:** PS-RPT and AG's regular times for those three buses from 11/30 until May 2027.
- **Route 21 buses:** CC also runs separate 62xx "21 Express" buses; see Route 21.

### Route 18 (Hanford–San Luis Obispo, seasonal)
- **Sources:** AG, GR-GTFS, GR-Web, GR-PT, AB.
- **Agreement:** AG, GR-GTFS and GR-Web agree on 4013 (Hanford 11:15 AM, Cal Poly 1:45 PM, SLO 2:00 PM) and 4016 (SLO 2:45 PM, Cal Poly 3:00, Hanford 5:30 PM), and on all 21 operating dates. AB confirms both on 12/12 and shows nothing on 12/5.
- **Use:** AG, plain `4013` and `4016`.
- **Ignored:** GR-PT entirely for Route 18 (it has 4010/4015, different times and different connecting trains).

### Route 19 (Bakersfield–Pasadena–San Bernardino)
- **Sources:** AG (8), GR-GTFS (4), GR-PT, GR-Web, IP (8).
- **Agreement:** all agree on the four regular daily trips (5402, 5412, 5415, 5419).
- **Discrepancies:** AG has four Thanksgiving extras (5403, 5410, 5414, 5417); a 1/1/2027 variant that skips Pasadena (uncorroborated); and a 2-minute dwell difference at Ontario for 5412 (immaterial).
- **Use:** AG. No sources ignored.

### Route 20 (Sacramento–Roseville–Auburn–Reno)
- **Sources:** AG (10 numbers plus 3602 shared with Route 3), GR-Web, GR-PT, CC-PT, 511-GTFS (`AM:Shuttle`, long name "Shuttle_Auburn"), AB (inconclusive: Sacramento → Auburn 12/9 only showed train 538).
- **Agreement:** AG, GR-Web, GR-PT, CC-PT and 511-GTFS agree on all times. Days (Daily/XSSH/SSH) match between GR-Web and AG.
- **Discrepancies:**
  - The 8:50 PM weekday bus is **3646** in AG and **3644** in GR-Web and GR-PT.
  - 511-GTFS stops at Colfax/Auburn (truncated), has no discharge-only or receive-only markers (AG encodes these via pickup/drop-off types), and treats 1/1/2027 as a weekday.
  - GR-Web typos: "1:15a" and "1:55a" for Truckee and Reno on 3524.
- **Use:** AG. Delete 511-GTFS's `AM:Shuttle`. Short name `3646/3644`.
- **Ignored:** 511-GTFS's Route 20 trips.

### Route 20C (Sacramento–South Lake Tahoe)
- **Sources:** El Dorado GTFS (route_id 18999, "Sac/SLT Connecting Bus", no short name), El Dorado website, GR-Web, GR-PT, CC-PT.
- **Agreement:** the El Dorado website, GR-Web, GR-PT and CC-PT agree: 3624 and 3647 run daily and arrive Sacramento at **5:30 PM**. GR-Web says "Bus 3624 runs daily" (the weekday restriction applied to the train).
- **Discrepancies:** El Dorado's GTFS says 5:50 PM (wrong; El Dorado says it will fix this) and removes service on 11/11, 11/26, 11/27, 12/24, 12/25 and 1/1, while its website says "Weekday/Weekend/Holidays".
- **Use:** El Dorado's GTFS, with route short name `Thruway 20C` and trip numbers 3624/3647 added. Remove the Amtrak trips for these two numbers from our output.
- **Ignored:** the GTFS's 5:50 PM arrival (until El Dorado fixes it). Whether to also ignore its holiday exceptions is **open** (see Open items).

### Route 21 (Capitol Corridor "21 Express": San Jose–Santa Barbara–Los Angeles)
- **Sources:** CC-PT only (62xx: 6238, 6241, 6286, 6287, 6296–6299). AB confirms 6299 (operated by AmericanStar Trailways; Sat 12/12: San Luis Obispo 1:10 PM, UCSB 3:05, Santa Barbara 3:25, Los Angeles 5:25 PM). Not in AG or IP.
- **Use:** hand-build from CC-PT; only 6299 is verified.
- **Unrelated:** CC also prints the 47xx buses as "21". Those are Route 17 buses (above).

### Route 39 (Fullerton–Palm Springs–Indio)
- **Sources:** AG (4), PS-RPT, IP. All agree.
- **Use:** AG. No discrepancies.

### Route 40 (Merced–Los Banos–Gilroy–San Jose)
- **Sources:** AG (**garbled** times), GR-GTFS, GR-PT, GR-Web, IP, AB.
- **Agreement:** GR-Web, GR-PT, GR-GTFS and IP agree. AB confirms all four buses: 4101 (Merced 10:15 AM, Los Banos 11:05, Gilroy 12:05 PM), 4119 (7:30 PM, 8:20, 9:20), 4102 (San Jose 6:20 AM, Gilroy 7:05, Los Banos 8:00, Merced 9:10) and 4104 (San Jose 3:40 PM, 4:45, 5:40, Merced 6:50 PM).
- **Discrepancies:** AG's times are garbage (4101: Merced 13:15, Los Banos 35:05, Gilroy 39:05, San Jose 39:50). AG's `LBO` stop is in the wrong place (Manitoba), wrong timezone (America/New_York) and named "Lbo".
- **Use:** GR-GTFS, entirely (trips, times, calendar, shapes). Delete AG's four Route 40 trips; AG's `LBO` stop then goes unused.
- **Ignored:** AG's Route 40 trips.

### Route 99 (Emeryville–San Francisco)
- **Sources:** 511-GTFS (`AM:SF`, short name "SF", long name "Shuttle_SF", 50 trips), AG (64 Emeryville–SF trips), GR-GTFS (10), GR-PT, GR-Web, IP (partial), CC-PT, AB.
- **Agreement:** 511-GTFS matches 51 of AG's trips by start stop and time, and matches CC-PT. Bus numbers 66xx correspond to Capitol Corridor train numbers (6624 ↔ train 524). 6668 is CC train 744's weekend 5:00 PM bus, numbered out of sequence.
- **Discrepancy (resolved):** AB (San Francisco → Richmond, Fri 12/4 and Sat 12/5) shows **6614 departing SFC 11:40 AM and 6616 at 1:40 PM, on both days**, matching AG, GR-GTFS and IP (daily). The 4:45 PM Friday bus is **6642** (a CC bus; there is no 4:45 PM on Saturday). GR-Web and GR-PT list 6614 at 1:40 PM and 6616 at 4:45 PM, both weekdays only: they are wrong.
- **Other:** GR-Web typos ("2:28a", "1:40P") and it lacks 6668. 511's own holiday exceptions for these buses are 11/26, 11/27 and 12/25 only, so Friday 1/1/2027 runs as a weekday.
- **Use:** 511-GTFS for the 51 CC trips (delete them from AG). AG for the other 13: nine Gold Runner buses (6610–6617, 6619) plus four long-distance-train connections (5005, 5011, 5014, 6014).
- **Ignored:** GR-Web and GR-PT's 6614/6616 times and weekday-only restriction.
- **Not yet verified:** the day pattern of the Emeryville → SF Gold Runner buses 6611 (11:00 AM), 6613 (3:00 PM), 6615 (5:00 PM), 6617 (8:00 PM) and 6619 (10:05 PM).

### Corridors with no route number
We don't know a number for these, so they keep an empty route short name:
- **Carmel–Salinas (3511, 3514, 3611, 3614):** AG only.
- **Kingman–Las Vegas (8003, 8004):** AG only. AG's 8004 from 3/14/2027 has a suspected garbled Kingman time (49:30 vs 26:30 earlier); 8003 Kingman is 1:20 vs 2:20 across variants.
- **SF–Stockton (3402, 3403, 4401, 4404):** AG, IP; Thanksgiving week only.
- **Merced–Atwater (67xx) and Bakersfield–Fresno (4311, 4318):** IP only, no AG. Skip unless AB sells them.
- **ACE (3201–3208) and Santa Cruz METRO Highway 17 (68xx/69xx):** other feeds consume these (ACE `CE:ACE` in 511; Santa Cruz METRO's own GTFS). Drop them from the Amtrak output.

## Public sources we deliberately ignore

- **CC-PT:** Route 5's Redding 1:20 PM and later times; Route 7's 6:10 AM trip.
- **GR-PT:** Route 18 entirely; Route 1C's "5914"; Route 99's 6614/6616.
- **GR-Web:** Route 6's San Jose → Stockton column; Route 99's 6614/6616; Route 15A's "Daily" (we follow YARTS's holiday closures).
- **GR-Web and GR-PT:** Route 1's Thanksgiving-week AG variants are not on their pages (we keep AG's).
- **PS-RPT:** Route 17's southbound 4770, 4790 and 4794 from 11/30 until May 2027.
- **El Dorado's GTFS:** Route 20C's 5:50 PM arrival.

## Other known data problems (not about route numbers)

- **AG `LBO` stop:** wrong coordinates, name and timezone (see Route 40). The repo currently fixes only coordinates and name.
- **AG `UKH` stop:** at the old Ukiah location (see Route 7).
- **GR-GTFS errors:** `trip_short_name` mislabels (8504/8514 → 4013/4016; 8517 → 8501; trip_id 5912 → short name 5914 at the wrong time; trip_id 5917 → 5915 at 6:50 AM); 5910 ends at Los Angeles; typos on 3713, 3704 and 3712; 5713/5813 stop lists swapped; route definitions `15b` and `15c` have no trips; calendars end 12/31/2026.
- **Pickup/drop-off restrictions:** AG encodes discharge-only and receive-only markers (for example 3524 and its Route 20 siblings). 511 and RABA don't.
- **Stop code differences:** GR-GTFS stop IDs have a "b" prefix (`bLOS`, `bGLD`). Some GR stops differ in name/position from AG's: Burbank (GR: Burbank Airport, AG: Burbank Amtrak, 236 m apart), San Luis Obispo (GR: Cal Poly, 280 m from AG's SLP stop), and `bLOS` is not AG's `LOS` (Los Alamos).

## Open items

- **Route 20C:** should we also ignore El Dorado's GTFS holiday exceptions (11/11, 11/26, 11/27, 12/24, 12/25, 1/1)? The website says the bus runs on holidays.
- **Route 99:** the day pattern of 6611/6613/6615/6617/6619 (low priority).
- **Route 20:** whether the 8:50 PM bus is 3644 or 3646 on the street (shown as `3646/3644` for now).
- **Route 6/7 and others:** none unresolved.
- **Route numbers** for Carmel–Salinas, Kingman–Las Vegas, SF–Stockton, Merced–Atwater and Bakersfield–Fresno are unknown.

## Decisions log (2026-11-26)

- Route 1C: plain `5912`.
- Route 7: Ukiah stop moves to 39.1540719, -123.1988252.
- Route 17: follow AG's Thanksgiving-week variants; use PS-EPT times for southbound 4770/4790/4794 from 11/30 until AG's May 2027 variants take over.
- Route 99: AG's 6614/6616 are correct.
- Route 6: AG is correct.
- Trip IDs in RABA, El Dorado and 511 feeds stay unchanged; we only add names and fix times.
