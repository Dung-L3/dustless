use serde::{Deserialize, Serialize, Serializer};
use std::collections::BTreeMap;

pub const SCHEMA_VERSION: u64 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Green,
    Yellow,
    Red,
    Blocked,
}

impl Tier {
    pub fn name(self) -> &'static str {
        match self {
            Tier::Green => "green",
            Tier::Yellow => "yellow",
            Tier::Red => "red",
            Tier::Blocked => "blocked",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PathList {
    One(String),
    Many(Vec<String>),
}

impl PathList {
    pub fn entries(&self) -> Vec<String> {
        match self {
            PathList::One(one) => vec![one.clone()],
            PathList::Many(many) => many.clone(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    pub tier: Tier,
    pub desc: String,
    pub paths: BTreeMap<String, PathList>,
    #[serde(rename = "match", skip_serializing_if = "Option::is_none", default)]
    pub match_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub require_verify: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub min_age_days: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub native_command: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub recovery_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub busy_processes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub stale_days: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub git_clean: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reason {
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub params: Option<BTreeMap<String, String>>,
}

impl Reason {
    pub fn new(code: &str) -> Reason {
        Reason { code: code.to_string(), params: None }
    }

    pub fn with(code: &str, params: &[(&str, String)]) -> Reason {
        Reason {
            code: code.to_string(),
            params: Some(params.iter().map(|(key, value)| (key.to_string(), value.clone())).collect()),
        }
    }
}

pub fn ser_num<S: Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    if value.fract() == 0.0 && value.abs() < 9e15 {
        serializer.serialize_i64(*value as i64)
    } else {
        serializer.serialize_f64(*value)
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub rule_id: String,
    pub tier: Tier,
    pub desc: String,
    pub path: String,
    pub bytes: u64,
    #[serde(serialize_with = "ser_num")]
    pub mtime: f64,
    #[serde(serialize_with = "ser_num")]
    pub atime: f64,
    #[serde(serialize_with = "ser_num")]
    pub age_days: f64,
    pub verified: bool,
    pub blocked: bool,
    pub note: Vec<Reason>,
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct TierStat {
    pub count: u64,
    pub bytes: u64,
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Totals {
    pub green: TierStat,
    pub yellow: TierStat,
    pub red: TierStat,
    pub blocked: TierStat,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnscannableRule {
    pub rule_id: String,
    pub tier: Tier,
    pub desc: String,
    pub reason: String,
    pub path_patterns: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct UnscannableSummary {
    pub absent: u64,
    pub no_access: u64,
    pub not_supported: u64,
    pub error: u64,
    pub red: u64,
    pub protected: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub schema_version: u64,
    pub findings: Vec<Finding>,
    pub totals: Totals,
    pub reclaimable: u64,
    pub free_before: u64,
    pub platform: String,
    pub scanned_ms: u64,
    pub unscannable: Vec<UnscannableRule>,
    pub unscannable_summary: UnscannableSummary,
    pub ignored_count: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ApplyStatus {
    Deleted,
    Skipped,
    Failed,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyOutcome {
    pub rule_id: String,
    pub tier: Tier,
    pub path: String,
    pub status: ApplyStatus,
    pub bytes: u64,
    pub detail: Option<Reason>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyReport {
    pub schema_version: u64,
    pub outcomes: Vec<ApplyOutcome>,
    pub deleted_bytes: u64,
    pub freed: u64,
    pub free_before: u64,
    pub free_after: u64,
    pub elapsed_ms: u64,
}
