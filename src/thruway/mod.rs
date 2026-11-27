//! California Thruway route numbers. See docs/llm-specs/california-thruway-implementation.md.

pub mod amtrak;
pub mod config;
pub mod gr;
pub mod operators;
#[cfg(test)]
mod tests;

use crate::feed::{Feed, Result, extract, value, zip_dir};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Optional inputs for the operator feeds; each is a GTFS zip or directory.
#[derive(Default, Debug, Clone)]
pub struct Inputs {
    pub gr: Option<PathBuf>,
    pub five_eleven: Option<PathBuf>,
    pub raba: Option<PathBuf>,
    pub eldorado: Option<PathBuf>,
    pub yarts: Option<PathBuf>,
    /// Where fixed operator feeds are written (directories and zips).
    pub out: Option<PathBuf>,
}

impl Inputs {
    pub fn from_args(args: &[String]) -> std::result::Result<Self, String> {
        let mut inputs = Self::default();
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            let target = match arg.as_str() {
                "--gr" => &mut inputs.gr,
                "--511" => &mut inputs.five_eleven,
                "--raba" => &mut inputs.raba,
                "--eldorado" => &mut inputs.eldorado,
                "--yarts" => &mut inputs.yarts,
                "--out" => &mut inputs.out,
                "--skip-download" => continue,
                other => return Err(format!("unknown argument {other}")),
            };
            *target = Some(PathBuf::from(it.next().ok_or(format!("{arg} needs a path"))?));
        }
        if inputs.out.is_none()
            && (inputs.gr.is_some() || inputs.five_eleven.is_some() || inputs.raba.is_some() || inputs.eldorado.is_some() || inputs.yarts.is_some())
        {
            return Err("--out is required when operator feeds are given".into());
        }
        Ok(inputs)
    }
}

fn fixed(out: &Path, name: &str, input: &Path, f: impl FnOnce(&Path) -> Result<()>) -> Result<PathBuf> {
    let dir = out.join(name);
    extract(input, &dir)?;
    f(&dir)?;
    zip_dir(&dir, &out.join(format!("{name}.zip")))?;
    Ok(dir)
}

/// Run every Thruway fix. `amtrak_root` is the already-extracted Amtrak GTFS
/// (modified in place); operator feeds are extracted under `inputs.out`.
pub fn run(amtrak_root: &Path, inputs: &Inputs) -> Result<()> {
    let cfg = config::load();
    let mut warnings: Vec<String> = vec![];
    let mut provided: HashSet<String> = HashSet::new();
    let mut index = amtrak::Index::default();

    // Phase 1: operator feeds. The Amtrak feed is read (not modified) for bus numbers.
    if let Some(out) = &inputs.out {
        std::fs::create_dir_all(out)?;
        if let Some(path) = &inputs.five_eleven {
            fixed(out, "511", path, |dir| {
                index = operators::fix_511(dir, amtrak_root, &cfg, &mut warnings)?;
                Ok(())
            })?;
            provided.insert("511".into());
        }
        for (name, path) in [("raba", &inputs.raba), ("eldorado", &inputs.eldorado), ("yarts", &inputs.yarts)] {
            if let Some(path) = path {
                fixed(out, name, path, |dir| operators::fix_small(name, dir, &cfg, &mut warnings))?;
                provided.insert(name.into());
            }
        }
    }

    // Phase 2: Gold Runner and Amtrak.
    let mut gr_dir = None;
    if let (Some(out), Some(path)) = (&inputs.out, &inputs.gr) {
        gr_dir = Some(fixed(out, "gr", path, |dir| gr::apply(dir, &cfg, &mut warnings))?);
        provided.insert("gr".into());
    }
    amtrak::apply(amtrak_root, &cfg, &provided, &index, &mut warnings)?;
    if let Some(gr) = &gr_dir {
        check_compatible(amtrak_root, gr, &mut warnings)?;
    }
    if let Some(out) = &inputs.out {
        zip_dir(amtrak_root, &out.join("amtrak.zip"))?;
    }

    println!("Thruway: finished with {} warning(s)", warnings.len());
    for w in &warnings {
        println!("  warning: {w}");
    }
    Ok(())
}

/// The Amtrak and Gold Runner feeds must be mergeable into one GTFS-RT view:
/// no shared trip, route, service, shape or agency IDs, and any shared stop ID
/// must be the same place.
pub fn check_compatible(amtrak_root: &Path, gr_root: &Path, warnings: &mut Vec<String>) -> Result<()> {
    let a = Feed::load(amtrak_root)?;
    let g = Feed::load(gr_root)?;
    let ids = |f: &Feed, which: usize, col: &str| -> HashSet<String> {
        let t = match which {
            0 => &f.trips,
            1 => &f.routes,
            2 => &f.calendar,
            3 => &f.shapes,
            _ => &f.agency,
        };
        t.rows.iter().map(|r| value(r, col).to_owned()).filter(|s| !s.is_empty()).collect()
    };
    let mut bad = vec![];
    for (which, col, what) in [(0, "trip_id", "trip"), (1, "route_id", "route"), (2, "service_id", "service"), (3, "shape_id", "shape"), (4, "agency_id", "agency")] {
        let overlap: Vec<String> = ids(&a, which, col).intersection(&ids(&g, which, col)).cloned().collect();
        if !overlap.is_empty() {
            bad.push(format!("{what} IDs shared by Amtrak and GR feeds: {:?}", &overlap[..overlap.len().min(5)]));
        }
    }
    if !bad.is_empty() {
        return Err(bad.join("; ").into());
    }
    let ag_stops: HashMap<&str, (f64, f64)> = a
        .stops
        .rows
        .iter()
        .filter_map(|s| Some((value(s, "stop_id"), (value(s, "stop_lat").parse().ok()?, value(s, "stop_lon").parse().ok()?))))
        .collect();
    for s in &g.stops.rows {
        let id = value(s, "stop_id");
        let (Some(&(alat, alon)), Ok(glat), Ok(glon)) = (ag_stops.get(id), value(s, "stop_lat").parse::<f64>(), value(s, "stop_lon").parse::<f64>()) else {
            continue;
        };
        let metres = ((alat - glat).powi(2) + ((alon - glon) * (alat.to_radians().cos())).powi(2)).sqrt() * 111_000.0;
        if metres > 100.0 {
            warnings.push(format!("stop {id} is {metres:.0} m apart in the Amtrak and GR feeds"));
        }
    }
    Ok(())
}
