# Amtrak GTFS feed fixer

## Changes applied to the feed

This tool downloads Amtrak’s official GTFS feed and applies the following modifications:

* Fixes the following stops:
  * `LBO` (Los Baños Memorial Hospital bus stop)
    * Previously it was located at an incorrect position in Flin Flon, Manitoba
  * `EWR` (Newark Airport)
    * Previously it was located at the P4 parking garage of Newark Airport rather than at the railway station
* Completely removes all services operated by
  * `MARC` - MARC is removed because the [Maryland Transit Administration feed](https://www.mta.maryland.gov/developer-resources) should be used instead
  * `Via Rail Canada`
    * The Via Rail Canada Maple Leaf route only includes the Canadian half
    * Meanwhile, the Amtrak Maple Leaf route includes both halves
* Completely removes the following routes:
  * `Capitol Corridor`
    * Capitol Corridor is removed because the [511.org GTFS feed](https://511.org/open-data/transit) should be used instead
  * `Shore Line East` - You should use [`sle-gtfs`](https://github.com/ethanc8/sle-gtfs) instead, which converts it from PDF
    * The current Amtrak data is basically completely incorrect.
* Removes broken shapes
  * `California Zephyr` and `Floridian` have their shapes removed, as they are known to be incorrect
  * All shapes with more than 0.1° coordinate jump between consecutive points are removed
  * The broken shapes are just removed from the trips; we do not currently remove them from `shapes.txt`

## California Thruway routes

The Amtrak GTFS has no route numbers for California Thruway buses. `src/thruway/` assigns them (`Thruway 3`, `Thruway 20`, ...) and fixes the feeds that carry the authoritative version of some corridors. Corridors, owners, naming and dated overrides live in [`thruway.toml`](thruway.toml). The evidence behind each choice is in [`docs/llm-specs/california-thruway-discrepancies.md`](docs/llm-specs/california-thruway-discrepancies.md) and the design in [`docs/llm-specs/california-thruway-implementation.md`](docs/llm-specs/california-thruway-implementation.md).

Run with no arguments, the tool downloads the Amtrak feed and every operator feed, fixes them, and writes the fixed operator feeds to `thruway-out/` (directories and zips; downloads are kept in `thruway-downloads/`). Trip IDs are never changed.

| Feed | Downloaded from |
|---|---|
| Gold Runner | SJJPA, `https://d34tiw64n5z4oh.cloudfront.net/wp-content/uploads/GRGTFS.zip` |
| RABA | `https://gtfs.remix.com/redding_area_bus_authority.zip` |
| El Dorado Transit | Trillium, `https://data.trilliumtransit.com/gtfs/eldoradotransit-ca-us/eldoradotransit-ca-us.zip` |
| YARTS | Planeteria, `https://www.planeteria.com/gtfs/yosemite-ca-us/yosemite-ca-us-gtfs.zip` |
| 511.org (Capitol Corridor buses) | `https://api.511.org/transit/datafeeds?operator_id=RG`, which needs an API key in the `API_KEY_511` environment variable (a GitHub secret of the same name in the workflows). Without it this feed is skipped with a warning and the Capitol Corridor buses stay in the Amtrak output. |

Options: `--offline` (do not download operator feeds), `--skip-download` (reuse `./amtrak-gtfs`), `--out DIR`, `--downloads DIR`, and `--gr`, `--511`, `--raba`, `--eldorado`, `--yarts` with a local zip or directory instead of downloading. Warnings (unclassified trips, expiring service, overrides that no longer apply, a feed that is missing a route it should own) are printed at the end of the run. When an operator feed is missing what it should own, the matching Amtrak trips are kept.

## Potentially broken trip logging

Checks trips for departure after midnight in non-Eastern timezones.

If a trip departs at:
- 00:00~01:00 in Central Time
- 00:00~02:00 in Mountain Time
- 00:00~03:00 in Pacific Time
then it is flagged.

Flagged trips are only logged; nothing is done to them.

## Other notes

* Gold Runner (formerly San Joaquins) is no longer included in the official Amtrak GTFS timetable. Use the feed published by SJJPA, `https://d34tiw64n5z4oh.cloudfront.net/wp-content/uploads/GRGTFS.zip` (see [`f-9q9-sanjoaquins`](https://www.transit.land/feeds/f-9q9-sanjoaquins) on Transitland). The Trillium feed for the same agency is rail only and has no Thruway buses.

## TODO

* [ ] We need to understand how the realtime data for Maple Leaf interacts with the GTFS timetable.

## Usage

```bash
cargo run
```

Note that additional steps, such as running `pfaedle`, are recommended. See `.github/workflows/update.yml` for details. Pfaedle 

## Reproducible regression tests (without pfaedle)

Run `bash scripts/test-amtrak-no-pfaedle.sh` from any directory. The script runs
the fixer, which downloads the live official GTFS feed, applies corrections,
then runs the integration test and produces `amtrak-gtfs-tested-no-pfaedle.zip`.
No pfaedle installation or OSM download is necessary.

The GitHub Actions workflow `.github/workflows/test-without-pfaedle.yml`
runs on pull requests, pushes to main, manual dispatch, and reusable workflow
calls. It uploads the processed feed as a short-lived artifact.

### November 15–16, 2026 Los Angeles test

The integration test checks that the *processed* feed has active trips with:
- Train short name `2`, departing stop `LAX` at **22:00 PST on Sunday, November 15, 2026**.
- Train short name `1`, arriving at stop `LAX` at **05:35 PST on Monday, November 16, 2026**.

It interprets GTFS stop times relative to the Amtrak agency time zone
(`America/New_York`), checks calendar validity and `calendar_dates.txt`
exceptions, supports hour values over 24, and compares actual instants after
time-zone conversion using Jiff and its bundled IANA time-zone database.
The test is marked ignored for regular offline `cargo test` because it
requires a freshly processed GTFS feed; the script explicitly includes it.
The test intentionally fails if the published feed or corrected calendar does
not contain the requested services, rather than synthesizing departures.

### Sunset Limited service-calendar correction

The corrected feed assigns train short name `2` its regular departure days
of **Sunday, Wednesday, and Friday at 22:00 America/Los_Angeles**
(corresponding to Monday, Thursday, and Saturday on Amtrak's Eastern
GTFS service-date clock). Train short name `1` leaves
**New Orleans on Monday, Wednesday, and Saturday at 09:00 America/Chicago**.

The fixer creates separate calendar entries for these trips and adds
`calendar_dates.txt` service additions for the November 14 and 16, 2026
service dates to restore the missing trips shown around November 15–16.
These additions are written for the replacement service IDs only; the
source feed's unrelated calendar-date exceptions are preserved.

The integration test checks all three weekday departure examples for each
direction, in addition to train 1's 05:35 Los Angeles arrival on November 16.

### Pacific Surfliner regular rail timetable

The emergency rail/bus-bridge override remains limited to November 16–December
7, 2026. Beginning December 8, the fixer applies the regular rail timetable
effective November 1, 2026 (Pacific Surfliner publication 13327457052_A, revised
November 16), within the date coverage of the upstream Surfliner rail calendar.
All 27 daily train numbers are checked, including through trains 757, 765 and
777 northbound and 774, 786 and 794 southbound, which again serve San Luis Obispo,
Grover Beach, Guadalupe and Lompoc by rail.

Matching upstream trips are reused, retaining their trip IDs and shapes.
Missing variants are synthesized with private service calendars and incorrect
rail variants are disabled only on the corresponding service dates. The
numbered Amtrak Connection Routes 17 and 39 are outside this rail update.
The no-pfaedle regression suite validates the historical and regular timetables
separately.

### Coast Starlight rolling historical coverage

Coast Starlight trains 11 (Seattle to Los Angeles) and 14 (Los Angeles to
Seattle) run daily and continue into the next calendar day. The fixer
backfills the previous three Amtrak service dates when the official feed
starts today, using the earliest unambiguous timetable variant and private
service IDs. Service-date additions preserve stop times, later timetable
variants, and existing calendar-date additions or removals. The rolling
window is based on the current date in Amtrak's agency timezone
(`America/New_York`), rather than a fixed historical date.

The no-pfaedle regression suite checks exactly one active full-route trip
per direction on each of the previous three service dates and today,
including its overnight terminal arrival. The live check reports missing
or ambiguous service instead of silently accepting it. Offline tests
exercise the rolling window, variant selection, and exception preservation.
