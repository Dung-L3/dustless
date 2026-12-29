pub mod git;
pub mod gradle;
pub mod node;

use crate::types::Rule;
use crate::util::{Ctx, basename};
use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

const CACHE_TTL: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, Default)]
pub struct VerifyResult {
    pub ok: bool,
    pub cause: Option<String>,
    pub params: Option<BTreeMap<String, String>>,
}

impl VerifyResult {
    pub fn pass() -> VerifyResult {
        VerifyResult { ok: true, cause: None, params: None }
    }

    pub fn fail(cause: &str) -> VerifyResult {
        VerifyResult { ok: false, cause: Some(cause.to_string()), params: None }
    }

    pub fn fail_with(cause: &str, params: &[(&str, String)]) -> VerifyResult {
        VerifyResult {
            ok: false,
            cause: Some(cause.to_string()),
            params: Some(params.iter().map(|(key, value)| (key.to_string(), value.clone())).collect()),
        }
    }
}

static CACHE: LazyLock<Mutex<HashMap<String, (Instant, VerifyResult)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn verify(ctx: &Ctx, rule: &Rule, path: &str, fresh: bool) -> VerifyResult {
    if basename(path) == "node_modules" && !node::is_live_dependency_tree(path) {
        return VerifyResult::fail("node_stale");
    }
    match rule.require_verify.as_deref() {
        None => VerifyResult::pass(),
        Some("gradle_version_unused") => {
            let key = format!("gradle:{}", basename(path));
            let mut cache = CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if !fresh {
                if let Some((at, result)) = cache.get(&key) {
                    if at.elapsed() < CACHE_TTL {
                        return result.clone();
                    }
                }
            }
            let result = gradle::gradle_version_unused(ctx, &basename(path), None);
            cache.insert(key, (Instant::now(), result.clone()));
            result
        }
        Some("git_clean") => git::git_clean(path),
        Some("not_in_gitignore") => git::git_ignored(path),
        Some(_) => VerifyResult::pass(),
    }
}
