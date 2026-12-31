//! How busy the graphics card is. These calls are slow: use them from a worker thread.

use std::collections::HashMap;

use windows::{
    Win32::{
        Graphics::Dxgi::{
            CreateDXGIFactory1, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE, IDXGIAdapter1, IDXGIFactory6,
        },
        System::Performance::{
            PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W,
            PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW,
            PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
        },
    },
    core::{PCWSTR, w},
};

use crate::{Error, Result, interop::text_until_zero};

/// The part of each program in the work of each 3D engine, in percent.
const ENGINES: PCWSTR = w!(r"\GPU Engine(*engtype_3D)\Utilization Percentage");

/// The fastest graphics card of the PC.
// shortcut: a PC with two cards shows the fastest one only, add a choice when someone asks for it.
pub struct GraphicsCard {
    pub name: String,
    /// What the names of its engines start with, after the program.
    marker: String,
    query: Query,
}

impl GraphicsCard {
    /// Starts to count. The first load is known a moment later.
    ///
    /// # Errors
    /// Fails without a graphics card, or when Windows does not count its work.
    pub fn open() -> Result<Self> {
        // SAFETY: takes no pointer, and the type checks the interface it receives.
        let factory: IDXGIFactory6 = unsafe { CreateDXGIFactory1() }?;
        // SAFETY: the factory is live, and the type checks the interface it receives.
        let adapter: IDXGIAdapter1 =
            unsafe { factory.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE) }?;
        // SAFETY: the adapter is live.
        let description = unsafe { adapter.GetDesc1() }?;
        let id = description.AdapterLuid;
        let marker = format!("luid_0x{:08x}_0x{:08x}_", id.HighPart, id.LowPart);
        let query = Query::open()?;
        query.collect()?;
        Ok(Self {
            name: text_until_zero(&description.Description),
            marker,
            query,
        })
    }

    /// The load of its busiest engine since the last call, from 0 to 1.
    ///
    /// # Errors
    /// Fails when Windows does not give the counters.
    pub fn load(&self) -> Result<f64> {
        self.query.collect()?;
        Ok(busiest(self.query.engines()?, &self.marker))
    }
}

/// Several programs share an engine. A name reads `pid_1_luid_0x0_0x1_phys_0_eng_0_engtype_3D`.
fn busiest(parts: Vec<(String, f64)>, marker: &str) -> f64 {
    let mut engines: HashMap<String, f64> = HashMap::new();
    for (name, percent) in parts {
        let name = name.to_ascii_lowercase();
        if let Some(start) = name.find(marker) {
            *engines.entry(name[start..].to_owned()).or_default() += percent;
        }
    }
    let percent = engines.into_values().fold(0.0, f64::max);
    (percent / 100.0).clamp(0.0, 1.0)
}

/// Closed when dropped.
struct Query {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

impl Query {
    fn open() -> Result<Self> {
        let mut own = Self {
            query: PDH_HQUERY::default(),
            counter: PDH_HCOUNTER::default(),
        };
        // SAFETY: the query outlives the call; no name means the counters of now.
        checked(unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &raw mut own.query) })?;
        // SAFETY: the query is open, and the path and the counter outlive the call.
        checked(unsafe { PdhAddEnglishCounterW(own.query, ENGINES, 0, &raw mut own.counter) })?;
        Ok(own)
    }

    fn collect(&self) -> Result<()> {
        // SAFETY: the query is open until the drop.
        checked(unsafe { PdhCollectQueryData(self.query) })
    }

    /// The name and the percents of every part.
    fn engines(&self) -> Result<Vec<(String, f64)>> {
        let mut size = 0;
        let mut count = 0;
        // SAFETY: without a buffer, the call only gives the size that it needs.
        let status = unsafe {
            PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &raw mut size,
                &raw mut count,
                None,
            )
        };
        if status != PDH_MORE_DATA {
            return checked(status).map(|()| Vec::new());
        }
        // The names follow the items in the same buffer, whose size is in bytes.
        let bytes = usize::try_from(size).unwrap_or(0);
        let length = bytes.div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>());
        let mut items = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); length];
        // SAFETY: the buffer has at least the size that is given, and outlives the call.
        checked(unsafe {
            PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &raw mut size,
                &raw mut count,
                Some(items.as_mut_ptr()),
            )
        })?;
        let count = usize::try_from(count).unwrap_or(0);
        Ok(items.iter().take(count).filter_map(read).collect())
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        if !self.query.0.is_null() {
            // SAFETY: the query is open, and nothing uses it after the drop.
            unsafe { PdhCloseQuery(self.query) };
        }
    }
}

/// `None` for a program that came or left since the last reading.
fn read(item: &PDH_FMT_COUNTERVALUE_ITEM_W) -> Option<(String, f64)> {
    let status = item.FmtValue.CStatus;
    if status != PDH_CSTATUS_VALID_DATA && status != PDH_CSTATUS_NEW_DATA {
        return None;
    }
    // SAFETY: the name points into the buffer that holds the item, and ends with a zero.
    let name = unsafe { item.szName.to_string() }.ok()?;
    // SAFETY: the value was asked for as a double.
    let percent = unsafe { item.FmtValue.Anonymous.doubleValue };
    Some((name, percent))
}

const fn checked(status: u32) -> Result<()> {
    match status {
        0 => Ok(()),
        code => Err(Error::GraphicsCounter(code)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_load_is_that_of_the_busiest_engine_of_the_card() {
        let part = |program: u8, card: &str, engine: u8, percent: f64| {
            let name =
                format!("pid_{program}_luid_0x00000000_0x{card}_phys_0_eng_{engine}_engtype_3D");
            (name, percent)
        };
        let parts = vec![
            part(1, "0000C2A5", 0, 20.0),
            part(2, "0000C2A5", 0, 30.0),
            part(2, "0000C2A5", 1, 40.0),
            part(3, "0000FFFF", 0, 90.0),
        ];
        let is_near = |load: f64, expected: f64| (load - expected).abs() < 1e-9;
        assert!(is_near(busiest(parts, "luid_0x00000000_0x0000c2a5_"), 0.5));
        let too_much = vec![part(1, "0000C2A5", 0, 130.0)];
        assert!(is_near(busiest(too_much, "luid_"), 1.0));
        assert!(is_near(busiest(Vec::new(), "luid_"), 0.0));
    }

    #[test]
    #[ignore = "needs a graphics card"]
    fn a_program_that_starts_to_draw_is_counted_too() -> Result<()> {
        let card = GraphicsCard::open()?;
        // It may draw with another card than the fastest one.
        let _painter = crate::canvas::Painter::new()?;
        let own = format!("pid_{}_", std::process::id());
        // The part of a new program needs two readings.
        card.query.collect()?;
        std::thread::sleep(std::time::Duration::from_secs(1));
        card.query.collect()?;
        let parts = card.query.engines()?;
        assert!(parts.iter().any(|(name, _)| name.starts_with(&own)));
        let is_of_card = |name: &str| name.to_ascii_lowercase().contains(&card.marker);
        assert!(parts.iter().any(|(name, _)| is_of_card(name)));
        assert_ne!(card.name, "");
        assert!((0.0..=1.0).contains(&card.load()?));
        Ok(())
    }
}
