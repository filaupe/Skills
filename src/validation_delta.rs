//! Comparison of complete validation reports. No project writes.
use crate::validate::{Issue, Report, ValidationContext};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    path::Path,
};

const MAX_BYTES: u64 = 32 * 1024 * 1024;
#[derive(Deserialize)]
struct Baseline {
    diagnostic_schema: u32,
    context: ValidationContext,
    error_count: usize,
    warning_count: usize,
    truncated: bool,
    errors: Vec<Issue>,
    warnings: Vec<Issue>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Counts {
    pub baseline: usize,
    pub preexisting: usize,
    pub introduced: usize,
    pub resolved: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Comparison {
    pub errors: Counts,
    pub warnings: Counts,
}
fn compare_issues(before: Vec<Issue>, after: &mut [Issue]) -> Counts {
    // Match exact diagnostic identity, ignoring only shifted line numbers.
    // Count multiplicity, so one existing issue cannot mask several new ones.
    let baseline = before.len();
    let mut old: BTreeMap<(String, String, String), usize> = BTreeMap::new();
    for i in before {
        *old.entry((i.path, i.code, i.message)).or_default() += 1;
    }
    let mut preexisting = 0;
    for i in after.iter_mut() {
        let n = old
            .entry((i.path.clone(), i.code.clone(), i.message.clone()))
            .or_default();
        if *n > 0 {
            *n -= 1;
            preexisting += 1;
            i.baseline_state = Some("preexisting".into());
        } else {
            i.baseline_state = Some("introduced".into());
        }
    }
    Counts {
        baseline,
        preexisting,
        introduced: after.len() - preexisting,
        resolved: baseline - preexisting,
    }
}
pub fn compare(path: &Path, current: &mut Report) -> Result<(), String> {
    // Host-supplied explicit path; never accessible through MCP.
    let meta = fs::symlink_metadata(path).map_err(|e| format!("baseline: {e}"))?;
    if !meta.is_file() || crate::scope::unsafe_metadata(&meta) || meta.len() > MAX_BYTES {
        return Err("baseline must be a plain JSON report of at most 32 MiB".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|e| e.to_string())?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("baseline size limit exceeded".into());
    }
    let before: Baseline =
        serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes))
            .map_err(|e| format!("invalid baseline JSON: {e}"))?;
    if before.diagnostic_schema != 1 || current.diagnostic_schema != 1 {
        return Err("baseline must use the current diagnostic schema".into());
    }
    if before.truncated
        || current.truncated
        || before.error_count != before.errors.len()
        || before.warning_count != before.warnings.len()
        || current.error_count != current.errors.len()
        || current.warning_count != current.warnings.len()
    {
        return Err("comparison requires complete reports; increase --max-issues".into());
    }
    if before.context != current.context {
        return Err("baseline requires the same hub, scopes, exclusions, thresholds, --allow-legacy mode and --link-root policy".into());
    }
    current.comparison = Some(Comparison {
        errors: compare_issues(before.errors, &mut current.errors),
        warnings: compare_issues(before.warnings, &mut current.warnings),
    });
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn issue(line: usize) -> Issue {
        Issue {
            code: "broken_link".into(),
            path: "docs/a.md".into(),
            line: Some(line),
            message: "same target".into(),
            baseline_state: None,
        }
    }
    #[test]
    fn multiplicity_and_shifted_lines() {
        let mut after = vec![issue(3), issue(4), issue(5)];
        let delta = compare_issues(vec![issue(1), issue(2)], &mut after);
        assert_eq!(
            (delta.preexisting, delta.introduced, delta.resolved),
            (2, 1, 0)
        );
        assert_eq!(after[2].baseline_state.as_deref(), Some("introduced"));
    }
}
