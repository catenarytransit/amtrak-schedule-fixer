# California Thruway route numbers: implementation spec

*Status: draft for implementation, 2026-11-26. The evidence and per-route decisions are in [california-thruway-discrepancies.md](california-thruway-discrepancies.md); this document assumes you have read its abbreviations (AG, GR-GTFS, 511-GTFS, GR-Web, PS-EPT and so on).*

## 0. Implementation status (2026-11-26)

Implemented and tested against the live feeds: `src/feed.rs`, `src/thruway/{config,amtrak,gr,operators}.rs`, `thruway.toml`, unit tests (`src/thruway/tests.rs`) and live-feed checks (`tests/thruway_regression.rs`). All rollout steps are done, plus automatic downloads of the operator feeds.

Differences from the design below, found while implementing:

- **Several corridors are not in the Amtrak GTFS at all** (checked against feed version 20261125): Route 20C (3624, 3647), Route 15 (84xx, 866x), ACE (3201–3208) and Santa Cruz (68xx/69xx) have no trips in AG. Their removal rules are kept as a safety net but currently remove nothing. Only Route 5 (8501, 8504, 8514, 8517), Route 40 and the 51 CC buses are actually removed from AG.
- **Route 99 dual number:** AG has 5006 and 6670 as two trips with identical times and days; 511's `AM:720E` matches both, so its short name becomes `6670/5006` (the 66xx Capitol Corridor number first) and both numbers are removed from AG. The run prints a warning for each such case.
- **Route 99 matching** is by first stop, departure time and weekday pattern (not by stop ID, which differs between 511 and Amtrak). All 50 511 trips match once the dual number is accepted.
- **Config:** `thruway.toml` also holds `[[operator_route]]`, `[[remove_route]]`, `[[operator_fix]]`, `[[trip_name]]`, `[[yarts_trip]]`, `[[retime]]` (shifts are `[stop, from, to]` in Pacific and are applied only where the existing time equals `from`) and `[[stop_fix]]`.
- **One route per corridor in the Amtrak feed.** Its `agency_id` is the most common agency among the corridor's trips (the operator-specific routes AG had are removed once unused).
- **Downloads:** the default run downloads every operator feed (URLs in the README and `src/thruway/download.rs`). The Gold Runner feed must be SJJPA's own (the CloudFront URL): the Trillium feed for the same agency is rail only. The 511.org key comes from the `API_KEY_511` environment variable (a GitHub secret of that name); without it that feed is skipped with a warning. A feed that downloads but lacks the route it should own (for example a Gold Runner feed without Route 40) is treated as not provided, so the Amtrak trips are kept.
- **Route 21** is built from `[[synthetic]]` entries in `thruway.toml` (8 buses from the Capitol Corridor bus timetable, effective 8/27/2026), with the Amtrak stop IDs, scheduled from the build date to the end of Route 17's service. Only 6299 is confirmed by the booking portal. The day patterns are as printed (6297: Thu/Fri; 6296: Fri/Mon). A number is skipped once Amtrak publishes it.
- **No `amtrak.zip` is written** to the output directory; the Amtrak feed stays in `./amtrak-gtfs` for the existing pfaedle steps.

## 1. Goal

Give every California Thruway bus trip a **route** with a proper `route_short_name` (for example `Thruway 3`, `Thruway 20C`, `Thruway 99`; see §4.1) and a correct **`trip_short_name`** (the bus number, which passengers see), using the best source for each corridor, and keep working without hand edits as the schedules change ("fire and forget").

Specifically:
1. Assign corridor route numbers to Amtrak Thruway trips (AG has none).
2. Fix wrong Thruway data in AG (garbage times on Routes 5 and 40, `LBO`, `UKH`, Route 17 times).
3. Fix the operator feeds that carry the authoritative version of some corridors: **511-GTFS agency `AM`** (Capitol Corridor buses, Route 99), **RABA** (Route 5), **El Dorado Transit** (Route 20C), **YARTS** (Route 15A/B/C). ACE and Santa Cruz METRO are not touched.
4. Remove Thruway trips from the GR-GTFS output **except for routes where GR-GTFS is canonical (only Route 40 for now)**, which stay in the GR output; and remove from the AG output every trip that another feed now owns, so no bus appears twice.

Non-goals: GTFS-RT generation, parsing PDFs (see §8), route numbers for corridors where we don't know them (Carmel–Salinas, Kingman–Las Vegas, SF–Stockton, Merced–Atwater, Bakersfield–Fresno).

## 2. Hard constraints

- **Trip IDs never change** in the 511, RABA, El Dorado, GR and AG feeds, for any trip we keep. Only names, route assignment and (where decided) times change. Reason: GTFS-RT exists for the 511 and Amtrak feeds. We don't know whether it covers Thruway trips, and there is no Thruway realtime in AG. If realtime does cover them, changing IDs would break matching. Don't change `route_id` of an existing trip unless needed (see §6.3); when we must, keep `trip_id`.
- **Route IDs** of existing routes are kept when only a short name is added. New routes (the per-corridor Amtrak Thruway routes) get new IDs, prefixed `catenary-thruway-`.
- **AG times are Eastern.** All overrides written in Pacific must be converted (+3h, 24h+ allowed after midnight) and calendars handled on the Eastern day. Reuse the helpers in `src/surfliner.rs` (`hhmm`, `seconds`, `clock`) by moving them into a shared module.
- **Dual names** use `A/B` (for example `3646/3644`) in `trip_short_name`.
- **GR and AG IDs must not collide.** Checked 2026-11-26: trip, route, service, shape and agency IDs don't overlap. Stop IDs overlap for 12 rail stations (BFD, EMY, FNO, HNF, LOD, MCD, MTZ, OKJ, RIC, SAC, SKN, SKT), which is intended: same station code, same place (within 60 m), only names differ. A startup check asserts no trip/route/service/shape/agency collisions, and that any shared stop ID is within 100 m, so the single GTFS-RT feed can cover both.
- Everything must be **idempotent and loud**: if the data no longer looks like what a fix expects, the fix is skipped and a warning is printed (never silently double-applied, never a panic that kills the whole feed).

## 3. Architecture

One crate, one binary, a library of per-feed fixers. Two phases:

```
download ─► phase 1: operator feeds ─► phase 2: Amtrak + GR ─► zip outputs
            (511 AM, RABA, El Dorado, YARTS)   (needs phase 1's index)
```

**Phase 1** fixes each operator feed independently and produces a **thruway index**: for each operator trip we kept, `(corridor, trip_id, first stop, first departure, direction)`. It also decides which corridors the operator now owns.

**Phase 2** fixes AG and GR, and consumes the index:
- Remove AG trips whose corridor is owned by an operator feed (and drop orphaned shapes, stops, calendars).
- Remove Thruway trips from the GR feed (keep Gold Runner trains), **except corridors with `owner = "gr"` (Route 40)**: those trips stay in the GR output and are renamed per §4.1. For those corridors, delete the AG trips instead.
- Assign Thruway routes to the remaining AG trips.

Phase 1 needs AG for one thing: 511 trips have no bus numbers, so we match each 511 Capitol Corridor bus to an AG 66xx trip by (first stop, first departure time, service day) to copy the number into the 511 `trip_short_name`. So phase 1 receives a read-only handle to the raw AG feed.

### CLI

```
amtrak-schedule-fixer all       # download all feeds, run both phases, write all outputs
amtrak-schedule-fixer amtrak    # phase 2 only (as today; skips operator-owned dedupe if no index available)
amtrak-schedule-fixer 511 | raba | eldorado | yarts
```

`all` is the cron entry point. Individual commands exist so each feed can be re-run and tested alone. Each command takes `--input <dir|zip>` and `--output <zip>` so it also works on local files.

Why a single pipeline and not "Amtrak and GR in, plus separate fixers for the rest": the dedupe and the bus-number matching are cross-feed, and they would otherwise become undocumented ordering assumptions between scripts. The operator-feed fixers are still separate functions with separate outputs, because those feeds are published separately and different consumers use them.

### Modules (proposed)

| Module | Role |
|---|---|
| `feed.rs` | Load/save a GTFS directory as raw tables (reuse the `Table`/`Row` approach in `surfliner.rs`), unzip/zip, shared time helpers. |
| `thruway/config.rs` | Parse `thruway.toml` (below). |
| `thruway/classify.rs` | Classify an AG California bus trip to a corridor (§5). |
| `thruway/amtrak.rs` | Phase 2 for AG: route creation, dedupe, overrides, stop fixes. |
| `thruway/gr.rs` | Phase 2 for GR: strip Thruway except `owner = "gr"` corridors; rename those routes. |
| `thruway/operators.rs` | Phase 1: 511, RABA, El Dorado fixers. |
| `thruway/overrides.rs` | Dated, expiring overrides (§7). |
| `surfliner.rs` | Existing; the Route 17 retime moves here or into `overrides.rs`. |

## 4. Configuration: `thruway.toml` (checked in)

One table of corridors. Changing the trusted source for a route should be a one-line edit. **Colors are not configurable**: every Thruway route we create or rewrite uses the one Amtrak Thruway color (§4.1).

```toml
[[corridor]]
route     = "3"                          # the Thruway route number (string; "20C", "15A" exist)
long_name = "Redding – Sacramento – Stockton"
owner     = "amtrak"                     # amtrak | gr | 511 | raba | eldorado | yarts
url       = "https://goldrunner.com/..." # optional; from GR-GTFS routes.txt
stops     = ["RDD", "...", "SKT"]        # classification pattern, see §5
numbers   = ["3702", "3704"]             # optional fallback list
dual      = { "3711" = "3711/3761", "3713" = "3713/3763", "3716" = "3716/3766", "3718" = "3718/3788" }

[[corridor]]
route          = "5"
long_name      = "Sacramento – Redding"  # ignored for operator-owned corridors (see §4.1)
owner          = "raba"                  # AG trips for this corridor are removed
raba_route_id  = "6447"

[[corridor]]
route = "99"
long_name = "Emeryville – San Francisco"
owner = "511"                            # the 51 CC trips; the 13 non-CC AG trips stay in amtrak
```

### 4.1 Naming and color rules

- **Routes we create in the Amtrak feed** (`owner = "amtrak"`):
  - `route_short_name = "Thruway {route}"`, for example `Thruway 3`, `Thruway 20`, `Thruway 17`.
  - `route_long_name` = the corridor's `long_name`: approximately the name used on public timetables and websites, but with consistent formatting (`City – City – City`, en dashes with spaces) and title case.
  - `route_color` = the Amtrak Thruway color. AG's existing Thruway routes use `CAE4F1` with text color `000000`; **use exactly that** unless told otherwise.
- **Thruway-only routes in an operator feed** (RABA 6447 "Gold Runner Rt 5", El Dorado 18999, 511 `AM:SF`): these routes carry nothing but Thruway buses, so they are simply marked as Thruway routes: `route_short_name = "Thruway {route}"` (replacing `5X`, empty, and `SF`).
- **Routes with their own identity** (YARTS's routes, such as "Merced HWY 140"): the short name becomes `"{existing short name} (Thruway {route})"`. Done in this repo (§6.6).
- **Color and long name in operator feeds:**
  - RABA 6447 and El Dorado 18999: leave color and long name exactly as they are (only the short name changes).
  - 511 `AM:SF` only: set the long name to the `long_name` in `thruway.toml` and the color to the Amtrak Thruway color.
- Colors never appear in `thruway.toml`.

Initial `long_name` values (title-cased; to be checked against the exact titles on GR-Web, CC-PT and the El Dorado website while implementing): 1 "Fresno / Bakersfield – Los Angeles – San Diego"; 1C "Bakersfield – Los Angeles – Santa Monica"; 3 "Redding – Sacramento – Stockton"; 5 "Sacramento – Redding"; 6 "Stockton – San Jose"; 7 "Martinez – Santa Rosa – Arcata"; 10 "Las Vegas – Bakersfield – Santa Barbara"; 15A "Merced – Yosemite"; 17 "Santa Barbara – San Luis Obispo – Oakland"; 18 "Hanford – San Luis Obispo"; 19 "Bakersfield – Pasadena – San Bernardino"; 20 "Sacramento – Roseville – Auburn – Reno"; 20C "Sacramento – South Lake Tahoe"; 21 "San Jose – Santa Barbara – Los Angeles"; 39 "Fullerton – Palm Springs – Indio"; 40 "Merced – Los Banos – Gilroy – San Jose"; 99 "Emeryville – San Francisco".

Corridors with `owner != "amtrak"` list the AG number ranges to remove (for example 3624/3647 for Route 20C, 8400-series and 866x for YARTS, 3201–3208 ACE, 68xx/69xx Santa Cruz).

## 5. Classifying AG Thruway trips

Do not rely on trip numbers alone (new numbers and holiday extras appear, and `trip_short_name` is not nationally unique).

1. **Candidate trips:** `route_type = 3` with at least one stop in California (stop timezone `America/Los_Angeles`, latitude below 42.1), and not a Surfliner bridge bus we synthesize.
2. **Corridor match:** the trip's ordered stop list is matched against each corridor's `stops` pattern (endpoints plus required intermediate stops, in either direction). A single best match wins.
3. **Fallback:** if the stop pattern is ambiguous or no match, use the `numbers` list in the corridor.
4. **Unmatched:** keep the trip with an empty route short name, and print a warning listing short name and stops. This is the "tell me when something new shows up" signal.

Result: every matched trip is moved to the corridor's new route (`route_id = catenary-thruway-<route>`, route_type 3, short and long name and color per §4.1, URL, agency unchanged). Keep `trip_id`.

Special cases:
- 3602 is shared by Routes 3 and 20 (it spans both); assign by stop pattern, and if ambiguous prefer Route 20 as a documented rule.
- 47xx Route 17 buses: also classified; PS-RPT and PS-EPT apply (§7).
- 62xx (Route 21): see §6.4.
- Corridors with no known number stay unnumbered but still grouped under a `catenary-thruway-<slug>` route so the vehicle's operator route remains consistent (route short name empty).

## 6. Per-feed fixes

### 6.1 AG (phase 2)

- Route assignment as above.
- **Remove** operator-owned trips: Route 5 (8501, 8504, 8514, 8517), Route 20C (3624, 3647), Route 15 (84xx, 8487–8494, 866x), the 51 CC trips duplicated in 511 (matched by the thruway index), ACE 3201–3208, Santa Cruz 68xx/69xx. Garbage-collect unreferenced shapes, stops and calendar entries.
- **Stop fixes:** `LBO` only if any remaining AG trip still references it (otherwise remove the stop); `UKH` to 39.1540719, -123.1988252 (name per the public timetable).
- **Route 40 is owned by GR-GTFS (`owner = "gr"`):** delete all of AG's Route 40 trips (4101, 4102, 4104, 4119) and keep GR-GTFS's Route 40 trips, calendar, shapes and stops as they are in the GR output (agency SJJPA, Pacific times, so no Eastern conversion). Rename the GR route per §4.1 (`Thruway 40`, long name and color from the config). AG's `LBO` stop becomes unreferenced and is garbage-collected, so the old `LBO` fix is no longer needed for Route 40; GR's `bLBO` already has correct coordinates. GR's calendar currently ends 2026-12-31; as the feed is regularly updated we trust it, but warn when the end date is within 30 days.
- **Dual names:** apply `dual` mapping (`3711/3761`, `3713/3763`, `3716/3766`, `3718/3788`, `3646/3644`). `5912` stays plain.
- **Route 17 retime** per §7.
- **No new trips** are copied from GR-GTFS into AG: with the decisions in the discrepancies document, AG (or an operator feed) is the source for every route, and GR-GTFS Route 40 simply stays in the GR output (see above).

### 6.2 RABA (phase 1)

- Route 6447 "Gold Runner Rt 5": set `route_short_name = "Thruway 5"` (it is `5X` today; this is a Thruway-only route), keep route ID, color and long name.
- Add `trip_short_name` to its four trips by matching them to a small table in `thruway.toml` (direction + first stop + local departure time → 8501, 8504, 8514, 8517). If a trip doesn't match, leave it blank and warn. The table is the only hand-maintained data here.
- Warn when the calendar's last day is within 30 days (it currently ends 2027-04-30).

### 6.3 El Dorado Transit (phase 1)

- Route 18999: `route_short_name = "Thruway 20C"` (it was empty); keep color and long name.
- Add `trip_short_name` 3624 / 3647 by direction.
- Correct the Sacramento arrival 5:50 PM → 5:30 PM, **only if** it is still 5:50 PM (El Dorado intends to fix their feed; this becomes a no-op then).
- Holiday exceptions: **open question** (see §10); default is to leave them.

### 6.4 511-GTFS agency `AM` (phase 1)

- `AM:SF` (Emeryville–SF): set `route_short_name = "Thruway 99"` (it is `SF` today), long name and color per §4.1. Keep route ID and all trip IDs.
- For every `AM:SF` trip, find the AG trip with the same first stop, first departure (Eastern → Pacific) and service day, and copy its `trip_short_name` (66xx) into the 511 trip. Unmatched trips: leave blank and warn. Matched trips feed the thruway index so AG drops its duplicate.
- Delete `AM:Shuttle` (Route 20, Shuttle_Auburn): route, trips, stop_times, and now-unreferenced calendars, shapes and stops.
- Do not touch `AM:CC` (rail) or `CE:ACE`.
- The feed also covers non-Amtrak agencies; filter by `AM` agency/route only, and leave everything else byte-identical.

### 6.6 YARTS (phase 1)

- Routes 580 ("Merced HWY 140"), and the 15B/15C routes (Fresno HWY 41, HWY 120E/395): `route_short_name = "{existing} (Thruway {15A|15B|15C})"`. Keep color and long name. YARTS's other routes are untouched.
- Trip short names become `"{YARTS name} ({Thruway number})"`, YARTS first because it is the primary identity. Mapping (from the YARTS 140-n names): 140-2 → 8413, 140-3 → 8400, 140-4 → 8419, 140-5 → 8412, 140-6 → 8403, 140-7 → 8416. Example: `140-5 (8412)`. Trips with no Thruway number (140-1) keep their YARTS name. Matching is by YARTS trip short name, held in `thruway.toml`; unmatched trips are left alone and warned about.
- Winter 140 runs 10/1/2026–5/28/2027 and the 15B/15C trips are summer only and have expired, so this fixer must tolerate routes with no active trips. The mapping for 15B (8487–8494) and 15C (866x) is added only once their current-season trips are known.
- Keep YARTS's own calendar, including its holiday closures (11/26, 12/25, 1/1, 3/28).

### 6.5 Route 21 (CC 62xx buses)

They exist only in CC-PT; not in AG or IP. Add them as new Amtrak-feed trips from a small hand-maintained table in `thruway.toml` (stops, local times, days), flagged in a comment as "verified only for 6299". Use a new route `catenary-thruway-21`, and `catenary-` trip IDs. This is the only place new trips are synthesized besides the Surfliner bridge buses.

## 7. Dated overrides with expiry

A list of overrides, each with `valid_from`, `valid_to`, a source tag, and an `expect` precondition. Format sketch:

```toml
[[override]]
id = "ps-ept-4790"
trips = ["4790"]
valid_from = "2026-11-30"
valid_to   = "2027-04-30"
source     = "PS-EPT rev 11/16/26"
times_pacific = "OKJ 07:10 EMY 07:25 SFC 07:45 SJC 09:15 SNS 10:15 KGC 11:45 PRB 12:45 SLP 01:15"
```

Initial overrides (Pacific):
- **4790:** OKJ 7:10, EMY 7:25, SFC 7:45, SJC 9:15, SNS 10:15, KGC 11:45, PRB 12:45, SLP 1:15 PM.
- **4794:** OKJ 9:35, EMY 9:50, SFC 10:10, SJC 11:25, SNS 12:40 PM (later stops unchanged).
- **4770:** OKJ 10:00 PM, EMY 10:15 PM, SFC 10:35 PM (later stops unchanged).
- Window: from **2026-11-30** through the day before AG's own variant starts (**2027-04-30** for 4790/4794; **2027-05-01** for 4770). Implement by splitting AG's calendar variant for those dates, not by editing the May variant.
- AG's Tue/Wed/Sun 11/22–29 Thanksgiving-week variants are left alone.

Behavior at expiry: when `valid_to` passes or AG already has the override's times, the override is a no-op and logs "override X no longer needed". When AG changes in a way the `expect` precondition doesn't match (for example the base times are neither PS-RPT nor PS-EPT), skip and warn.

Also moves into this list: the Route 20 `3646/3644` short name, Route 5/40 fixes if we keep them as overrides, and the `LBO`/`UKH` fixes if easier as data.

## 8. Parsing PDFs/HTML

Not required for the initial release; every decision is implemented from feeds plus a few hand-maintained tables (Route 21, PS-EPT times, RABA trip numbers). If we later want drift detection, the best candidate is **GR-Web** (clean HTML tables): a standalone `check-gr-web` command that fetches the pages (note goldrunner.com is behind an AWS WAF bot challenge, so it may need a manual download) and diffs the times against our output. Prior art for PDFs: `/home/ethan/Projects/Transit/NorthAmerica/Connecticut/SLE/sle-gtfs` and https://github.com/heijul/pdf2gtfs. Not planned now.

## 9. Validation and tests

- **Unit tests** on small synthetic feeds for: Eastern↔Pacific conversion with 24h+ times, classification (including an unknown trip), dedupe, dual names, expiring overrides, idempotence (running a fixer twice equals running it once).
- **Regression tests** (extend `tests/amtrak_regression.rs`, same style as the existing ones), run against downloaded real feeds and skipped if not available:
  - every California Thruway trip in the output has a route short name or is on an explicit "unnumbered" list;
  - no AG-sourced Thruway trip has a stop time above 30:00 or non-monotonic times (catches Routes 5 and 40 regressions);
  - `LBO` is in `America/Los_Angeles` and in California;
  - 51 `AM:SF` trips have 66xx short names, and none of those numbers remain in AG;
  - `AM:Shuttle` is gone;
  - RABA 5 trips have 8501/8504/8514/8517; El Dorado trips have 3624/3647;
  - Route 17: 4790 leaves Oakland at 7:10 AM Pacific on every day from 2026-11-30 onward (from the override until 2027-04-30, then from AG's own May variant), and is untouched on 2026-11-22 to 2026-11-29.
- **Self-check output:** at the end of each run, print a report listing warnings (unmatched trips, no-op overrides, sources near expiry). The cron job should fail only on errors, not warnings.
- **Trip-ID stability test:** for each fixed feed, the set of kept `trip_id`s equals the input set minus the explicit removals.

## 10. Open questions

1. El Dorado's holiday exceptions: strip them (website says it runs on holidays) or keep?
2. Confirm that "Amtrak Thruway color" means AG's existing `CAE4F1` (text `000000`), not Amtrak's brand blue.
3. Whether to check on realtime coverage of Thruway trips in the existing GTFS-RT. Not needed to proceed (trip IDs don't change), but it affects whether we can later change IDs.

## 11. Rollout order

1. Refactor shared helpers out of `surfliner.rs`, add `feed.rs` and the config loader.
2. AG fixes that need no other feed: stops (`LBO`, `UKH`), classification and route creation, dual names, Route 40 times, Route 17 override. Update README.
3. GR strip (keeping and renaming Route 40).
4. Phase 1 fixers: 511 `AM`, RABA, El Dorado, plus the thruway index, then the AG dedupe.
5. Route 21 hand table.
6. Add the validation report and the regression tests; wire up `all`.

Each step should produce an output that diffs cleanly against the previous one so it can be reviewed in isolation.
