//! Gold Runner GTFS: keep the trains, and keep only the Thruway routes that the
//! config says Gold Runner owns (Route 40). Everything else is served by the
//! Amtrak GTFS or an operator feed.

use super::config::{Config, THRUWAY_COLOR, THRUWAY_TEXT_COLOR};
use crate::feed::{Feed, Result, set, value};
use std::collections::HashSet;
use std::path::Path;

/// Returns false if a corridor Gold Runner is supposed to own has no trips in the feed;
/// the Amtrak trips for it must then be kept.
pub fn apply(root: &Path, cfg: &Config, warnings: &mut Vec<String>) -> Result<bool> {
    let mut complete = true;
    let mut feed = Feed::load(root)?;
    let mut remove_routes: HashSet<String> = HashSet::new();
    for route in feed.routes.rows.iter_mut() {
        if value(route, "route_type") != "3" {
            continue;
        }
        let number = value(route, "route_id").to_uppercase();
        match cfg.corridor_by_route(&number) {
            Some(corridor) if corridor.owner == "gr" => {
                set(route, "route_short_name", corridor.short_name());
                set(route, "route_long_name", &corridor.long_name);
                set(route, "route_color", THRUWAY_COLOR);
                set(route, "route_text_color", THRUWAY_TEXT_COLOR);
            }
            _ => {
                remove_routes.insert(value(route, "route_id").to_owned());
            }
        }
    }
    let trips: HashSet<String> = feed
        .trips
        .rows
        .iter()
        .filter(|t| remove_routes.contains(value(t, "route_id")))
        .map(|t| value(t, "trip_id").to_owned())
        .collect();
    let stops = feed.remove_trips(&trips);
    feed.routes.rows.retain(|r| !remove_routes.contains(value(r, "route_id")));
    feed.gc(&HashSet::new(), &stops);

    for corridor in cfg.corridor.iter().filter(|c| c.owner == "gr") {
        let has_trips = feed.trips.rows.iter().any(|t| {
            feed.routes.rows.iter().any(|r| {
                value(r, "route_id") == value(t, "route_id") && value(r, "route_short_name") == corridor.short_name()
            })
        });
        if !has_trips {
            warnings.push(format!("GR-GTFS has no trips for Thruway {}; keeping the Amtrak trips", corridor.route));
            complete = false;
        }
        let today = crate::feed::today_plus(0);
        let soon = crate::feed::today_plus(30);
        let services: HashSet<&str> = feed
            .trips
            .rows
            .iter()
            .filter(|t| {
                feed.routes.rows.iter().any(|r| {
                    value(r, "route_id") == value(t, "route_id") && value(r, "route_short_name") == corridor.short_name()
                })
            })
            .map(|t| value(t, "service_id"))
            .collect();
        let latest = feed
            .calendar
            .rows
            .iter()
            .filter(|c| services.contains(value(c, "service_id")))
            .map(|c| value(c, "end_date"))
            .max()
            .unwrap_or("")
            .to_owned();
        if latest.as_str() < soon.as_str() {
            warnings.push(format!(
                "GR-GTFS service for Thruway {} ends {} (today is {today})",
                corridor.route,
                if latest.is_empty() { "never starts" } else { latest.as_str() }
            ));
        }
    }
    println!("Thruway: GR feed: removed {} Thruway trips", trips.len());
    feed.save()?;
    Ok(complete)
}
