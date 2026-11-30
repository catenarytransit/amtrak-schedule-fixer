use serde::Deserialize;
use std::collections::HashMap;

/// The Amtrak Thruway route color (matches the color the Amtrak GTFS already
/// uses for its Thruway routes). Colors are deliberately not configurable.
pub const THRUWAY_COLOR: &str = "CAE4F1";
pub const THRUWAY_TEXT_COLOR: &str = "000000";

#[derive(Deserialize, Clone, Debug)]
pub struct Config {
    pub corridor: Vec<Corridor>,
    #[serde(default)]
    pub drop: Drop,
    #[serde(default)]
    pub trip_name: Vec<TripName>,
    #[serde(default)]
    pub yarts_trip: Vec<YartsTrip>,
    #[serde(default)]
    pub retime: Vec<Retime>,
    #[serde(default)]
    pub stop_fix: Vec<StopFix>,
    #[serde(default)]
    pub operator_route: Vec<OperatorRoute>,
    #[serde(default)]
    pub remove_route: Vec<RemoveRoute>,
    #[serde(default)]
    pub operator_fix: Vec<OperatorFix>,
    #[serde(default)]
    pub synthetic: Vec<Synthetic>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Corridor {
    pub id: String,
    /// Thruway route number; empty when the corridor has no known number.
    #[serde(default)]
    pub route: String,
    pub long_name: String,
    /// amtrak | gr | 511 | raba | eldorado | yarts
    pub owner: String,
    #[serde(default)]
    pub dedupe_against: Option<String>,
    #[serde(default)]
    pub stops: Vec<String>,
    #[serde(default)]
    pub numbers: Vec<String>,
    #[serde(default)]
    pub dual: HashMap<String, String>,
}

impl Corridor {
    pub fn short_name(&self) -> String {
        if self.route.is_empty() {
            String::new()
        } else {
            format!("Thruway {}", self.route)
        }
    }
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct Drop {
    #[serde(default)]
    pub numbers: Vec<String>,
    #[serde(default)]
    pub ranges: Vec<[u32; 2]>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct TripName {
    pub feed: String,
    pub route_id: String,
    pub departure: String,
    pub name: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct YartsTrip {
    pub name: String,
    pub thruway: String,
    #[serde(default)]
    pub service_contains: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Retime {
    pub id: String,
    pub trip: String,
    pub valid_from: String,
    pub valid_to: String,
    #[serde(default)]
    pub source: String,
    pub shifts: Vec<(String, String, String)>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct StopFix {
    pub stop_id: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Deserialize, Clone, Debug)]
pub struct OperatorRoute {
    pub feed: String,
    #[serde(default)]
    pub route_id: String,
    #[serde(default)]
    pub long_name: String,
    pub route: String,
    #[serde(default)]
    pub append: bool,
    #[serde(default)]
    pub restyle: bool,
}

#[derive(Deserialize, Clone, Debug)]
pub struct RemoveRoute {
    pub feed: String,
    pub route_id: String,
}

/// A bus that is in no feed and is built from a published timetable.
#[derive(Deserialize, Clone, Debug)]
pub struct Synthetic {
    pub corridor: String,
    pub number: String,
    pub headsign: String,
    pub direction: u8,
    pub days: Vec<String>,
    pub calls: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct OperatorFix {
    pub feed: String,
    pub route_id: String,
    pub last_stop_from: String,
    pub last_stop_to: String,
}

pub fn load() -> Config {
    toml::from_str(include_str!("../../thruway.toml")).expect("thruway.toml is invalid")
}

impl Config {
    pub fn corridor_by_route(&self, route: &str) -> Option<&Corridor> {
        self.corridor.iter().find(|c| c.route == route)
    }
}
