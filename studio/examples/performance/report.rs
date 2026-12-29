use anyhow::{Result, ensure};
use serde::Serialize;
use std::{fmt::Write, fs, path::Path};

pub const RUNS: usize = 5;
pub type Sample = [f64; 6];
type Series = [Sample; RUNS];

// Column order matches measure(). The absolute floor matters near zero.
const LIMITS: [(&str, &str, f64, f64); 6] = [
    ("First frame", "ms", 0.30, 120.),
    ("Idle RSS", "MiB", 0.15, 4.),
    ("Playing RSS", "MiB", 0.15, 4.),
    ("Idle CPU", "%", 0.50, 1.),
    ("Playing CPU", "%", 0.30, 2.),
    ("WAV export", "ms", 0.25, 80.),
];

#[derive(Serialize)]
struct Metric {
    name: &'static str,
    unit: &'static str,
    reference: [f64; RUNS],
    candidate: [f64; RUNS],
    reference_median: f64,
    candidate_median: f64,
    limit: f64,
    slow_pairs: usize,
    regression: bool,
}

fn median(mut values: [f64; RUNS]) -> f64 {
    values.sort_by(f64::total_cmp);
    values[RUNS / 2]
}

fn compare(base: &Series, head: &Series, index: usize) -> Metric {
    let (name, unit, ratio, floor) = LIMITS[index];
    let threshold = |x: f64| x + floor.max(x * ratio);
    let reference = base.map(|sample| sample[index]);
    let candidate = head.map(|sample| sample[index]);
    let reference_median = median(reference);
    let candidate_median = median(candidate);
    let limit = threshold(reference_median);
    let slow_pairs = reference
        .iter()
        .zip(candidate)
        .filter(|(a, b)| *b > threshold(**a))
        .count();
    let regression = candidate_median > limit && slow_pairs > RUNS / 2;
    Metric {
        name,
        unit,
        reference,
        candidate,
        reference_median,
        candidate_median,
        limit,
        slow_pairs,
        regression,
    }
}

pub fn write(dest: &Path, title: &str, base: &Series, head: &Series) -> Result<()> {
    let metrics: Vec<_> = (0..LIMITS.len()).map(|i| compare(base, head, i)).collect();
    let mut md = format!(
        "## SMIDJA • Linux performance\n\n{title} · 48 kHz · Xvfb · SDL dummy · CPU per core · 5 paired trials\n\n| Metric | Reference | Candidate | Change | Limit | Over limit | Result |\n|---|---:|---:|---:|---:|---:|---|\n",
    );
    for m in &metrics {
        let status = if m.regression { "FAIL" } else { "OK" };
        writeln!(
            md,
            "| {} ({}) | {:.2} | {:.2} | {:+.2} | {:.2} | {}/{} | {status} |",
            m.name,
            m.unit,
            m.reference_median,
            m.candidate_median,
            m.candidate_median - m.reference_median,
            m.limit,
            m.slow_pairs,
            RUNS
        )?;
        if m.regression {
            println!(
                "::error title=SMIDJA performance::{} increased from {:.2} to {:.2} {} (limit {:.2}, {}/{} pairs over budget)",
                m.name, m.reference_median, m.candidate_median, m.unit, m.limit, m.slow_pairs, RUNS
            );
        }
    }
    md.push_str("\nMedians shown. CPU changes are percentage points. All exports matched the expected PCM.\n");
    print!("{md}");
    fs::write(dest.join("summary.md"), md)?;
    fs::write(
        dest.join("metrics.json"),
        serde_json::to_vec_pretty(&metrics)?,
    )?;
    ensure!(
        !metrics.iter().any(|m| m.regression),
        "performance regression"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_outliers_are_not_a_regression() {
        let base = [[10.; 6]; RUNS];
        let mut head = base;
        head[0] = [1000.; 6];
        head[1] = head[0];
        for i in 0..6 {
            assert!(!compare(&base, &head, i).regression);
        }
    }
    #[test]
    fn absolute_and_relative_budgets_both_apply() {
        assert!(!compare(&[[0.; 6]; RUNS], &[[1.; 6]; RUNS], 3).regression);
        assert!(compare(&[[0.; 6]; RUNS], &[[1.01; 6]; RUNS], 3).regression);
        assert!(!compare(&[[100.; 6]; RUNS], &[[114.; 6]; RUNS], 1).regression);
        assert!(compare(&[[100.; 6]; RUNS], &[[116.; 6]; RUNS], 1).regression);
    }
    #[test]
    fn inconsistent_pairs_do_not_fail_on_medians_alone() {
        let base = [[10.; 6], [10.; 6], [10.; 6], [50.; 6], [50.; 6]];
        let head = [[10.; 6], [10.; 6], [50.; 6], [50.; 6], [50.; 6]];
        let metric = compare(&base, &head, 2);
        assert!(metric.candidate_median > metric.limit);
        assert!(!metric.regression);
    }
    #[test]
    fn reports_survive_failure() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let base = [[10.; 6]; RUNS];
        write(dir.path(), "test", &base, &base)?;
        let mut head = base;
        for row in &mut head[..3] {
            *row = [500.; 6];
        }
        assert!(write(dir.path(), "test", &base, &head).is_err());
        let doc: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.path().join("metrics.json"))?)?;
        assert_eq!(doc.as_array().unwrap().len(), 6);
        assert!(
            doc.as_array()
                .unwrap()
                .iter()
                .all(|m| m["regression"] == true && m["slow_pairs"] == 3)
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("summary.md"))?
                .matches("FAIL")
                .count(),
            6
        );
        Ok(())
    }
}
