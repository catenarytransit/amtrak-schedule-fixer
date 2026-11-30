//! Operator feeds that carry the authoritative version of some corridors:
//! RABA (Route 5), El Dorado Transit (Route 20C), YARTS (Route 15) and the
//! 511.org `AM` Capitol Corridor buses (Route 99). Trip IDs never change.

use super::amtrak::Index;
use super::config::{Config, THRUWAY_COLOR, THRUWAY_TEXT_COLOR};
use crate::feed::{Feed, Result, Row, clock, field, replace_field, rewrite, scan, seconds, set, value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

fn route_matches(spec_route_id: &str, spec_long_name: &str, route: &Row) -> bool {
    (!spec_route_id.is_empty() && value(route, "route_id") == spec_route_id)
        || (!spec_long_name.is_empty() && value(route, "route_long_name") == spec_long_name)
}

fn thruway_short_name(existing: &str, route: &str, append: bool) -> String {
    if existing.contains("Thruway") {
        return existing.to_owned(); // already fixed
    }
    if append && !existing.is_empty() {
        format!("{existing} (Thruway {route})")
    } else {
        format!("Thruway {route}")
    }
}

/// RABA, El Dorado Transit and YARTS (small feeds).
/// Returns false if a route this feed is supposed to own is missing or has no trips (summer
/// YARTS routes legitimately have none), in which case the Amtrak trips must be kept.
pub fn fix_small(feed_name: &str, root: &Path, cfg: &Config, warnings: &mut Vec<String>) -> Result<bool> {
    let mut feed = Feed::load(root)?;
    let mut touched_route_ids: HashSet<String> = HashSet::new();
    for spec in cfg.operator_route.iter().filter(|s| s.feed == feed_name) {
        let mut found = false;
        for route in feed.routes.rows.iter_mut().filter(|r| route_matches(&spec.route_id, &spec.long_name, r)) {
            found = true;
            let short = thruway_short_name(value(route, "route_short_name"), &spec.route, spec.append);
            set(route, "route_short_name", short);
            touched_route_ids.insert(value(route, "route_id").to_owned());
        }
        if !found {
            warnings.push(format!("{feed_name}: route {}{} not found", spec.route_id, spec.long_name));
        }
    }

    // First departure of each trip, "HH:MM".
    let mut first: HashMap<String, (u32, String)> = HashMap::new();
    let mut last: HashMap<String, (u32, usize)> = HashMap::new();
    for (i, r) in feed.times.rows.iter().enumerate() {
        let seq: u32 = value(r, "stop_sequence").parse().unwrap_or(0);
        let id = value(r, "trip_id").to_owned();
        let dep = value(r, "departure_time");
        let dep = if dep.is_empty() { value(r, "arrival_time") } else { dep };
        if first.get(&id).is_none_or(|(s, _)| seq < *s) {
            first.insert(id.clone(), (seq, dep.chars().take(5).collect()));
        }
        if last.get(&id).is_none_or(|(s, _)| seq > *s) {
            last.insert(id, (seq, i));
        }
    }

    feed.trips.ensure_column("trip_short_name");
    for spec in cfg.trip_name.iter().filter(|s| s.feed == feed_name) {
        let mut hit = 0;
        for trip in feed.trips.rows.iter_mut().filter(|t| value(t, "route_id") == spec.route_id) {
            if first.get(value(trip, "trip_id")).is_some_and(|(_, dep)| *dep == spec.departure) {
                set(trip, "trip_short_name", &spec.name);
                hit += 1;
            }
        }
        if hit == 0 {
            warnings.push(format!("{feed_name}: no trip on route {} departs {} (for {})", spec.route_id, spec.departure, spec.name));
        }
    }
    feed.trips.ensure_column("trip_short_name");

    // YARTS: "{YARTS name} ({Thruway number})", winter service only.
    if feed_name == "yarts" {
        let service_names: HashMap<String, String> = feed
            .calendar
            .rows
            .iter()
            .map(|c| (value(c, "service_id").to_owned(), value(c, "service_name").to_owned()))
            .collect();
        for spec in &cfg.yarts_trip {
            for trip in feed.trips.rows.iter_mut().filter(|t| value(t, "trip_short_name") == spec.name) {
                let svc = service_names.get(value(trip, "service_id")).cloned().unwrap_or_default();
                if svc.contains(&spec.service_contains) {
                    set(trip, "trip_short_name", format!("{} ({})", spec.name, spec.thruway));
                }
            }
        }
    }

    // Small timetable corrections, applied only while the feed still has the old time.
    for fix in cfg.operator_fix.iter().filter(|f| f.feed == feed_name) {
        let trip_ids: Vec<String> = feed
            .trips
            .rows
            .iter()
            .filter(|t| value(t, "route_id") == fix.route_id)
            .map(|t| value(t, "trip_id").to_owned())
            .collect();
        let mut changed = 0;
        for id in trip_ids {
            let Some(&(_, ri)) = last.get(&id) else { continue };
            let row = &mut feed.times.rows[ri];
            if value(row, "arrival_time") == fix.last_stop_from || value(row, "departure_time") == fix.last_stop_from {
                set(row, "arrival_time", &fix.last_stop_to);
                set(row, "departure_time", &fix.last_stop_to);
                changed += 1;
            }
        }
        if changed == 0 {
            println!("Thruway: {feed_name} fix {} -> {} is not needed", fix.last_stop_from, fix.last_stop_to);
        }
    }

    // Warn if the service for a Thruway route ends soon.
    let soon = crate::feed::today_plus(30);
    let end_by_service: HashMap<&str, &str> = feed
        .calendar
        .rows
        .iter()
        .map(|c| (value(c, "service_id"), value(c, "end_date")))
        .collect();
    for route in &touched_route_ids {
        let ends: Vec<&str> = feed
            .trips
            .rows
            .iter()
            .filter(|t| value(t, "route_id") == route)
            .filter_map(|t| end_by_service.get(value(t, "service_id")).copied())
            .collect();
        if let Some(latest) = ends.iter().max() {
            if *latest < soon.as_str() {
                warnings.push(format!("{feed_name}: service for route {route} ends {latest}"));
            }
        } else if feed_name != "yarts" {
            warnings.push(format!("{feed_name}: route {route} has no scheduled trips"));
        }
    }
    let owns_trips = cfg
        .operator_route
        .iter()
        .filter(|s| s.feed == feed_name && !s.append)
        .all(|s| {
            feed.routes
                .rows
                .iter()
                .filter(|r| route_matches(&s.route_id, &s.long_name, r))
                .any(|r| feed.trips.rows.iter().any(|t| value(t, "route_id") == value(r, "route_id")))
        })
        && feed.routes.rows.iter().any(|r| value(r, "route_short_name").contains("Thruway"));
    if !owns_trips {
        warnings.push(format!("{feed_name}: expected Thruway route(s) missing or without trips; keeping the Amtrak trips"));
    }
    feed.save()?;
    Ok(owns_trips)
}

// MARK: - 511.org

fn weekdays(row: &Row) -> [bool; 7] {
    ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"].map(|d| value(row, d) == "1")
}

/// Fix the 511.org `AM` buses, streaming (the feed has 3M stop times). Matches
/// each Emeryville–San Francisco trip to the Amtrak bus number using `amtrak_root`.
pub fn fix_511(root: &Path, amtrak_root: &Path, cfg: &Config, warnings: &mut Vec<String>) -> Result<Index> {
    let specs: Vec<_> = cfg.operator_route.iter().filter(|s| s.feed == "511").collect();
    let removed_routes: HashSet<String> = cfg
        .remove_route
        .iter()
        .filter(|r| r.feed == "511")
        .map(|r| r.route_id.clone())
        .collect();

    // routes.txt
    rewrite(&root.join("routes.txt"), |h, rec| {
        let id = field(h, &rec, "route_id").to_owned();
        if removed_routes.contains(&id) {
            return None;
        }
        let Some(spec) = specs.iter().find(|s| s.route_id == id) else {
            return Some(rec);
        };
        let short = thruway_short_name(field(h, &rec, "route_short_name"), &spec.route, spec.append);
        let mut rec = replace_field(h, &rec, "route_short_name", &short);
        if spec.restyle {
            if let Some(c) = cfg.corridor_by_route(&spec.route) {
                rec = replace_field(h, &rec, "route_long_name", &c.long_name);
            }
            rec = replace_field(h, &rec, "route_color", THRUWAY_COLOR);
            rec = replace_field(h, &rec, "route_text_color", THRUWAY_TEXT_COLOR);
        }
        Some(rec)
    })?;
    for file in ["route_attributes.txt", "directions.txt"] {
        rewrite(&root.join(file), |h, rec| {
            (!removed_routes.contains(field(h, &rec, "route_id"))).then_some(rec)
        })?;
    }

    // trips.txt: find removed and Thruway trips.
    let sf_routes: HashSet<String> = specs.iter().map(|s| s.route_id.clone()).collect();
    let mut removed_trips: HashSet<String> = HashSet::new();
    let mut removed_services: HashSet<String> = HashSet::new();
    let mut removed_shapes: HashSet<String> = HashSet::new();
    let mut sf_trips: HashMap<String, String> = HashMap::new(); // trip_id -> service_id
    scan(&root.join("trips.txt"), |h, rec| {
        let route = field(h, rec, "route_id");
        let id = field(h, rec, "trip_id").to_owned();
        if removed_routes.contains(route) {
            removed_trips.insert(id);
            removed_services.insert(field(h, rec, "service_id").to_owned());
            removed_shapes.insert(field(h, rec, "shape_id").to_owned());
        } else if sf_routes.contains(route) {
            sf_trips.insert(id, field(h, rec, "service_id").to_owned());
        }
    })?;

    // stop_times.txt: capture first stops, drop removed trips, remember stop use.
    let mut first_stop: HashMap<String, (u32, String, String)> = HashMap::new();
    let mut removed_stops: HashSet<String> = HashSet::new();
    let mut used_stops: HashSet<String> = HashSet::new();
    rewrite(&root.join("stop_times.txt"), |h, rec| {
        let trip = field(h, &rec, "trip_id");
        let stop = field(h, &rec, "stop_id").to_owned();
        if removed_trips.contains(trip) {
            removed_stops.insert(stop);
            return None;
        }
        used_stops.insert(stop.clone());
        if sf_trips.contains_key(trip) {
            let seq: u32 = field(h, &rec, "stop_sequence").parse().unwrap_or(u32::MAX);
            let dep = field(h, &rec, "departure_time").to_owned();
            if first_stop.get(trip).is_none_or(|(s, _, _)| seq < *s) {
                first_stop.insert(trip.to_owned(), (seq, stop, dep));
            }
        }
        Some(rec)
    })?;

    // Stop names, 511 calendars.
    let mut names: HashMap<String, String> = HashMap::new();
    scan(&root.join("stops.txt"), |h, rec| {
        names.insert(field(h, rec, "stop_id").to_owned(), field(h, rec, "stop_name").to_owned());
    })?;
    let mut calendars: HashMap<String, Row> = HashMap::new();
    scan(&root.join("calendar.txt"), |h, rec| {
        let mut row = Row::new();
        for (k, v) in h.iter().zip(rec.iter()) {
            row.insert(k.to_owned(), v.to_owned());
        }
        let id = value(&row, "service_id").to_owned();
        if sf_trips.values().any(|s| *s == id) {
            calendars.insert(id, row);
        }
    })?;

    // Amtrak side: Emeryville <-> San Francisco bus numbers.
    let ag = Feed::load(amtrak_root)?;
    let ag_cal: HashMap<&str, &Row> = ag.calendar.rows.iter().map(|c| (value(c, "service_id"), c)).collect();
    let mut ag_stops: HashMap<&str, Vec<(u32, &str, &str)>> = HashMap::new();
    for r in &ag.times.rows {
        ag_stops.entry(value(r, "trip_id")).or_default().push((
            value(r, "stop_sequence").parse().unwrap_or(0),
            value(r, "stop_id"),
            value(r, "departure_time"),
        ));
    }
    struct AgBus<'a> {
        short: &'a str,
        first: &'a str,
        dep: i64,
        days: [bool; 7],
    }
    let mut ag_buses: Vec<AgBus> = vec![];
    for t in &ag.trips.rows {
        let Some(list) = ag_stops.get(value(t, "trip_id")) else { continue };
        let mut list = list.clone();
        list.sort();
        if list.len() != 2 || !list.iter().all(|(_, s, _)| *s == "EMY" || *s == "SFC") || value(t, "trip_short_name").is_empty() {
            continue;
        }
        let Some(cal) = ag_cal.get(value(t, "service_id")) else { continue };
        let Some(dep) = seconds(list[0].2) else { continue };
        ag_buses.push(AgBus { short: value(t, "trip_short_name"), first: list[0].1, dep: dep.rem_euclid(86400), days: weekdays(cal) });
    }

    let mut numbers: HashMap<String, String> = HashMap::new(); // 511 trip id -> bus number
    let mut matched_short_names: HashSet<String> = HashSet::new();
    for (trip, service) in &sf_trips {
        let Some((_, stop, dep)) = first_stop.get(trip) else { continue };
        let name = names.get(stop).map(String::as_str).unwrap_or("");
        let first = if name.starts_with("Emeryville") {
            "EMY"
        } else if name.starts_with("San Francisco") {
            "SFC"
        } else {
            continue; // e.g. the Route 20 style shuttle trips
        };
        let (Some(dep), Some(cal)) = (seconds(dep), calendars.get(service)) else { continue };
        let days = weekdays(cal);
        let dep = (dep + 3 * 3600).rem_euclid(86400);
        let mut cands: Vec<&AgBus> = ag_buses
            .iter()
            .filter(|b| b.first == first && b.dep == dep && b.days.iter().zip(days.iter()).any(|(a, b)| *a && *b))
            .collect();
        if cands.len() > 1 {
            // Prefer the Amtrak bus whose days of the week are closest to the 511 service.
            let distance = |b: &AgBus| b.days.iter().zip(days.iter()).filter(|(a, b)| a != b).count();
            let best = cands.iter().map(|b| distance(b)).min().unwrap();
            cands.retain(|b| distance(b) == best);
        }
        let mut shorts: Vec<&str> = cands.iter().map(|b| b.short).collect::<HashSet<_>>().into_iter().collect();
        // The Capitol Corridor number (66xx) goes first when one bus carries two numbers.
        shorts.sort_by_key(|s| (!s.starts_with("66"), *s));
        match shorts.len() {
            0 => warnings.push(format!("511 trip {trip} ({first} {}) matches no Amtrak bus", clock(dep))),
            n => {
                if n > 1 {
                    warnings.push(format!(
                        "511 trip {trip} ({first} {}) matches Amtrak buses {shorts:?} with identical times and days; using the dual name",
                        clock(dep)
                    ));
                }
                numbers.insert(trip.clone(), shorts.join("/"));
                matched_short_names.extend(shorts.iter().map(|s| s.to_string()));
            }
        }
    }
    println!(
        "Thruway: matched {} of {} 511 Capitol Corridor bus trips to Amtrak bus numbers",
        numbers.len(),
        sf_trips.len()
    );

    // trips.txt: drop removed, add bus numbers.
    let mut used_services: HashSet<String> = HashSet::new();
    let mut used_shapes: HashSet<String> = HashSet::new();
    let path = root.join("trips.txt");
    rewrite(&path, |h, rec| {
        let id = field(h, &rec, "trip_id");
        if removed_trips.contains(id) {
            return None;
        }
        used_services.insert(field(h, &rec, "service_id").to_owned());
        used_shapes.insert(field(h, &rec, "shape_id").to_owned());
        match numbers.get(id) {
            Some(n) => Some(replace_field(h, &rec, "trip_short_name", n)),
            None => Some(rec),
        }
    })?;

    // Orphans left behind by the deleted route.
    let drop_services: HashSet<&String> = removed_services.iter().filter(|s| !used_services.contains(*s)).collect();
    for file in ["calendar.txt", "calendar_dates.txt", "calendar_attributes.txt"] {
        rewrite(&root.join(file), |h, rec| (!drop_services.contains(&field(h, &rec, "service_id").to_owned())).then_some(rec))?;
    }
    let drop_shapes: HashSet<&String> = removed_shapes.iter().filter(|s| !s.is_empty() && !used_shapes.contains(*s)).collect();
    rewrite(&root.join("shapes.txt"), |h, rec| (!drop_shapes.contains(&field(h, &rec, "shape_id").to_owned())).then_some(rec))?;
    let mut parents: HashSet<String> = HashSet::new();
    scan(&root.join("stops.txt"), |h, rec| {
        let p = field(h, rec, "parent_station");
        if !p.is_empty() {
            parents.insert(p.to_owned());
        }
    })?;
    rewrite(&root.join("stops.txt"), |h, rec| {
        let id = field(h, &rec, "stop_id");
        (!(removed_stops.contains(id) && !used_stops.contains(id) && !parents.contains(id))).then_some(rec)
    })?;
    println!(
        "Thruway: 511: removed {} trips from {} route(s)",
        removed_trips.len(),
        removed_routes.len()
    );
    Ok(Index { dedupe_short_names: matched_short_names })
}
