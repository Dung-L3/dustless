pub mod descriptions;
pub mod safety;
pub mod schema;
pub mod server;
pub mod tools;

use crate::apply::{Options, apply};
use crate::rules::load_rules;
use crate::scan::{ScanOptions, scan};
use crate::space::free_space;
use crate::types::{ApplyReport, Rule, ScanReport};
use crate::util::Ctx;
use std::collections::HashMap;

pub trait Core {
    fn scan(&self, roots: Option<Vec<String>>, min_bytes: u64) -> Result<ScanReport, String>;
    fn apply(&self, report: &ScanReport, tiers: HashMap<String, String>) -> Result<ApplyReport, String>;
    fn load_rules(&self) -> Result<Vec<Rule>, String>;
    fn free_space(&self, path: &str) -> u64;
}

pub struct RealCore<'a> {
    pub ctx: &'a Ctx,
}

impl Core for RealCore<'_> {
    fn scan(&self, roots: Option<Vec<String>>, min_bytes: u64) -> Result<ScanReport, String> {
        scan(self.ctx, &ScanOptions { roots, min_bytes })
    }

    fn apply(&self, report: &ScanReport, tiers: HashMap<String, String>) -> Result<ApplyReport, String> {
        apply(self.ctx, report, &Options { tiers: Some(tiers), assume_yes: true, ..Options::default() })
    }

    fn load_rules(&self) -> Result<Vec<Rule>, String> {
        load_rules(self.ctx, None)
    }

    fn free_space(&self, path: &str) -> u64 {
        free_space(path)
    }
}
