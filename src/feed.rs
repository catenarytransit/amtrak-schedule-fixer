//! Small helpers for reading, editing and writing GTFS tables as untyped rows.
//!
//! Small feeds are loaded entirely (`Table`). Large feeds (511.org has 3M stop
//! times) are processed with the streaming helpers (`scan`, `rewrite`).

use std::{
    collections::{HashMap, HashSet},
    error::Error,
    fs::File,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
};

pub type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;
pub type Row = HashMap<String, String>;

pub fn value<'a>(r: &'a Row, k: &str) -> &'a str {
    r.get(k).map(String::as_str).unwrap_or("")
}

pub fn set(r: &mut Row, k: &str, v: impl ToString) {
    r.insert(k.to_owned(), v.to_string());
}

#[derive(Clone, Debug, Default)]
pub struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<Row>,
}

impl Table {
    #[cfg(test)]
    pub fn new(headers: &[&str]) -> Self {
        Self {
            headers: headers.iter().map(|h| h.to_string()).collect(),
            rows: vec![],
        }
    }

    /// Read a table. A missing or empty file is an empty table with no headers.
    pub fn read(root: &Path, name: &str) -> Result<Self> {
        let path = root.join(name);
        if !path.exists() || std::fs::metadata(&path)?.len() == 0 {
            return Ok(Self::default());
        }
        let mut reader = csv::ReaderBuilder::new().flexible(true).from_path(path)?;
        let headers: Vec<String> = reader.headers()?.iter().map(str::to_owned).collect();
        let mut rows = Vec::new();
        for rec in reader.records() {
            let rec = rec?;
            rows.push(
                headers
                    .iter()
                    .cloned()
                    .zip(rec.iter().map(str::to_owned))
                    .collect(),
            );
        }
        Ok(Self { headers, rows })
    }

    pub fn ensure_column(&mut self, name: &str) {
        if !self.headers.iter().any(|h| h == name) {
            self.headers.push(name.to_owned());
        }
    }

    pub fn write(&self, root: &Path, name: &str) -> Result<()> {
        if self.headers.is_empty() {
            return Ok(());
        }
        let mut writer = csv::Writer::from_path(root.join(name))?;
        writer.write_record(&self.headers)?;
        for row in &self.rows {
            writer.write_record(self.headers.iter().map(|h| value(row, h)))?;
        }
        writer.flush()?;
        Ok(())
    }
}

/// The tables of a small GTFS feed that the Thruway fixers edit.
pub struct Feed {
    pub root: PathBuf,
    pub agency: Table,
    pub routes: Table,
    pub trips: Table,
    pub times: Table,
    pub stops: Table,
    pub calendar: Table,
    pub dates: Table,
    pub shapes: Table,
}

impl Feed {
    pub fn load(root: &Path) -> Result<Self> {
        Ok(Self {
            root: root.to_owned(),
            agency: Table::read(root, "agency.txt")?,
            routes: Table::read(root, "routes.txt")?,
            trips: Table::read(root, "trips.txt")?,
            times: Table::read(root, "stop_times.txt")?,
            stops: Table::read(root, "stops.txt")?,
            calendar: Table::read(root, "calendar.txt")?,
            dates: Table::read(root, "calendar_dates.txt")?,
            shapes: Table::read(root, "shapes.txt")?,
        })
    }

    pub fn save(&mut self) -> Result<()> {
        if self.dates.headers.is_empty() && !self.dates.rows.is_empty() {
            self.dates.headers = ["service_id", "date", "exception_type"].map(String::from).to_vec();
        }
        let root = self.root.clone();
        self.agency.write(&root, "agency.txt")?;
        self.routes.write(&root, "routes.txt")?;
        self.trips.write(&root, "trips.txt")?;
        self.times.write(&root, "stop_times.txt")?;
        self.stops.write(&root, "stops.txt")?;
        self.calendar.write(&root, "calendar.txt")?;
        self.dates.write(&root, "calendar_dates.txt")?;
        self.shapes.write(&root, "shapes.txt")?;
        Ok(())
    }

    /// Remove trips (and their stop times). Returns the set of stop IDs those
    /// trips used, for `gc` to consider.
    pub fn remove_trips(&mut self, trip_ids: &HashSet<String>) -> HashSet<String> {
        let mut stops = HashSet::new();
        self.times.rows.retain(|r| {
            if trip_ids.contains(value(r, "trip_id")) {
                stops.insert(value(r, "stop_id").to_owned());
                false
            } else {
                true
            }
        });
        self.trips.rows.retain(|r| !trip_ids.contains(value(r, "trip_id")));
        stops
    }

    /// Remove now-unreferenced services, shapes, `routes_to_check` that have
    /// no trips, and those `candidate_stops` that are no longer used by any
    /// stop time (and are not a parent station of a remaining stop).
    pub fn gc(&mut self, routes_to_check: &HashSet<String>, candidate_stops: &HashSet<String>) {
        let used_routes: HashSet<&str> = self.trips.rows.iter().map(|r| value(r, "route_id")).collect();
        self.routes.rows.retain(|r| {
            !routes_to_check.contains(value(r, "route_id")) || used_routes.contains(value(r, "route_id"))
        });
        let services: HashSet<String> = self.trips.rows.iter().map(|r| value(r, "service_id").to_owned()).collect();
        self.calendar.rows.retain(|r| services.contains(value(r, "service_id")));
        self.dates.rows.retain(|r| services.contains(value(r, "service_id")));
        let shapes: HashSet<String> = self
            .trips
            .rows
            .iter()
            .map(|r| value(r, "shape_id").to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        self.shapes.rows.retain(|r| shapes.contains(value(r, "shape_id")));
        let used_stops: HashSet<&str> = self.times.rows.iter().map(|r| value(r, "stop_id")).collect();
        let parents: HashSet<String> = self
            .stops
            .rows
            .iter()
            .map(|r| value(r, "parent_station").to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        self.stops.rows.retain(|r| {
            let id = value(r, "stop_id");
            !candidate_stops.contains(id) || used_stops.contains(id) || parents.contains(id)
        });
    }
}

// MARK: - Streaming helpers (large feeds)

/// Call `f` for every record. `f` receives the headers and the record.
pub fn scan(path: &Path, mut f: impl FnMut(&csv::StringRecord, &csv::StringRecord)) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let mut reader = csv::ReaderBuilder::new().flexible(true).from_path(path)?;
    let headers = reader.headers()?.clone();
    for rec in reader.records() {
        f(&headers, &rec?);
    }
    Ok(())
}

/// Rewrite a CSV file, keeping or replacing each record. `None` drops it.
pub fn rewrite(
    path: &Path,
    mut f: impl FnMut(&csv::StringRecord, csv::StringRecord) -> Option<csv::StringRecord>,
) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let tmp = path.with_extension("txt.tmp");
    {
        let mut reader = csv::ReaderBuilder::new().flexible(true).from_path(path)?;
        let headers = reader.headers()?.clone();
        let mut writer = csv::Writer::from_path(&tmp)?;
        writer.write_record(&headers)?;
        for rec in reader.records() {
            if let Some(out) = f(&headers, rec?) {
                writer.write_record(&out)?;
            }
        }
        writer.flush()?;
    }
    std::fs::rename(tmp, path)?;
    Ok(())
}

pub fn field<'a>(headers: &csv::StringRecord, rec: &'a csv::StringRecord, name: &str) -> &'a str {
    headers
        .iter()
        .position(|h| h == name)
        .and_then(|i| rec.get(i))
        .unwrap_or("")
}

pub fn replace_field(headers: &csv::StringRecord, rec: &csv::StringRecord, name: &str, v: &str) -> csv::StringRecord {
    let idx = headers.iter().position(|h| h == name);
    rec.iter()
        .enumerate()
        .map(|(i, x)| if Some(i) == idx { v } else { x })
        .collect()
}

// MARK: - Time helpers

pub fn seconds(t: &str) -> Option<i64> {
    let mut it = t.trim().split(':');
    let h: i64 = it.next()?.parse().ok()?;
    let m: i64 = it.next()?.parse().ok()?;
    let s: i64 = it.next().map(|x| x.parse().ok()).unwrap_or(Some(0))?;
    if h < 0 || !(0..60).contains(&m) || !(0..60).contains(&s) {
        return None;
    }
    Some(h * 3600 + m * 60 + s)
}

pub fn clock(s: i64) -> String {
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

// MARK: - Zip helpers

/// Extract `input` (a directory or zip) into `dest` (cleared first) unless it
/// is already a directory, in which case that directory is copied.
pub fn extract(input: &Path, dest: &Path) -> Result<()> {
    if dest.exists() {
        std::fs::remove_dir_all(dest)?;
    }
    std::fs::create_dir_all(dest)?;
    if input.is_dir() {
        for entry in std::fs::read_dir(input)? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                std::fs::copy(entry.path(), dest.join(entry.file_name()))?;
            }
        }
    } else {
        let mut buf = vec![];
        File::open(input)?.read_to_end(&mut buf)?;
        zip_extract::extract(Cursor::new(buf), dest, true)?;
    }
    Ok(())
}

pub fn zip_dir(dir: &Path, zip_path: &Path) -> Result<()> {
    let mut zip = zip::ZipWriter::new(File::create(zip_path)?);
    let options = zip::write::SimpleFileOptions::default();
    let mut names: Vec<_> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .collect();
    names.sort_by_key(|e| e.file_name());
    for entry in names {
        zip.start_file(entry.file_name().to_string_lossy(), options)?;
        let mut data = vec![];
        File::open(entry.path())?.read_to_end(&mut data)?;
        zip.write_all(&data)?;
    }
    zip.finish()?;
    Ok(())
}

/// Today's date in Pacific time plus `days`, as YYYYMMDD.
pub fn today_plus(days: i64) -> String {
    let date = jiff::tz::TimeZoneDatabase::bundled()
        .get("America/Los_Angeles")
        .map(|tz| tz.to_datetime(jiff::Timestamp::now()).date())
        .unwrap_or_else(|_| jiff::civil::date(2026, 1, 1));
    (date + jiff::Span::new().days(days)).strftime("%Y%m%d").to_string()
}
