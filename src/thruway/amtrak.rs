//! Amtrak GTFS side of the California Thruway fixes: classify buses into
//! corridors, give each corridor a route, drop trips other feeds own, and apply
//! dated retimes and stop fixes.

use super::config::{Config, Corridor, THRUWAY_COLOR, THRUWAY_TEXT_COLOR};
use crate::feed::{Feed, Result, Row, clock, seconds, set, value};
use jiff::{Span, civil::Date};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// What phase 1 learned from the operator feeds.
#[derive(Default, Debug)]
pub struct Index {
    /// Amtrak bus numbers (66xx) that are served by matched 511.org trips.
    pub dedupe_short_names: HashSet<String>,
}

const CA_MAX_LAT: f64 = 42.1;

/// Trip numbers are not unique nationally; a California Thruway bus is a bus
/// trip with a number that calls at a Pacific-timezone stop south of Oregon.
fn california_bus_trips(feed: &Feed, stops_of: &HashMap<String, Vec<String>>) -> Vec<usize> {
    let bus_routes: HashSet<&str> = feed
        .routes
        .rows
        .iter()
        .filter(|r| value(r, "route_type") == "3")
        .map(|r| value(r, "route_id"))
        .collect();
    let pacific: HashSet<&str> = feed
        .stops
        .rows
        .iter()
        .filter(|s| {
            value(s, "stop_timezone") == "America/Los_Angeles"
                && value(s, "stop_lat").parse::<f64>().is_ok_and(|lat| lat < CA_MAX_LAT)
        })
        .map(|s| value(s, "stop_id"))
        .collect();
    feed.trips
        .rows
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            bus_routes.contains(value(t, "route_id"))
                && !value(t, "route_id").starts_with("catenary-")
                && !value(t, "trip_short_name").is_empty()
                && stops_of
                    .get(value(t, "trip_id"))
                    .is_some_and(|s| s.iter().any(|id| pacific.contains(id.as_str())))
        })
        .map(|(i, _)| i)
        .collect()
}

fn classify<'a>(cfg: &'a Config, short_name: &str, trip_stops: &HashSet<&str>) -> Option<&'a Corridor> {
    let mut hits: Vec<&Corridor> = cfg
        .corridor
        .iter()
        .filter(|c| !c.stops.is_empty() && trip_stops.iter().all(|s| c.stops.iter().any(|x| x == s)))
        .collect();
    if hits.len() > 1 {
        let by_number: Vec<&Corridor> = hits
            .iter()
            .copied()
            .filter(|c| c.numbers.iter().any(|n| n == short_name))
            .collect();
        if by_number.len() == 1 {
            return Some(by_number[0]);
        }
        let smallest = hits.iter().map(|c| c.stops.len()).min().unwrap();
        hits.retain(|c| c.stops.len() == smallest);
    }
    if hits.len() == 1 {
        return Some(hits[0]);
    }
    cfg.corridor
        .iter()
        .find(|c| c.numbers.iter().any(|n| n == short_name))
}

fn is_dropped(cfg: &Config, short_name: &str) -> bool {
    if cfg.drop.numbers.iter().any(|n| n == short_name) {
        return true;
    }
    short_name
        .parse::<u32>()
        .is_ok_and(|n| cfg.drop.ranges.iter().any(|[lo, hi]| (*lo..=*hi).contains(&n)))
}

fn ymd(day: Date) -> String {
    day.strftime("%Y%m%d").to_string()
}

fn parse_ymd(s: &str) -> Option<Date> {
    if s.len() != 8 {
        return None;
    }
    Date::new(s[0..4].parse().ok()?, s[4..6].parse().ok()?, s[6..8].parse().ok()?).ok()
}

fn iso_to_ymd(s: &str) -> String {
    s.replace('-', "")
}

fn most_common(values: impl Iterator<Item = String>) -> String {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for v in values {
        *counts.entry(v).or_default() += 1;
    }
    counts.into_iter().max_by_key(|(_, n)| *n).map(|(v, _)| v).unwrap_or_default()
}

pub fn apply(
    root: &Path,
    cfg: &Config,
    provided: &HashSet<String>,
    index: &Index,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let mut feed = Feed::load(root)?;

    // Ordered stop list per trip.
    let mut stop_seq: HashMap<String, Vec<(u32, String)>> = HashMap::new();
    for r in &feed.times.rows {
        stop_seq
            .entry(value(r, "trip_id").to_owned())
            .or_default()
            .push((value(r, "stop_sequence").parse().unwrap_or(0), value(r, "stop_id").to_owned()));
    }
    let stops_of: HashMap<String, Vec<String>> = stop_seq
        .into_iter()
        .map(|(k, mut v)| {
            v.sort();
            (k, v.into_iter().map(|(_, s)| s).collect())
        })
        .collect();

    let ca = california_bus_trips(&feed, &stops_of);
    println!("Thruway: {} California bus trips in the Amtrak feed", ca.len());

    // MARK: classify, and decide which trips are removed
    let mut assignment: HashMap<usize, &Corridor> = HashMap::new(); // trip index -> corridor
    let mut remove: HashSet<String> = HashSet::new();
    let mut unmatched: BTreeMap<String, usize> = BTreeMap::new();
    for &i in &ca {
        let t = &feed.trips.rows[i];
        let short = value(t, "trip_short_name");
        let id = value(t, "trip_id");
        if is_dropped(cfg, short) {
            remove.insert(id.to_owned());
            continue;
        }
        let trip_stops: HashSet<&str> = stops_of[id].iter().map(String::as_str).collect();
        let Some(corridor) = classify(cfg, short, &trip_stops) else {
            *unmatched.entry(short.to_owned()).or_default() += 1;
            continue;
        };
        let owned_elsewhere = corridor.owner != "amtrak" && provided.contains(&corridor.owner);
        let duplicate = corridor.dedupe_against.as_ref().is_some_and(|feed_name| {
            provided.contains(feed_name) && index.dedupe_short_names.contains(short)
        });
        if owned_elsewhere || duplicate {
            remove.insert(id.to_owned());
        } else if corridor.owner != "amtrak" {
            warnings.push(format!(
                "Amtrak trip {short} stays in the Amtrak feed: corridor {} is owned by {} which was not provided",
                corridor.id, corridor.owner
            ));
            assignment.insert(i, corridor);
        } else {
            assignment.insert(i, corridor);
        }
    }
    if !unmatched.is_empty() {
        warnings.push(format!(
            "unclassified California bus trips left unnumbered: {}",
            unmatched.keys().cloned().collect::<Vec<_>>().join(", ")
        ));
    }

    // MARK: create routes and assign trips
    let routes_header = ["route_id", "agency_id", "route_short_name", "route_long_name", "route_type", "route_url", "route_color", "route_text_color"];
    for h in routes_header {
        feed.routes.ensure_column(h);
    }
    let route_by_id: HashMap<String, Row> = feed
        .routes
        .rows
        .iter()
        .map(|r| (value(r, "route_id").to_owned(), r.clone()))
        .collect();
    let mut per_corridor: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (&i, c) in &assignment {
        if !remove.contains(value(&feed.trips.rows[i], "trip_id")) {
            per_corridor.entry(c.id.as_str()).or_default().push(i);
        }
    }
    let mut touched_routes: HashSet<String> = HashSet::new();
    for (corridor_id, idxs) in &per_corridor {
        let corridor = cfg.corridor.iter().find(|c| c.id == *corridor_id).unwrap();
        let agency = most_common(idxs.iter().filter_map(|&i| {
            route_by_id.get(value(&feed.trips.rows[i], "route_id")).map(|r| value(r, "agency_id").to_owned())
        }));
        let url = idxs
            .iter()
            .find_map(|&i| route_by_id.get(value(&feed.trips.rows[i], "route_id")).map(|r| value(r, "route_url").to_owned()))
            .unwrap_or_default();
        let route_id = format!("catenary-thruway-{}", corridor.id);
        let mut route = Row::new();
        set(&mut route, "route_id", &route_id);
        set(&mut route, "agency_id", agency);
        set(&mut route, "route_short_name", corridor.short_name());
        set(&mut route, "route_long_name", &corridor.long_name);
        set(&mut route, "route_type", "3");
        set(&mut route, "route_url", url);
        set(&mut route, "route_color", THRUWAY_COLOR);
        set(&mut route, "route_text_color", THRUWAY_TEXT_COLOR);
        for &i in idxs {
            touched_routes.insert(value(&feed.trips.rows[i], "route_id").to_owned());
            set(&mut feed.trips.rows[i], "route_id", &route_id);
            let short = value(&feed.trips.rows[i], "trip_short_name").to_owned();
            if let Some(dual) = corridor.dual.get(&short) {
                set(&mut feed.trips.rows[i], "trip_short_name", dual);
            }
        }
        feed.routes.rows.push(route);
    }

    // MARK: buses built from published timetables (Route 21)
    let existing: HashSet<String> = ca.iter().map(|&i| value(&feed.trips.rows[i], "trip_short_name").to_owned()).collect();
    add_synthetic(&mut feed, cfg, &existing, warnings);

    // MARK: dated retimes
    let ca_ids: HashMap<String, usize> = ca.iter().map(|&i| (value(&feed.trips.rows[i], "trip_id").to_owned(), i)).collect();
    let _ = ca_ids;
    for rt in &cfg.retime {
        apply_retime(&mut feed, cfg, rt, &remove, warnings)?;
    }

    // MARK: stop fixes
    for fix in &cfg.stop_fix {
        match feed.stops.rows.iter_mut().find(|s| value(s, "stop_id") == fix.stop_id) {
            Some(stop) => {
                set(stop, "stop_lat", fix.lat);
                set(stop, "stop_lon", fix.lon);
            }
            None => warnings.push(format!("stop fix: stop {} not found", fix.stop_id)),
        }
    }

    // MARK: remove owned trips and clean up
    let removed_stops = feed.remove_trips(&remove);
    println!("Thruway: removed {} Amtrak trips owned by other feeds", remove.len());
    feed.gc(&touched_routes, &removed_stops);
    feed.save()?;
    Ok(())
}

// MARK: - Dated retimes

fn day_after(s: &str) -> String {
    ymd(parse_ymd(s).unwrap() + Span::new().days(1))
}
fn day_before(s: &str) -> String {
    ymd(parse_ymd(s).unwrap() - Span::new().days(1))
}

fn private_service(feed: &mut Feed, from: &str, to: &str, start: &str, end: &str) {
    let Some(mut cal) = feed.calendar.rows.iter().find(|r| value(r, "service_id") == from).cloned() else {
        return;
    };
    set(&mut cal, "service_id", to);
    set(&mut cal, "start_date", start);
    set(&mut cal, "end_date", end);
    feed.calendar.rows.push(cal);
    let exceptions: Vec<Row> = feed
        .dates
        .rows
        .iter()
        .filter(|r| value(r, "service_id") == from)
        .cloned()
        .collect();
    for mut e in exceptions {
        set(&mut e, "service_id", to);
        feed.dates.rows.push(e);
    }
}

fn apply_retime(
    feed: &mut Feed,
    cfg: &Config,
    rt: &super::config::Retime,
    removed: &HashSet<String>,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let _ = cfg;
    let window = (iso_to_ymd(&rt.valid_from), iso_to_ymd(&rt.valid_to));
    // Trips of this number that are on the California Thruway route for Route 17.
    let candidates: Vec<usize> = feed
        .trips
        .rows
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            value(t, "trip_short_name") == rt.trip
                && value(t, "route_id") == "catenary-thruway-17"
                && !removed.contains(value(t, "trip_id"))
        })
        .map(|(i, _)| i)
        .collect();
    if candidates.is_empty() {
        warnings.push(format!("retime {}: no matching trips found", rt.id));
        return Ok(());
    }
    let mut applied = 0;
    for i in candidates {
        let trip = feed.trips.rows[i].clone();
        let trip_id = value(&trip, "trip_id").to_owned();
        let service = value(&trip, "service_id").to_owned();
        let Some(cal) = feed.calendar.rows.iter().find(|r| value(r, "service_id") == service) else {
            continue;
        };
        let (cs, ce) = (value(cal, "start_date").to_owned(), value(cal, "end_date").to_owned());
        let (os, oe) = (cs.clone().max(window.0.clone()), ce.clone().min(window.1.clone()));
        if os > oe {
            continue;
        }
        // Work out the per-stop deltas from the existing times.
        let mut deltas: HashMap<usize, i64> = HashMap::new();
        for (ri, row) in feed.times.rows.iter().enumerate() {
            if value(row, "trip_id") != trip_id {
                continue;
            }
            let Some((_, from, to)) = rt.shifts.iter().find(|(stop, _, _)| stop == value(row, "stop_id")) else {
                continue;
            };
            let existing = seconds(if value(row, "departure_time").is_empty() {
                value(row, "arrival_time")
            } else {
                value(row, "departure_time")
            });
            let (Some(existing), Some(from), Some(to)) = (existing, seconds(from), seconds(to)) else {
                continue;
            };
            let pacific = (existing - 3 * 3600).rem_euclid(86400);
            if pacific == from {
                deltas.insert(ri, to - from);
            } else if pacific != to {
                warnings.push(format!(
                    "retime {} on trip {} ({}): {} is {} Pacific, expected {} or {}; skipping that stop",
                    rt.id, rt.trip, trip_id, value(row, "stop_id"), clock(pacific), clock(from), clock(to)
                ));
            }
        }
        if deltas.is_empty() {
            continue;
        }
        let shift_rows = |rows: &mut Vec<Row>, deltas: &HashMap<usize, i64>, only: Option<&HashSet<usize>>| {
            for (&ri, &d) in deltas {
                if only.is_some_and(|o| !o.contains(&ri)) {
                    continue;
                }
                for col in ["arrival_time", "departure_time"] {
                    if let Some(s) = seconds(value(&rows[ri], col)) {
                        set(&mut rows[ri], col, clock(s + d));
                    }
                }
            }
        };
        if (os.as_str(), oe.as_str()) == (cs.as_str(), ce.as_str()) {
            shift_rows(&mut feed.times.rows, &deltas, None);
            applied += 1;
            continue;
        }
        // The retimed window covers only part of this variant's calendar: give
        // the retimed days to a clone, keep the original for the rest.
        let clone_id = format!("{trip_id}-catenary-{}", rt.id);
        let clone_service = format!("catenary-{}-{service}", rt.id);
        private_service(feed, &service, &clone_service, &os, &oe);
        let mut clone = trip.clone();
        set(&mut clone, "trip_id", &clone_id);
        set(&mut clone, "service_id", &clone_service);
        let mut cloned_times: Vec<Row> = feed
            .times
            .rows
            .iter()
            .filter(|r| value(r, "trip_id") == trip_id)
            .cloned()
            .collect();
        let offsets: HashMap<usize, usize> = {
            let originals: Vec<usize> = feed
                .times
                .rows
                .iter()
                .enumerate()
                .filter(|(_, r)| value(r, "trip_id") == trip_id)
                .map(|(i, _)| i)
                .collect();
            originals.into_iter().enumerate().map(|(k, ri)| (ri, k)).collect()
        };
        let local: HashMap<usize, i64> = deltas.iter().map(|(ri, d)| (offsets[ri], *d)).collect();
        for r in cloned_times.iter_mut() {
            set(r, "trip_id", &clone_id);
        }
        shift_rows(&mut cloned_times, &local, None);
        feed.trips.rows.push(clone);
        feed.times.rows.extend(cloned_times);
        // Original keeps the days outside the window.
        let before = (cs < os).then(|| (cs.clone(), day_before(&os)));
        let after = (ce > oe).then(|| (day_after(&oe), ce.clone()));
        match (before, after) {
            (Some((a, b)), None) | (None, Some((a, b))) => {
                let id = format!("catenary-{}-orig-{trip_id}", rt.id);
                private_service(feed, &service, &id, &a, &b);
                set(&mut feed.trips.rows[i], "service_id", &id);
            }
            (Some((a, b)), Some((c, d))) => {
                let id = format!("catenary-{}-orig-{trip_id}", rt.id);
                private_service(feed, &service, &id, &a, &b);
                set(&mut feed.trips.rows[i], "service_id", &id);
                let tail_id = format!("{trip_id}-catenary-{}-tail", rt.id);
                let tail_service = format!("catenary-{}-tail-{trip_id}", rt.id);
                private_service(feed, &service, &tail_service, &c, &d);
                let mut tail = trip.clone();
                set(&mut tail, "trip_id", &tail_id);
                set(&mut tail, "service_id", &tail_service);
                let mut tail_times: Vec<Row> = feed
                    .times
                    .rows
                    .iter()
                    .filter(|r| value(r, "trip_id") == trip_id)
                    .cloned()
                    .collect();
                for r in tail_times.iter_mut() {
                    set(r, "trip_id", &tail_id);
                }
                feed.trips.rows.push(tail);
                feed.times.rows.extend(tail_times);
            }
            (None, None) => unreachable!("handled by the in-place branch"),
        }
        applied += 1;
    }
    if applied == 0 {
        println!("Thruway: retime {} is not needed (times already match or window passed)", rt.id);
    } else {
        println!("Thruway: retime {} applied to {applied} trip variant(s) ({})", rt.id, rt.source);
    }
    Ok(())
}

// MARK: - Buses built from timetables

const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
const DAY_COLUMNS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

struct Call {
    stop: String,
    seconds: i64, // Eastern, as in the Amtrak feed
    discharge_only: bool,
    rest_stop: bool,
}

fn parse_calls(spec: &str) -> Option<Vec<Call>> {
    spec.split_whitespace()
        .map(|entry| {
            let (stop, rest) = entry.split_once('@')?;
            let (flag, time) = match rest.chars().next()? {
                c @ ('D' | 'R') => (Some(c), &rest[1..]),
                _ => (None, rest),
            };
            let pacific = seconds(time)?;
            Some(Call {
                stop: stop.to_owned(),
                seconds: pacific + 3 * 3600,
                discharge_only: flag == Some('D'),
                rest_stop: flag == Some('R'),
            })
        })
        .collect()
}

fn add_synthetic(feed: &mut Feed, cfg: &Config, existing: &HashSet<String>, warnings: &mut Vec<String>) {
    if cfg.synthetic.is_empty() {
        return;
    }
    let today = ymd(
        jiff::tz::TimeZoneDatabase::bundled()
            .get("America/Los_Angeles")
            .map(|tz| tz.to_datetime(jiff::Timestamp::now()).date())
            .unwrap_or_else(|_| jiff::civil::date(2026, 1, 1)),
    );
    // The same vehicles run Route 17, so the buses are scheduled through the end of its service.
    let route17_services: HashSet<&str> = feed
        .trips
        .rows
        .iter()
        .filter(|t| value(t, "route_id") == "catenary-thruway-17")
        .map(|t| value(t, "service_id"))
        .collect();
    let end = feed
        .calendar
        .rows
        .iter()
        .filter(|c| route17_services.contains(value(c, "service_id")))
        .map(|c| value(c, "end_date").to_owned())
        .max()
        .unwrap_or_default();
    if end.is_empty() || end < today {
        warnings.push("Route 21: cannot determine an end date from Route 17; not adding the Route 21 buses".into());
        return;
    }
    let agency = feed
        .routes
        .rows
        .iter()
        .find(|r| value(r, "route_id") == "catenary-thruway-17")
        .map(|r| value(r, "agency_id").to_owned())
        .unwrap_or_default();
    let known_stops: HashSet<String> = feed.stops.rows.iter().map(|s| value(s, "stop_id").to_owned()).collect();

    let mut added = 0;
    for bus in &cfg.synthetic {
        let Some(corridor) = cfg.corridor.iter().find(|c| c.id == bus.corridor) else {
            warnings.push(format!("synthetic bus {}: unknown corridor {}", bus.number, bus.corridor));
            continue;
        };
        if existing.contains(&bus.number) {
            println!("Thruway: bus {} is now in the Amtrak feed; not building it", bus.number);
            continue;
        }
        let Some(calls) = parse_calls(&bus.calls) else {
            warnings.push(format!("synthetic bus {}: cannot parse its calls", bus.number));
            continue;
        };
        if let Some(missing) = calls.iter().find(|c| !known_stops.contains(&c.stop)) {
            warnings.push(format!("synthetic bus {}: stop {} is not in the Amtrak feed; skipped", bus.number, missing.stop));
            continue;
        }
        // Route, created on first use.
        let route_id = format!("catenary-thruway-{}", corridor.id);
        if !feed.routes.rows.iter().any(|r| value(r, "route_id") == route_id) {
            let mut route = Row::new();
            set(&mut route, "route_id", &route_id);
            set(&mut route, "agency_id", &agency);
            set(&mut route, "route_short_name", corridor.short_name());
            set(&mut route, "route_long_name", &corridor.long_name);
            set(&mut route, "route_type", "3");
            set(&mut route, "route_color", THRUWAY_COLOR);
            set(&mut route, "route_text_color", THRUWAY_TEXT_COLOR);
            feed.routes.rows.push(route);
        }
        // Service for this day pattern.
        let service_id = format!("catenary-thruway-{}-{}", corridor.id, bus.days.join("-"));
        if !feed.calendar.rows.iter().any(|c| value(c, "service_id") == service_id) {
            let mut cal = Row::new();
            set(&mut cal, "service_id", &service_id);
            for (day, column) in DAYS.iter().zip(DAY_COLUMNS) {
                set(&mut cal, column, if bus.days.iter().any(|d| d == day) { "1" } else { "0" });
            }
            set(&mut cal, "start_date", &today);
            set(&mut cal, "end_date", &end);
            feed.calendar.rows.push(cal);
        }
        let trip_id = format!("catenary-thruway-{}-{}", corridor.id, bus.number);
        feed.trips.rows.retain(|t| value(t, "trip_id") != trip_id);
        feed.times.rows.retain(|t| value(t, "trip_id") != trip_id);
        let mut trip = Row::new();
        set(&mut trip, "route_id", &route_id);
        set(&mut trip, "service_id", &service_id);
        set(&mut trip, "trip_id", &trip_id);
        set(&mut trip, "trip_short_name", &bus.number);
        set(&mut trip, "trip_headsign", &bus.headsign);
        set(&mut trip, "direction_id", bus.direction);
        feed.trips.rows.push(trip);
        for (i, call) in calls.iter().enumerate() {
            let mut st = Row::new();
            set(&mut st, "trip_id", &trip_id);
            set(&mut st, "arrival_time", clock(call.seconds));
            set(&mut st, "departure_time", clock(call.seconds));
            set(&mut st, "stop_id", &call.stop);
            set(&mut st, "stop_sequence", i + 1);
            set(&mut st, "pickup_type", if call.discharge_only { "1" } else { "0" });
            set(&mut st, "drop_off_type", if call.rest_stop { "1" } else { "0" });
            set(&mut st, "timepoint", "1");
            feed.times.rows.push(st);
        }
        added += 1;
    }
    for col in ["trip_headsign", "direction_id"] {
        feed.trips.ensure_column(col);
    }
    for col in ["pickup_type", "drop_off_type", "timepoint"] {
        feed.times.ensure_column(col);
    }
    println!("Thruway: built {added} Route 21 bus trips from the Capitol Corridor timetable");
}
