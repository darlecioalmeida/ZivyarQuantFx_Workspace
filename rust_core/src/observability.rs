use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationalAlertThresholds {
    pub max_failure_ratio: f64,
    pub max_failure_streak: u32,
    pub max_p95_latency_ms: u64,
    pub min_throughput_ops_per_sec: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct OperationalHealthReport {
    generated_at_ms: u64,
    cycle_index: u32,
    endpoint: String,
    symbol: String,
    paper_trading_enabled: bool,
    autopilot_enabled: bool,
    autopilot_cycle_interval_ms: u64,
    autopilot_max_cycles: u32,
    total_orders: u32,
    successful_orders: u32,
    failed_orders: u32,
    success_rate: f64,
    failure_ratio: f64,
    throughput_orders_per_second: f64,
    p95_latency_ms: Option<u64>,
    avg_latency_ms: Option<f64>,
    median_latency_ms: Option<u64>,
    latency_stddev_ms: Option<f64>,
    max_failure_streak: u32,
    cooldown_active: bool,
    cooldown_remaining_seconds: Option<u64>,
    history_entries: usize,
    alert_triggered: bool,
    alert_reasons: Vec<String>,
}

impl OperationalHealthReport {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cycle_index: u32,
        endpoint: String,
        symbol: String,
        paper_trading_enabled: bool,
        autopilot_enabled: bool,
        autopilot_cycle_interval_ms: u64,
        autopilot_max_cycles: u32,
        total_orders: u32,
        successful_orders: u32,
        failed_orders: u32,
        throughput_orders_per_second: f64,
        p95_latency_ms: Option<u64>,
        avg_latency_ms: Option<f64>,
        median_latency_ms: Option<u64>,
        latency_stddev_ms: Option<f64>,
        max_failure_streak: u32,
        cooldown_active: bool,
        cooldown_remaining_seconds: Option<u64>,
        history_entries: usize,
        alert_triggered: bool,
        alert_reasons: Vec<String>,
    ) -> Self {
        let generated_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis() as u64)
            .unwrap_or(0);
        let success_rate = if total_orders == 0 {
            0.0
        } else {
            successful_orders as f64 / total_orders as f64
        };
        let failure_ratio = if total_orders == 0 {
            0.0
        } else {
            failed_orders as f64 / total_orders as f64
        };

        Self {
            generated_at_ms,
            cycle_index,
            endpoint,
            symbol,
            paper_trading_enabled,
            autopilot_enabled,
            autopilot_cycle_interval_ms,
            autopilot_max_cycles,
            total_orders,
            successful_orders,
            failed_orders,
            success_rate,
            failure_ratio,
            throughput_orders_per_second,
            p95_latency_ms,
            avg_latency_ms,
            median_latency_ms,
            latency_stddev_ms,
            max_failure_streak,
            cooldown_active,
            cooldown_remaining_seconds,
            history_entries,
            alert_triggered,
            alert_reasons,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct OperationalAlertReport {
    generated_at_ms: u64,
    cycle_index: u32,
    endpoint: String,
    symbol: String,
    triggered: bool,
    reasons: Vec<String>,
    failure_ratio: f64,
    max_failure_streak: u32,
    p95_latency_ms: Option<u64>,
    throughput_orders_per_second: f64,
    thresholds: OperationalAlertThresholds,
}

impl OperationalAlertReport {
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate(
        cycle_index: u32,
        endpoint: String,
        symbol: String,
        failure_ratio: f64,
        max_failure_streak: u32,
        p95_latency_ms: Option<u64>,
        throughput_orders_per_second: f64,
        thresholds: OperationalAlertThresholds,
    ) -> Self {
        let mut reasons = Vec::new();

        if failure_ratio > thresholds.max_failure_ratio {
            reasons.push(format!(
                "failure_ratio {:.3} above threshold {:.3}",
                failure_ratio, thresholds.max_failure_ratio
            ));
        }

        if max_failure_streak >= thresholds.max_failure_streak {
            reasons.push(format!(
                "max_failure_streak {} reached threshold {}",
                max_failure_streak, thresholds.max_failure_streak
            ));
        }

        if let Some(p95_latency_ms) = p95_latency_ms {
            if p95_latency_ms > thresholds.max_p95_latency_ms {
                reasons.push(format!(
                    "p95_latency_ms {} above threshold {}",
                    p95_latency_ms, thresholds.max_p95_latency_ms
                ));
            }
        }

        if throughput_orders_per_second < thresholds.min_throughput_ops_per_sec {
            reasons.push(format!(
                "throughput {:.3} below threshold {:.3}",
                throughput_orders_per_second, thresholds.min_throughput_ops_per_sec
            ));
        }

        let triggered = !reasons.is_empty();

        let generated_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis() as u64)
            .unwrap_or(0);

        Self {
            generated_at_ms,
            cycle_index,
            endpoint,
            symbol,
            triggered,
            reasons,
            failure_ratio,
            max_failure_streak,
            p95_latency_ms,
            throughput_orders_per_second,
            thresholds,
        }
    }

    pub fn triggered(&self) -> bool {
        self.triggered
    }

    pub fn reasons(&self) -> &[String] {
        &self.reasons
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignHistoryEntry {
    generated_at_ms: u64,
    cycle_index: u32,
    endpoint: String,
    symbol: String,
    total_orders: u32,
    successful_orders: u32,
    failed_orders: u32,
    failure_ratio: f64,
    max_failure_streak: u32,
    p95_latency_ms: Option<u64>,
    throughput_orders_per_second: f64,
    cooldown_active: bool,
    cooldown_remaining_seconds: Option<u64>,
    alert_triggered: bool,
}

impl CampaignHistoryEntry {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cycle_index: u32,
        endpoint: String,
        symbol: String,
        total_orders: u32,
        successful_orders: u32,
        failed_orders: u32,
        failure_ratio: f64,
        max_failure_streak: u32,
        p95_latency_ms: Option<u64>,
        throughput_orders_per_second: f64,
        cooldown_active: bool,
        cooldown_remaining_seconds: Option<u64>,
        alert_triggered: bool,
    ) -> Self {
        let generated_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis() as u64)
            .unwrap_or(0);

        Self {
            generated_at_ms,
            cycle_index,
            endpoint,
            symbol,
            total_orders,
            successful_orders,
            failed_orders,
            failure_ratio,
            max_failure_streak,
            p95_latency_ms,
            throughput_orders_per_second,
            cooldown_active,
            cooldown_remaining_seconds,
            alert_triggered,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct CampaignHistory {
    entries: Vec<CampaignHistoryEntry>,
    updated_at_ms: Option<u64>,
}

impl CampaignHistory {
    pub fn load(path: &str) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn append_and_prune(&mut self, entry: CampaignHistoryEntry, max_entries: usize) {
        self.entries.push(entry);
        let limit = max_entries.max(1);
        if self.entries.len() > limit {
            let excess = self.entries.len() - limit;
            self.entries.drain(0..excess);
        }
        self.updated_at_ms = Some(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_millis() as u64)
                .unwrap_or(0),
        );
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn latest(&self) -> Option<&CampaignHistoryEntry> {
        self.entries.last()
    }

    pub fn alert_count(&self) -> usize {
        self.entries.iter().filter(|entry| entry.alert_triggered).count()
    }

    pub fn recent_failure_ratio(&self, window: usize) -> Option<f64> {
        let window = window.max(1);
        let recent = self.entries.iter().rev().take(window);
        let mut total_orders = 0_u32;
        let mut failed_orders = 0_u32;

        for entry in recent {
            total_orders += entry.total_orders;
            failed_orders += entry.failed_orders;
        }

        if total_orders == 0 {
            None
        } else {
            Some(failed_orders as f64 / total_orders as f64)
        }
    }

    pub fn write(&self, path: &str) -> Result<(), Box<dyn Error + Send + Sync>> {
        write_json_pretty_file(path, self)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationalHardeningReport {
    generated_at_ms: u64,
    cycle_index: u32,
    endpoint: String,
    symbol: String,
    release_ready: bool,
    release_reasons: Vec<String>,
    current_failure_ratio: f64,
    recent_failure_ratio: Option<f64>,
    p95_latency_ms: Option<u64>,
    throughput_orders_per_second: f64,
    history_entries: usize,
    min_history_entries: usize,
}

impl OperationalHardeningReport {
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate(
        cycle_index: u32,
        endpoint: String,
        symbol: String,
        current_failure_ratio: f64,
        recent_failure_ratio: Option<f64>,
        p95_latency_ms: Option<u64>,
        throughput_orders_per_second: f64,
        history_entries: usize,
        min_history_entries: usize,
        thresholds: &OperationalAlertThresholds,
        alert_triggered: bool,
    ) -> Self {
        let mut release_reasons = Vec::new();

        if history_entries < min_history_entries {
            release_reasons.push(format!(
                "history_entries {} below minimum {}",
                history_entries, min_history_entries
            ));
        }

        if current_failure_ratio > thresholds.max_failure_ratio {
            release_reasons.push(format!(
                "current_failure_ratio {:.3} above threshold {:.3}",
                current_failure_ratio, thresholds.max_failure_ratio
            ));
        }

        if let Some(recent_failure_ratio) = recent_failure_ratio {
            if recent_failure_ratio > thresholds.max_failure_ratio {
                release_reasons.push(format!(
                    "recent_failure_ratio {:.3} above threshold {:.3}",
                    recent_failure_ratio, thresholds.max_failure_ratio
                ));
            }
        }

        if let Some(p95_latency_ms) = p95_latency_ms {
            if p95_latency_ms > thresholds.max_p95_latency_ms {
                release_reasons.push(format!(
                    "p95_latency_ms {} above threshold {}",
                    p95_latency_ms, thresholds.max_p95_latency_ms
                ));
            }
        }

        if throughput_orders_per_second < thresholds.min_throughput_ops_per_sec {
            release_reasons.push(format!(
                "throughput {:.3} below threshold {:.3}",
                throughput_orders_per_second, thresholds.min_throughput_ops_per_sec
            ));
        }

        if alert_triggered {
            release_reasons.push("active alert state present".to_string());
        }

        let release_ready = release_reasons.is_empty();
        let generated_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis() as u64)
            .unwrap_or(0);

        Self {
            generated_at_ms,
            cycle_index,
            endpoint,
            symbol,
            release_ready,
            release_reasons,
            current_failure_ratio,
            recent_failure_ratio,
            p95_latency_ms,
            throughput_orders_per_second,
            history_entries,
            min_history_entries,
        }
    }

    pub fn release_ready(&self) -> bool {
        self.release_ready
    }

    pub fn release_reasons(&self) -> &[String] {
        &self.release_reasons
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseChecklistItem {
    name: String,
    passed: bool,
    detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationalReleaseChecklist {
    generated_at_ms: u64,
    cycle_index: u32,
    endpoint: String,
    symbol: String,
    release_ready: bool,
    items: Vec<ReleaseChecklistItem>,
    blockers: Vec<String>,
    history_entries: usize,
    min_history_entries: usize,
    hardening_ready: bool,
    status_overall_state: String,
}

impl OperationalReleaseChecklist {
    pub fn evaluate(
        cycle_index: u32,
        endpoint: String,
        symbol: String,
        history_entries: usize,
        min_history_entries: usize,
        hardening: &OperationalHardeningReport,
        status: &OperationalStatusSnapshot,
    ) -> Self {
        let mut items = Vec::new();
        let mut blockers = Vec::new();

        let release_ready = hardening.release_ready() && status.overall_state() == "OK";

        let item_smoke = ReleaseChecklistItem {
            name: "smoke_or_monitor_cycle_completed".to_string(),
            passed: history_entries > 0,
            detail: if history_entries > 0 {
                format!("history_entries={}", history_entries)
            } else {
                "no completed campaign history entries".to_string()
            },
        };
        if !item_smoke.passed {
            blockers.push(item_smoke.detail.clone());
        }
        items.push(item_smoke);

        let item_hardening = ReleaseChecklistItem {
            name: "hardening_ready".to_string(),
            passed: hardening.release_ready(),
            detail: if hardening.release_ready() {
                "hardening report ready".to_string()
            } else {
                hardening.release_reasons().join("; ")
            },
        };
        if !item_hardening.passed {
            blockers.push(item_hardening.detail.clone());
        }
        items.push(item_hardening);

        let item_status = ReleaseChecklistItem {
            name: "status_clean".to_string(),
            passed: status.overall_state() == "OK",
            detail: format!(
                "overall_state={} alert_triggered={} release_ready={}",
                status.overall_state(),
                status.alert_triggered,
                status.release_ready
            ),
        };
        if !item_status.passed {
            blockers.push(item_status.detail.clone());
        }
        items.push(item_status);

        let item_history = ReleaseChecklistItem {
            name: "history_persisted".to_string(),
            passed: history_entries >= min_history_entries,
            detail: format!(
                "history_entries={} min_history_entries={}",
                history_entries, min_history_entries
            ),
        };
        if !item_history.passed {
            blockers.push(item_history.detail.clone());
        }
        items.push(item_history);

        let item_alert = ReleaseChecklistItem {
            name: "alert_clear".to_string(),
            passed: !status.alert_triggered,
            detail: if status.alert_triggered {
                status.alert_reasons.join("; ")
            } else {
                "no active alert".to_string()
            },
        };
        if !item_alert.passed {
            blockers.push(item_alert.detail.clone());
        }
        items.push(item_alert);

        let generated_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis() as u64)
            .unwrap_or(0);

        Self {
            generated_at_ms,
            cycle_index,
            endpoint,
            symbol,
            release_ready,
            items,
            blockers,
            history_entries,
            min_history_entries,
            hardening_ready: hardening.release_ready(),
            status_overall_state: status.overall_state().to_string(),
        }
    }

    pub fn release_ready(&self) -> bool {
        self.release_ready
    }

    pub fn blockers(&self) -> &[String] {
        &self.blockers
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationalStatusSnapshot {
    generated_at_ms: u64,
    cycle_index: u32,
    endpoint: String,
    symbol: String,
    overall_state: String,
    paper_trading_enabled: bool,
    autopilot_enabled: bool,
    total_orders: u32,
    successful_orders: u32,
    failed_orders: u32,
    success_rate: f64,
    failure_ratio: f64,
    recent_failure_ratio: Option<f64>,
    throughput_orders_per_second: f64,
    p95_latency_ms: Option<u64>,
    cooldown_active: bool,
    cooldown_remaining_seconds: Option<u64>,
    history_entries: usize,
    history_alert_count: usize,
    alert_triggered: bool,
    alert_reasons: Vec<String>,
    latest_history_cycle_index: Option<u32>,
    latest_history_alert_triggered: Option<bool>,
    release_ready: bool,
    release_reasons: Vec<String>,
}

impl OperationalStatusSnapshot {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cycle_index: u32,
        endpoint: String,
        symbol: String,
        paper_trading_enabled: bool,
        autopilot_enabled: bool,
        total_orders: u32,
        successful_orders: u32,
        failed_orders: u32,
        throughput_orders_per_second: f64,
        p95_latency_ms: Option<u64>,
        cooldown_active: bool,
        cooldown_remaining_seconds: Option<u64>,
        history: &CampaignHistory,
        alert_triggered: bool,
        alert_reasons: Vec<String>,
        recent_failure_ratio: Option<f64>,
        release_ready: bool,
        release_reasons: Vec<String>,
    ) -> Self {
        let generated_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis() as u64)
            .unwrap_or(0);
        let success_rate = if total_orders == 0 {
            0.0
        } else {
            successful_orders as f64 / total_orders as f64
        };
        let failure_ratio = if total_orders == 0 {
            0.0
        } else {
            failed_orders as f64 / total_orders as f64
        };
        let latest_history_cycle_index = history.latest().map(|entry| entry.cycle_index);
        let latest_history_alert_triggered = history.latest().map(|entry| entry.alert_triggered);
        let history_alert_count = history.alert_count();
        let overall_state = if alert_triggered {
            "WARN"
        } else if history.entries.is_empty() {
            "MISSING"
        } else {
            "OK"
        }
        .to_string();

        Self {
            generated_at_ms,
            cycle_index,
            endpoint,
            symbol,
            overall_state,
            paper_trading_enabled,
            autopilot_enabled,
            total_orders,
            successful_orders,
            failed_orders,
            success_rate,
            failure_ratio,
            recent_failure_ratio,
            throughput_orders_per_second,
            p95_latency_ms,
            cooldown_active,
            cooldown_remaining_seconds,
            history_entries: history.len(),
            history_alert_count,
            alert_triggered,
            alert_reasons,
            latest_history_cycle_index,
            latest_history_alert_triggered,
            release_ready,
            release_reasons,
        }
    }

    pub fn overall_state(&self) -> &str {
        &self.overall_state
    }

    pub fn release_ready(&self) -> bool {
        self.release_ready
    }

    pub fn release_reasons(&self) -> &[String] {
        &self.release_reasons
    }
}

pub fn write_json_pretty_file<T: Serialize>(path: &str, value: &T) -> Result<(), Box<dyn Error + Send + Sync>> {
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let serialized = serde_json::to_string_pretty(value)?;
    fs::write(path, serialized)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("zivyar_{label}_{suffix}"))
    }

    #[test]
    fn write_json_pretty_file_creates_parent_directories() {
        let base_dir = unique_temp_dir("observability_write");
        let file_path = base_dir.join("nested").join("health.json");

        write_json_pretty_file(
            file_path.to_str().expect("path should be valid UTF-8"),
            &OperationalAlertThresholds {
                max_failure_ratio: 0.25,
                max_failure_streak: 3,
                max_p95_latency_ms: 1_500,
                min_throughput_ops_per_sec: 0.5,
            },
        )
        .expect("write should succeed");

        assert!(file_path.exists());

        let _ = fs::remove_file(&file_path);
        let _ = fs::remove_dir_all(&base_dir);
    }

    #[test]
    fn campaign_history_prunes_old_entries() {
        let mut history = CampaignHistory::default();
        for cycle_index in 1..=4 {
            history.append_and_prune(
                CampaignHistoryEntry::new(
                    cycle_index,
                    "tcp://127.0.0.1:5556".to_string(),
                    "EURUSD".to_string(),
                    5,
                    4,
                    1,
                    0.2,
                    1,
                    Some(1_200),
                    2.0,
                    false,
                    None,
                    false,
                ),
                2,
            );
        }

        assert_eq!(history.len(), 2);
    }

    #[test]
    fn alert_report_triggers_on_threshold_breaches() {
        let report = OperationalAlertReport::evaluate(
            1,
            "tcp://127.0.0.1:5556".to_string(),
            "EURUSD".to_string(),
            0.75,
            4,
            Some(2_000),
            0.25,
            OperationalAlertThresholds {
                max_failure_ratio: 0.25,
                max_failure_streak: 3,
                max_p95_latency_ms: 1_500,
                min_throughput_ops_per_sec: 0.5,
            },
        );

        assert!(report.triggered);
        assert!(!report.reasons.is_empty());
    }

    #[test]
    fn campaign_history_reports_recent_trend_metrics() {
        let mut history = CampaignHistory::default();
        history.append_and_prune(
            CampaignHistoryEntry::new(
                1,
                "tcp://127.0.0.1:5556".to_string(),
                "EURUSD".to_string(),
                5,
                5,
                0,
                0.0,
                0,
                Some(1_000),
                2.0,
                false,
                None,
                false,
            ),
            10,
        );
        history.append_and_prune(
            CampaignHistoryEntry::new(
                2,
                "tcp://127.0.0.1:5556".to_string(),
                "EURUSD".to_string(),
                5,
                4,
                1,
                0.2,
                1,
                Some(1_200),
                1.5,
                false,
                None,
                true,
            ),
            10,
        );

        assert_eq!(history.latest().map(|entry| entry.cycle_index), Some(2));
        assert_eq!(history.alert_count(), 1);
        assert_eq!(history.recent_failure_ratio(2), Some(0.1));
    }

    #[test]
    fn operational_status_snapshot_serializes() {
        let mut history = CampaignHistory::default();
        history.append_and_prune(
            CampaignHistoryEntry::new(
                3,
                "tcp://127.0.0.1:5556".to_string(),
                "EURUSD".to_string(),
                5,
                5,
                0,
                0.0,
                0,
                Some(900),
                2.5,
                false,
                None,
                false,
            ),
            10,
        );

        let snapshot = OperationalStatusSnapshot::new(
            3,
            "tcp://127.0.0.1:5556".to_string(),
            "EURUSD".to_string(),
            true,
            true,
            5,
            5,
            0,
            2.5,
            Some(900),
            false,
            None,
            &history,
            false,
            Vec::new(),
            history.recent_failure_ratio(3),
            true,
            Vec::new(),
        );

        let serialized = serde_json::to_string(&snapshot).expect("snapshot should serialize");
        assert!(serialized.contains("\"overall_state\":\"OK\""));
    }

    #[test]
    fn hardening_report_marks_release_ready_when_metrics_are_healthy() {
        let report = OperationalHardeningReport::evaluate(
            4,
            "tcp://127.0.0.1:5556".to_string(),
            "EURUSD".to_string(),
            0.0,
            Some(0.0),
            Some(800),
            2.0,
            6,
            5,
            &OperationalAlertThresholds {
                max_failure_ratio: 0.25,
                max_failure_streak: 3,
                max_p95_latency_ms: 1_500,
                min_throughput_ops_per_sec: 0.5,
            },
            false,
        );

        assert!(report.release_ready());
        assert!(report.release_reasons().is_empty());
    }

    #[test]
    fn release_checklist_is_ready_when_hardening_and_status_are_clean() {
        let mut history = CampaignHistory::default();
        history.append_and_prune(
            CampaignHistoryEntry::new(
                4,
                "tcp://127.0.0.1:5556".to_string(),
                "EURUSD".to_string(),
                1,
                1,
                0,
                0.0,
                0,
                Some(700),
                1.5,
                false,
                None,
                false,
            ),
            10,
        );

        let hardening = OperationalHardeningReport::evaluate(
            4,
            "tcp://127.0.0.1:5556".to_string(),
            "EURUSD".to_string(),
            0.0,
            Some(0.0),
            Some(700),
            1.5,
            history.len(),
            1,
            &OperationalAlertThresholds {
                max_failure_ratio: 0.25,
                max_failure_streak: 3,
                max_p95_latency_ms: 1_500,
                min_throughput_ops_per_sec: 0.5,
            },
            false,
        );

        let status = OperationalStatusSnapshot::new(
            4,
            "tcp://127.0.0.1:5556".to_string(),
            "EURUSD".to_string(),
            true,
            true,
            1,
            1,
            0,
            1.5,
            Some(700),
            false,
            None,
            &history,
            false,
            Vec::new(),
            history.recent_failure_ratio(3),
            hardening.release_ready(),
            Vec::new(),
        );

        let checklist = OperationalReleaseChecklist::evaluate(
            4,
            "tcp://127.0.0.1:5556".to_string(),
            "EURUSD".to_string(),
            history.len(),
            1,
            &hardening,
            &status,
        );

        assert!(checklist.release_ready());
        assert!(checklist.blockers().is_empty());
    }
}