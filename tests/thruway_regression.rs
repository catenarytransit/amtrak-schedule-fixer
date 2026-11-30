//! Live-feed checks for the California Thruway fixes. Like amtrak_regression,
//! these read the corrected feed in ./amtrak-gtfs written by `cargo run`.
//! The operator feeds (511, RABA, El Dorado, YARTS, Gold Runner) are not
//! downloaded by the default run, so only Amtrak-side behaviour is checked here.

use std::{collections::HashMap, error::Error, path::Path};

type Row = HashMap<String, String>;

fn rows(name: &str) -> Result<Vec<Row>, Box<dyn Error>> {
    let mut reader = csv::Reader::from_path(Path::new("amtrak-gtfs").join(name))?;
    let headers = reader.headers()?.clone();
    let mut out = vec![];
    for rec in reader.records() {
        out.push(headers.iter().map(str::to_owned).zip(rec?.iter().map(str::to_owned)).collect());
    }
    Ok(out)
}

fn get<'a>(r: &'a Row, k: &str) -> &'a str {
    r.get(k).map(String::as_str).unwrap_or("")
}

#[test]
#[ignore = "downloads live Amtrak data; run scripts/test-amtrak-no-pfaedle.sh"]
fn california_thruway_buses_have_numbered_routes() -> Result<(), Box<dyn Error>> {
    let routes = rows("routes.txt")?;
    let trips = rows("trips.txt")?;
    for number in ["1", "1C", "3", "6", "7", "10", "17", "19", "20", "21", "39", "99"] {
        let name = format!("Thruway {number}");
        let route = routes
            .iter()
            .find(|r| get(r, "route_short_name") == name)
            .unwrap_or_else(|| panic!("{name} is missing"));
        assert_eq!(get(route, "route_color"), "CAE4F1");
        let id = get(route, "route_id");
        assert!(trips.iter().any(|t| get(t, "route_id") == id), "{name} has no trips");
    }
    // Short names are shown to passengers: the documented dual numbers.
    let names: Vec<&str> = trips.iter().map(|t| get(t, "trip_short_name")).collect();
    for dual in ["3711/3761", "3713/3763", "3716/3766", "3718/3788", "3646/3644"] {
        assert!(names.contains(&dual), "missing dual name {dual}");
    }
    Ok(())
}

#[test]
#[ignore = "downloads live Amtrak data; run scripts/test-amtrak-no-pfaedle.sh"]
fn route_17_uses_the_emergency_timetable_until_amtraks_own_change() -> Result<(), Box<dyn Error>> {
    let trips = rows("trips.txt")?;
    let calendar = rows("calendar.txt")?;
    let times = rows("stop_times.txt")?;
    // Southbound 4790 leaves Oakland at 7:10 AM Pacific (10:10 Eastern) on every
    // day from 2026-11-30 until AG's own 2027-05-01 variant, which has the same time.
    let mut covered = std::collections::BTreeSet::new();
    for trip in trips.iter().filter(|t| get(t, "trip_short_name") == "4790") {
        let oakland = times
            .iter()
            .find(|s| get(s, "trip_id") == get(trip, "trip_id") && get(s, "stop_id") == "OKJ")
            .expect("4790 calls at Oakland");
        let cal = calendar.iter().find(|c| get(c, "service_id") == get(trip, "service_id")).unwrap();
        if get(cal, "start_date") >= "20261130" {
            assert_eq!(get(oakland, "departure_time"), "10:10:00", "service {}", get(cal, "service_id"));
            covered.insert(get(cal, "start_date").to_owned());
        }
    }
    assert!(!covered.is_empty());
    Ok(())
}

#[test]
#[ignore = "downloads live Amtrak data; run scripts/test-amtrak-no-pfaedle.sh"]
fn bus_numbers_are_not_attached_to_non_california_trips() -> Result<(), Box<dyn Error>> {
    // The Connecticut 3644 bus must not have become part of Route 20.
    let routes = rows("routes.txt")?;
    let trips = rows("trips.txt")?;
    let route20: Vec<&str> = routes
        .iter()
        .filter(|r| get(r, "route_short_name") == "Thruway 20")
        .map(|r| get(r, "route_id"))
        .collect();
    for trip in trips.iter().filter(|t| route20.contains(&get(t, "route_id"))) {
        assert_ne!(get(trip, "trip_short_name"), "3644");
    }
    Ok(())
}
