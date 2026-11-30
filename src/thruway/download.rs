//! Download the operator feeds that `thruway::run` fixes, unless a local path
//! was given for them on the command line.

use super::Inputs;
use crate::feed::Result;
use std::path::Path;

/// The SJJPA-published feed (it includes the Thruway buses). The Trillium feed for the
/// same agency is rail only and must not be used.
const GR_URL: &str = "https://d34tiw64n5z4oh.cloudfront.net/wp-content/uploads/GRGTFS.zip";
const RABA_URL: &str = "https://gtfs.remix.com/redding_area_bus_authority.zip";
const ELDORADO_URL: &str = "https://data.trilliumtransit.com/gtfs/eldoradotransit-ca-us/eldoradotransit-ca-us.zip";
const YARTS_URL: &str = "https://www.planeteria.com/gtfs/yosemite-ca-us/yosemite-ca-us-gtfs.zip";

/// 511.org regional feed (agency `AM` is Capitol Corridor). The API key is read
/// from this environment variable and is never printed.
pub const API_KEY_ENV: &str = "API_KEY_511";
const FIVE_ELEVEN_URL: &str = "https://api.511.org/transit/datafeeds";

async fn get(client: &reqwest::Client, url: &str, query: &[(&str, &str)], dest: &Path) -> Result<()> {
    // Errors from reqwest include the URL, and so the API key: strip it.
    let response = client
        .get(url)
        .query(query)
        .send()
        .await
        .map_err(|e| e.without_url())?
        .error_for_status()
        .map_err(|e| e.without_url())?;
    let bytes = response.bytes().await.map_err(|e| e.without_url())?;
    if !bytes.starts_with(b"PK") {
        return Err(format!("{url} did not return a zip file").into());
    }
    std::fs::write(dest, &bytes)?;
    Ok(())
}

pub async fn fetch_missing(client: &reqwest::Client, inputs: &mut Inputs, warnings: &mut Vec<String>) -> Result<()> {
    let dir = inputs.downloads.clone();
    std::fs::create_dir_all(&dir)?;
    let simple = [
        ("gr", GR_URL, &mut inputs.gr),
        ("raba", RABA_URL, &mut inputs.raba),
        ("eldorado", ELDORADO_URL, &mut inputs.eldorado),
        ("yarts", YARTS_URL, &mut inputs.yarts),
    ];
    for (name, url, slot) in simple {
        if slot.is_some() {
            continue;
        }
        let dest = dir.join(format!("{name}.zip"));
        println!("Downloading {name} GTFS");
        get(client, url, &[], &dest).await?;
        *slot = Some(dest);
    }
    if inputs.five_eleven.is_none() {
        match std::env::var(API_KEY_ENV).ok().filter(|k| !k.trim().is_empty()) {
            Some(key) => {
                let dest = dir.join("511.zip");
                println!("Downloading 511.org regional GTFS");
                get(client, FIVE_ELEVEN_URL, &[("api_key", key.trim()), ("operator_id", "RG")], &dest).await?;
                inputs.five_eleven = Some(dest);
            }
            None => warnings.push(format!(
                "{API_KEY_ENV} is not set: the 511.org feed was not downloaded, so the Capitol Corridor buses stay in the Amtrak output and 511's Route 99 and Route 20 are not fixed"
            )),
        }
    }
    Ok(())
}
