use crate::SessionMetricsSummary;
use serde::Serialize;
use std::error::Error;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct PaperTradingCampaignConfig {
    pub enabled: bool,
    pub total_orders: u32,
    pub symbol: String,
    pub lots: f64,
    pub action_mode: String,
    pub dry_run: bool,
    pub auto_close_after_test: bool,
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
    pub endpoint: String,
    pub send_timeout_ms: i32,
    pub recv_timeout_ms: i32,
    pub report_file: Option<String>,
    pub stress_disconnect_every: u32,
    pub stress_disconnect_endpoint: String,
    #[serde(default)]
    pub autopilot_enabled: bool,
    #[serde(default)]
    pub autopilot_cycle_interval_ms: u64,
    #[serde(default)]
    pub autopilot_max_cycles: u32,
    /// Enable the Python brain sidecar. Defaults to true (matches ZIVYAR_BRAIN_ENABLED default).
    #[serde(default = "default_true")]
    pub brain_enabled: bool,
    /// Gate mode: when true, HOLD decisions from the brain block order execution.
    /// Defaults to false (brain annotates but does not block).
    #[serde(default)]
    pub brain_gate: bool,
    /// Keep the brain process alive between calls. Defaults to true.
    #[serde(default = "default_true")]
    pub brain_persistent: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Serialize)]
pub struct PaperTradingReport {
    generated_at_ms: u64,
    endpoint: String,
    symbol: String,
    campaign_duration_ms: u64,
    total_orders: u32,
    successful_orders: u32,
    failed_orders: u32,
    success_rate: f64,
    failure_rate: f64,
    throughput_orders_per_second: f64,
    simulated_disconnects: u32,
    min_latency_ms: Option<u64>,
    max_latency_ms: Option<u64>,
    avg_latency_ms: Option<f64>,
    median_latency_ms: Option<u64>,
    latency_stddev_ms: Option<f64>,
    p95_latency_ms: Option<u64>,
    stress_disconnect_every: u32,
    stress_disconnect_endpoint: String,
    session_metrics: SessionMetricsSummary,
}

impl PaperTradingReport {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        endpoint: String,
        symbol: String,
        campaign_duration_ms: u64,
        total_orders: u32,
        successful_orders: u32,
        failed_orders: u32,
        simulated_disconnects: u32,
        min_latency_ms: Option<u64>,
        max_latency_ms: Option<u64>,
        avg_latency_ms: Option<f64>,
        median_latency_ms: Option<u64>,
        latency_stddev_ms: Option<f64>,
        p95_latency_ms: Option<u64>,
        session_metrics: SessionMetricsSummary,
        stress_disconnect_every: u32,
        stress_disconnect_endpoint: String,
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
        let failure_rate = if total_orders == 0 {
            0.0
        } else {
            failed_orders as f64 / total_orders as f64
        };
        let throughput_orders_per_second = if campaign_duration_ms == 0 {
            0.0
        } else {
            total_orders as f64 / (campaign_duration_ms as f64 / 1000.0)
        };

        Self {
            generated_at_ms,
            endpoint,
            symbol,
            campaign_duration_ms,
            total_orders,
            successful_orders,
            failed_orders,
            success_rate,
            failure_rate,
            throughput_orders_per_second,
            simulated_disconnects,
            min_latency_ms,
            max_latency_ms,
            avg_latency_ms,
            median_latency_ms,
            latency_stddev_ms,
            p95_latency_ms,
            stress_disconnect_every,
            stress_disconnect_endpoint,
            session_metrics,
        }
    }

    pub fn load_config(path: &str) -> Result<PaperTradingCampaignConfig, Box<dyn Error + Send + Sync>> {
        let raw = fs::read_to_string(path)?;
        let config = serde_json::from_str::<PaperTradingCampaignConfig>(&raw)?;
        Ok(config)
    }

    pub fn write(&self, path: &str) -> Result<(), Box<dyn Error + Send + Sync>> {
        let serialized = serde_json::to_string_pretty(self)?;
        if let Some(parent) = Path::new(path).parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(path, serialized)?;
        Ok(())
    }

    pub fn p95_latency_ms(&self) -> Option<u64> {
        self.p95_latency_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn sample_session_metrics() -> SessionMetricsSummary {
        SessionMetricsSummary {
            total_orders: 1,
            brain_allow: 1,
            brain_simulate: 0,
            brain_hold: 0,
            skipped_by_brain: 0,
            skipped_by_risk: 0,
            sent_orders: 1,
            successful_orders: 1,
            failed_orders: 0,
            orders_with_market_context: 1,
            orders_without_market_context: 0,
            requested_lots_sum: 0.01,
            adjusted_lots_sum: 0.01,
            avg_confidence: 0.75,
            avg_risk_multiplier: 1.0,
            avg_spread: 0.0001,
            realized_profit_sum: 0.0,
            realized_commission_sum: 0.0,
            realized_swap_sum: 0.0,
            avg_realized_profit: 0.0,
            pnl_samples: 1,
            symbol_stats: HashMap::new(),
            max_failure_streak: 0,
            failure_ratio: 0.0,
            recent_trades: vec![],
        }
    }

    #[test]
    fn write_creates_parent_directories_for_nested_paths() {
        let unique_suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or(0);
        let base_dir = std::env::temp_dir().join(format!("zivyar_paper_trading_test_{unique_suffix}"));
        let report_path = base_dir.join("nested").join("report.json");

        let report = PaperTradingReport::new(
            "tcp://127.0.0.1:5556".to_string(),
            "EURUSD".to_string(),
            1234,
            1,
            1,
            0,
            0,
            Some(10_790),
            Some(10_810),
            Some(1.0),
            Some(1_200),
            Some(15.0),
            Some(1_234),
            sample_session_metrics(),
            0,
            "tcp://127.0.0.1:1".to_string(),
        );

        report
            .write(report_path.to_str().expect("nested report path must be valid UTF-8"))
            .expect("report write should create parent directories");

        let serialized = fs::read_to_string(&report_path).expect("report file should exist");
        assert!(serialized.contains("\"symbol\": \"EURUSD\""));

        let _ = fs::remove_file(&report_path);
        let _ = fs::remove_dir_all(PathBuf::from(&base_dir));
    }
}