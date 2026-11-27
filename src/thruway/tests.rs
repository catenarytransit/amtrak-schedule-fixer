//! Unit tests on tiny synthetic feeds. Live-feed checks live in tests/.

use super::{amtrak, config, operators};
use crate::feed::{Feed, Row, Table, set, value};
use std::{collections::HashSet, path::PathBuf};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("thruway-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn row(pairs: &[(&str, &str)]) -> Row {
    let mut r = Row::new();
    for (k, v) in pairs {
        set(&mut r, k, v);
    }
    r
}

fn table(headers: &[&str], rows: Vec<Row>) -> Table {
    let mut t = Table::new(headers);
    t.rows = rows;
    t
}

/// A small Amtrak-like feed: one bus agency route, the given trips as
/// (trip_id, short name, service, [(stop, "HH:MM:SS")]), and the given calendars.
fn amtrak_feed(dir: &PathBuf, trips: &[(&str, &str, &str, &[(&str, &str)])], calendars: &[(&str, &str, &str)]) {
    let mut feed = Feed::load(dir).unwrap();
    feed.agency = table(&["agency_id", "agency_name", "agency_timezone"], vec![row(&[("agency_id", "A"), ("agency_name", "Bus"), ("agency_timezone", "America/New_York")])]);
    feed.routes = table(
        &["route_id", "agency_id", "route_short_name", "route_long_name", "route_type", "route_url", "route_color", "route_text_color"],
        vec![row(&[("route_id", "R"), ("agency_id", "A"), ("route_long_name", "Thruway"), ("route_type", "3")])],
    );
    let mut stops = vec![];
    for (id, lat) in [("EMY", "37.8"), ("SFC", "37.78"), ("SAC", "38.58"), ("RSV", "38.75"), ("OKJ", "37.8"), ("SJC", "37.3"), ("GLY", "37.0"), ("SLP", "35.3"), ("SLO", "35.28"), ("SBU", "34.4"), ("SBA", "34.42"), ("LAX", "34.05"), ("SNS", "36.7"), ("KGC", "36.2"), ("PRB", "35.6"), ("GVB", "35.1"), ("SAT", "34.9"), ("OXN", "34.2"), ("WES", "34.07")] {
        stops.push(row(&[("stop_id", id), ("stop_lat", lat), ("stop_lon", "-122.0"), ("stop_timezone", "America/Los_Angeles")]));
    }
    feed.stops = table(&["stop_id", "stop_lat", "stop_lon", "stop_timezone"], stops);
    feed.trips = table(&["route_id", "service_id", "trip_id", "trip_short_name"], vec![]);
    feed.times = table(&["trip_id", "arrival_time", "departure_time", "stop_id", "stop_sequence"], vec![]);
    for (id, short, service, calls) in trips {
        feed.trips.rows.push(row(&[("route_id", "R"), ("service_id", service), ("trip_id", id), ("trip_short_name", short)]));
        for (i, (stop, time)) in calls.iter().enumerate() {
            feed.times.rows.push(row(&[("trip_id", id), ("arrival_time", time), ("departure_time", time), ("stop_id", stop), ("stop_sequence", &i.to_string())]));
        }
    }
    feed.calendar = table(
        &["service_id", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "start_date", "end_date"],
        calendars
            .iter()
            .map(|(id, start, end)| {
                row(&[("service_id", id), ("monday", "1"), ("tuesday", "1"), ("wednesday", "1"), ("thursday", "1"), ("friday", "1"), ("saturday", "1"), ("sunday", "1"), ("start_date", start), ("end_date", end)])
            })
            .collect(),
    );
    feed.save().unwrap();
}

fn time_of(feed: &Feed, trip: &str, stop: &str) -> String {
    feed.times
        .rows
        .iter()
        .find(|r| value(r, "trip_id") == trip && value(r, "stop_id") == stop)
        .map(|r| value(r, "departure_time").to_owned())
        .unwrap()
}

fn run(dir: &PathBuf, provided: &[&str], index: &amtrak::Index) -> Vec<String> {
    let mut warnings = vec![];
    let provided: HashSet<String> = provided.iter().map(|s| s.to_string()).collect();
    amtrak::apply(dir, &config::load(), &provided, index, &mut warnings).unwrap();
    warnings
}

#[test]
fn trips_get_a_numbered_thruway_route_and_dual_names() {
    let dir = temp("classify");
    amtrak_feed(
        &dir,
        &[
            ("t1", "6610", "S", &[("SFC", "10:30:00"), ("EMY", "11:00:00")]),
            ("t2", "3711", "S", &[("SAC", "10:00:00"), ("RSV", "10:30:00")]),
            ("t3", "3646", "S", &[("SAC", "23:50:00"), ("RSV", "24:20:00")]),
        ],
        &[("S", "20261101", "20271101")],
    );
    run(&dir, &[], &amtrak::Index::default());
    let feed = Feed::load(&dir).unwrap();
    let route_of = |trip: &str| {
        let t = feed.trips.rows.iter().find(|t| value(t, "trip_id") == trip).unwrap();
        let r = feed.routes.rows.iter().find(|r| value(r, "route_id") == value(t, "route_id")).unwrap();
        (value(r, "route_short_name").to_owned(), value(t, "trip_short_name").to_owned(), value(r, "route_color").to_owned())
    };
    assert_eq!(route_of("t1"), ("Thruway 99".into(), "6610".into(), "CAE4F1".into()));
    assert_eq!(route_of("t2"), ("Thruway 3".into(), "3711/3761".into(), "CAE4F1".into()));
    assert_eq!(route_of("t3"), ("Thruway 20".into(), "3646/3644".into(), "CAE4F1".into()));
    // The original per-operator route is unused and removed.
    assert!(!feed.routes.rows.iter().any(|r| value(r, "route_id") == "R"));
}

#[test]
fn buses_served_by_511_are_removed_only_when_511_is_provided() {
    let build = |name| {
        let dir = temp(name);
        amtrak_feed(
            &dir,
            &[("t1", "6624", "S", &[("SFC", "10:00:00"), ("EMY", "10:30:00")]), ("t2", "6610", "S", &[("SFC", "10:30:00"), ("EMY", "11:00:00")])],
            &[("S", "20261101", "20271101")],
        );
        dir
    };
    let index = amtrak::Index { dedupe_short_names: ["6624".to_string()].into() };
    let without = build("dedupe-a");
    run(&without, &[], &index);
    assert_eq!(Feed::load(&without).unwrap().trips.rows.len(), 2);
    let with = build("dedupe-b");
    run(&with, &["511"], &index);
    let feed = Feed::load(&with).unwrap();
    assert_eq!(feed.trips.rows.len(), 1);
    assert_eq!(value(&feed.trips.rows[0], "trip_short_name"), "6610");
}

#[test]
fn route_17_retime_splits_a_variant_that_straddles_the_window_and_is_idempotent() {
    let dir = temp("retime");
    // 4770 regular: Oakland 9:55 PM Pacific = 0:55 Eastern the next service day.
    amtrak_feed(
        &dir,
        &[
            ("a", "4770", "V1", &[("OKJ", "00:55:00"), ("EMY", "01:10:00"), ("SFC", "01:30:00"), ("SJC", "02:35:00")]),
            ("b", "4790", "V2", &[("OKJ", "09:45:00"), ("EMY", "10:00:00"), ("SFC", "10:20:00"), ("SJC", "11:45:00")]),
        ],
        &[("V1", "20261123", "20270501"), ("V2", "20261130", "20270430")],
    );
    // Classification needs these trips on the Route 17 corridor.
    let cfg_stops = ["OKJ", "EMY", "SFC", "SJC"];
    assert!(config::load().corridor_by_route("17").unwrap().stops.iter().any(|s| cfg_stops.contains(&s.as_str())));
    run(&dir, &[], &amtrak::Index::default());
    let feed = Feed::load(&dir).unwrap();
    // Variant straddling the window start is split: original keeps 11/23-11/29.
    assert_eq!(time_of(&feed, "a", "OKJ"), "00:55:00");
    assert_eq!(time_of(&feed, "a-catenary-ps-ept-4770", "OKJ"), "01:00:00");
    assert_eq!(time_of(&feed, "a-catenary-ps-ept-4770", "SJC"), "02:35:00"); // unchanged stop
    let service = |trip: &str| {
        let t = feed.trips.rows.iter().find(|t| value(t, "trip_id") == trip).unwrap();
        let c = feed.calendar.rows.iter().find(|c| value(c, "service_id") == value(t, "service_id")).unwrap();
        (value(c, "start_date").to_owned(), value(c, "end_date").to_owned())
    };
    assert_eq!(service("a"), ("20261123".into(), "20261129".into()));
    assert_eq!(service("a-catenary-ps-ept-4770"), ("20261130".into(), "20270501".into()));
    // A variant entirely inside the window is retimed in place.
    assert_eq!(time_of(&feed, "b", "OKJ"), "10:10:00");
    assert_eq!(time_of(&feed, "b", "SJC"), "12:15:00");
    // Running again changes nothing (times already match the retime).
    let before = (feed.trips.rows.len(), feed.times.rows.len());
    run(&dir, &[], &amtrak::Index::default());
    let again = Feed::load(&dir).unwrap();
    assert_eq!(before.0, again.trips.rows.len());
    assert_eq!(time_of(&again, "b", "OKJ"), "10:10:00");
}

#[test]
fn operator_route_names() {
    assert_eq!(operators_short("", "20C", false), "Thruway 20C");
    assert_eq!(operators_short("5X", "5", false), "Thruway 5");
    assert_eq!(operators_short("140", "15A", true), "140 (Thruway 15A)");
    assert_eq!(operators_short("", "15A", true), "Thruway 15A");
    assert_eq!(operators_short("140 (Thruway 15A)", "15A", true), "140 (Thruway 15A)"); // idempotent
}

fn operators_short(existing: &str, route: &str, append: bool) -> String {
    // Through the public fixer so the naming rule is exercised end to end.
    let dir = temp("names");
    let mut feed = Feed::load(&dir).unwrap();
    feed.routes = table(&["route_id", "route_short_name", "route_long_name"], vec![row(&[("route_id", "x"), ("route_short_name", existing), ("route_long_name", "Name")])]);
    feed.save().unwrap();
    let mut cfg = config::load();
    cfg.operator_route = vec![config::OperatorRoute { feed: "test".into(), route_id: "x".into(), long_name: String::new(), route: route.into(), append, restyle: false }];
    cfg.trip_name.clear();
    let mut warnings = vec![];
    operators::fix_small("test", &dir, &cfg, &mut warnings).unwrap();
    value(&Feed::load(&dir).unwrap().routes.rows[0], "route_short_name").to_owned()
}

#[test]
fn the_config_parses_and_every_gr_owned_corridor_has_a_number() {
    let cfg = config::load();
    assert!(cfg.corridor.iter().any(|c| c.route == "40" && c.owner == "gr"));
    let mut ids = HashSet::new();
    for c in &cfg.corridor {
        assert!(ids.insert(c.id.clone()), "duplicate corridor id {}", c.id);
        assert!(["amtrak", "gr", "511", "raba", "eldorado", "yarts"].contains(&c.owner.as_str()));
    }
}

#[test]
fn route_21_buses_are_built_from_the_timetable_until_amtrak_publishes_them() {
    let dir = temp("route21");
    amtrak_feed(
        &dir,
        &[("a", "4770", "V1", &[("OKJ", "00:55:00"), ("EMY", "01:10:00"), ("SFC", "01:30:00"), ("SJC", "02:35:00")])],
        &[("V1", "20260101", "20271122")],
    );
    run(&dir, &[], &amtrak::Index::default());
    let feed = Feed::load(&dir).unwrap();
    let trip = feed.trips.rows.iter().find(|t| value(t, "trip_short_name") == "6299").expect("6299 is built");
    assert_eq!(value(trip, "route_id"), "catenary-thruway-21");
    let calls: Vec<&Row> = feed.times.rows.iter().filter(|r| value(r, "trip_id") == value(trip, "trip_id")).collect();
    // Booking portal, Sat 12/12/2026: SLO 1:10 PM and LA 5:25 PM Pacific (4:10 PM / 8:25 PM Eastern).
    let at = |stop: &str| calls.iter().find(|r| value(r, "stop_id") == stop).map(|r| value(r, "departure_time").to_owned());
    assert_eq!(at("SLO").as_deref(), Some("16:10:00"));
    assert_eq!(at("LAX").as_deref(), Some("20:25:00"));
    assert_eq!(value(calls.last().unwrap(), "pickup_type"), "1"); // discharge only at the end
    let cal = feed.calendar.rows.iter().find(|c| value(c, "service_id") == value(trip, "service_id")).unwrap();
    assert_eq!((value(cal, "saturday"), value(cal, "sunday"), value(cal, "monday")), ("1", "1", "0"));
    assert_eq!(value(cal, "end_date"), "20271122");

    // Once Amtrak publishes the number itself, we stop building it.
    let dir = temp("route21b");
    amtrak_feed(
        &dir,
        &[
            ("a", "4770", "V1", &[("OKJ", "00:55:00"), ("EMY", "01:10:00"), ("SFC", "01:30:00"), ("SJC", "02:35:00")]),
            ("b", "6299", "V1", &[("SJC", "12:30:00"), ("SLO", "16:10:00")]),
        ],
        &[("V1", "20260101", "20271122")],
    );
    run(&dir, &[], &amtrak::Index::default());
    let feed = Feed::load(&dir).unwrap();
    assert_eq!(feed.trips.rows.iter().filter(|t| value(t, "trip_short_name") == "6299").count(), 1);
}
