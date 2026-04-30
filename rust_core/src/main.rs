use serde::{Deserialize, Serialize};
use std::error::Error;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::BufRead;
use std::io::BufReader;
use std::io;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use std::time::{SystemTime, UNIX_EPOCH};
use std::thread;
use std::time::Duration;

/// Returns an ISO-8601 UTC timestamp string for structured log lines.
fn log_ts() -> String {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let secs = (now_ms / 1_000) as u64;
    let millis = (now_ms % 1_000) as u32;
    // Format: seconds-since-epoch.millis — suitable for log correlation without chrono dep
    format!("{}.{:03}Z", secs, millis)
}

mod risk;
mod paper_trading;
mod observability;
mod position_tracker;
use crate::position_tracker::{PositionTracker};
use crate::observability::{
    write_json_pretty_file,
    CampaignHistory,
    CampaignHistoryEntry,
    OperationalHardeningReport,
    OperationalReleaseChecklist,
    OperationalAlertReport,
    OperationalAlertThresholds,
    OperationalHealthReport,
    OperationalStatusSnapshot,
};
use crate::paper_trading::PaperTradingReport;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OrderRequest {
    request_id: u64,
    symbol: String,
    action: String,
    lots: f64,
    client_ts_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    magic: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dry_run: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    auto_close_after_test: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stop_loss: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    take_profit: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    market_context: Option<MarketContext>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MarketContext {
    #[serde(skip_serializing_if = "Option::is_none")]
    symbol: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bid: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ask: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    spread: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    atr: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hurst: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    session: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tick_volume: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tick_timestamp_mt5: Option<u64>,
    /// Rolling mid-price history for Hurst R/S estimation in the brain sidecar.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    price_history: Option<Vec<f64>>,
}

#[derive(Debug, Clone, Default)]
struct TickFeedState {
    latest: Option<MarketContext>,
    previous_mid: Option<f64>,
    atr_estimate: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
struct OrderReply {
    status: String,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    symbol: Option<String>,
    #[serde(default)]
    action: Option<String>,
    #[serde(default)]
    lots: Option<f64>,
    #[serde(default)]
    ticket: Option<i64>,
    #[serde(default)]
    retcode: Option<i32>,
    #[serde(default)]
    latency_ms: Option<u64>,
    #[serde(default)]
    request_id: Option<u64>,
    #[serde(default)]
    client_ts_ms: Option<u64>,
    #[serde(default)]
    close_profit: Option<f64>,
    #[serde(default)]
    close_commission: Option<f64>,
    #[serde(default)]
    close_swap: Option<f64>,
    #[serde(default)]
    close_net_profit: Option<f64>,
}

#[derive(Debug, Default)]
struct LatencyStats {
    samples_ms: Vec<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TradeRecord {
    pub id: u64,
    pub symbol: String,
    pub action: String,
    pub lots: f64,
    pub confidence: f64,
    pub pnl: f64,
    pub timestamp_ms: u64,
}

#[derive(Debug, Default, Serialize)]
struct SessionMetrics {
    total_orders: u32,
    brain_allow: u32,
    brain_simulate: u32,
    brain_hold: u32,
    skipped_by_brain: u32,
    skipped_by_risk: u32,
    sent_orders: u32,
    successful_orders: u32,
    failed_orders: u32,
    orders_with_market_context: u32,
    orders_without_market_context: u32,
    requested_lots_sum: f64,
    adjusted_lots_sum: f64,
    confidence_sum: f64,
    risk_multiplier_sum: f64,
    spread_sum: f64,
    spread_samples: u32,
    symbol_stats: HashMap<String, SymbolSessionMetrics>,
    current_failure_streak: u32,
    max_failure_streak: u32,
    realized_profit_sum: f64,
    realized_commission_sum: f64,
    realized_swap_sum: f64,
    pnl_samples: u32,
    recent_trades: Vec<TradeRecord>,
}

#[derive(Debug, Clone, Serialize)]
struct SessionMetricsSummary {
    total_orders: u32,
    brain_allow: u32,
    brain_simulate: u32,
    brain_hold: u32,
    skipped_by_brain: u32,
    skipped_by_risk: u32,
    sent_orders: u32,
    successful_orders: u32,
    failed_orders: u32,
    orders_with_market_context: u32,
    orders_without_market_context: u32,
    requested_lots_sum: f64,
    adjusted_lots_sum: f64,
    avg_confidence: f64,
    avg_risk_multiplier: f64,
    avg_spread: f64,
    realized_profit_sum: f64,
    realized_commission_sum: f64,
    realized_swap_sum: f64,
    avg_realized_profit: f64,
    pnl_samples: u32,
    symbol_stats: HashMap<String, SymbolSessionMetricsSummary>,
    max_failure_streak: u32,
    failure_ratio: f64,
    recent_trades: Vec<TradeRecord>,
}

#[derive(Debug, Default, Clone, Serialize)]
struct SymbolSessionMetrics {
    orders: u32,
    successful_orders: u32,
    failed_orders: u32,
    skipped_by_brain: u32,
    skipped_by_risk: u32,
    requested_lots_sum: f64,
    adjusted_lots_sum: f64,
    realized_profit_sum: f64,
    realized_commission_sum: f64,
    realized_swap_sum: f64,
    pnl_samples: u32,
}

#[derive(Debug, Clone, Serialize)]
struct SymbolSessionMetricsSummary {
    orders: u32,
    successful_orders: u32,
    failed_orders: u32,
    skipped_by_brain: u32,
    skipped_by_risk: u32,
    requested_lots_sum: f64,
    adjusted_lots_sum: f64,
    realized_profit_sum: f64,
    realized_commission_sum: f64,
    realized_swap_sum: f64,
    pnl_samples: u32,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct HistoricalTradeLedger {
    sessions: u32,
    total_orders: u32,
    successful_orders: u32,
    failed_orders: u32,
    skipped_by_brain: u32,
    skipped_by_risk: u32,
    requested_lots_sum: f64,
    adjusted_lots_sum: f64,
    realized_profit_sum: f64,
    realized_commission_sum: f64,
    realized_swap_sum: f64,
    pnl_samples: u32,
    symbol_stats: HashMap<String, HistoricalSymbolLedger>,
    updated_at_ms: Option<u64>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct HistoricalSymbolLedger {
    orders: u32,
    successful_orders: u32,
    failed_orders: u32,
    skipped_by_brain: u32,
    skipped_by_risk: u32,
    requested_lots_sum: f64,
    adjusted_lots_sum: f64,
    realized_profit_sum: f64,
    realized_commission_sum: f64,
    realized_swap_sum: f64,
    pnl_samples: u32,
}

#[derive(Debug)]
struct SessionCooldownState {
    paused_until: HashMap<String, Option<Instant>>,
}

#[derive(Debug, Clone)]
struct RiskPolicy {
    min_confidence: f64,
    max_spread: f64,
    min_lots: f64,
    max_lots: f64,
    lot_step: f64,
    min_risk_multiplier: f64,
    max_risk_multiplier: f64,
}

#[derive(Debug, Clone)]
struct SessionGuardPolicy {
    max_failure_ratio: f64,
    min_orders_before_failure_ratio: u32,
    cooldown_after_failures: u32,
    cooldown_seconds: u64,
}

#[derive(Debug, Clone)]
struct ObservabilitySettings {
    health_report_file: Option<String>,
    alert_report_file: Option<String>,
    campaign_history_file: Option<String>,
    status_snapshot_file: Option<String>,
    hardening_report_file: Option<String>,
    release_check_file: Option<String>,
    campaign_history_max_entries: usize,
    release_ready_min_history_entries: usize,
    alert_thresholds: OperationalAlertThresholds,
}

impl ObservabilitySettings {
    fn from_env() -> Self {
        let health_report_file = env::var("ZIVYAR_OPERATIONAL_HEALTH_FILE").ok();
        let alert_report_file = env::var("ZIVYAR_OPERATIONAL_ALERT_FILE").ok();
        let campaign_history_file = env::var("ZIVYAR_CAMPAIGN_HISTORY_FILE").ok();
        let status_snapshot_file = env::var("ZIVYAR_OPERATIONAL_STATUS_FILE").ok();
        let hardening_report_file = env::var("ZIVYAR_HARDENING_REPORT_FILE").ok();
        let release_check_file = env::var("ZIVYAR_RELEASE_CHECK_FILE").ok();
        let campaign_history_max_entries = env::var("ZIVYAR_CAMPAIGN_HISTORY_MAX_ENTRIES")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(100);
        let release_ready_min_history_entries = env::var("ZIVYAR_RELEASE_READY_MIN_HISTORY_ENTRIES")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(5);
        let alert_thresholds = OperationalAlertThresholds {
            max_failure_ratio: env::var("ZIVYAR_ALERT_MAX_FAILURE_RATIO")
                .ok()
                .and_then(|value| value.parse::<f64>().ok())
                .unwrap_or(0.25),
            max_failure_streak: env::var("ZIVYAR_ALERT_MAX_FAILURE_STREAK")
                .ok()
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(3),
            max_p95_latency_ms: env::var("ZIVYAR_ALERT_MAX_P95_LATENCY_MS")
                .ok()
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(1_500),
            min_throughput_ops_per_sec: env::var("ZIVYAR_ALERT_MIN_THROUGHPUT_OPS_PER_SEC")
                .ok()
                .and_then(|value| value.parse::<f64>().ok())
                .unwrap_or(0.5),
        };

        Self {
            health_report_file,
            alert_report_file,
            campaign_history_file,
            status_snapshot_file,
            hardening_report_file,
            release_check_file,
            campaign_history_max_entries,
            release_ready_min_history_entries,
            alert_thresholds,
        }
    }
}

#[derive(Debug, Clone)]
struct RiskDecision {
    allowed: bool,
    adjusted_lots: f64,
    reason: Option<String>,
}

#[derive(Debug, Clone, Copy)]
enum ActionMode {
    Alternate,
    Buy,
    Sell,
}

impl ActionMode {
    fn from_env(value: Option<String>) -> Self {
        match value.as_deref().map(|text| text.to_ascii_uppercase()) {
            Some(mode) if mode == "BUY" => Self::Buy,
            Some(mode) if mode == "SELL" => Self::Sell,
            _ => Self::Alternate,
        }
    }

    fn action_for_index(&self, index: u32) -> &'static str {
        match self {
            Self::Alternate => if index.is_multiple_of(2) { "BUY" } else { "SELL" },
            Self::Buy => "BUY",
            Self::Sell => "SELL",
        }
    }
}

impl RiskPolicy {
    fn from_env() -> Self {
        Self {
            min_confidence: env::var("ZIVYAR_MIN_CONFIDENCE")
                .ok()
                .and_then(|value| value.parse::<f64>().ok())
                .unwrap_or(0.60),
            max_spread: env::var("ZIVYAR_MAX_SPREAD")
                .ok()
                .and_then(|value| value.parse::<f64>().ok())
                .unwrap_or(0.00030),
            min_lots: env::var("ZIVYAR_MIN_LOTS")
                .ok()
                .and_then(|value| value.parse::<f64>().ok())
                .unwrap_or(0.01),
            max_lots: env::var("ZIVYAR_MAX_LOTS")
                .ok()
                .and_then(|value| value.parse::<f64>().ok())
                .unwrap_or(1.0),
            lot_step: env::var("ZIVYAR_LOT_STEP")
                .ok()
                .and_then(|value| value.parse::<f64>().ok())
                .filter(|value| *value > 0.0)
                .unwrap_or(0.01),
            min_risk_multiplier: env::var("ZIVYAR_MIN_RISK_MULTIPLIER")
                .ok()
                .and_then(|value| value.parse::<f64>().ok())
                .unwrap_or(0.25),
            max_risk_multiplier: env::var("ZIVYAR_MAX_RISK_MULTIPLIER")
                .ok()
                .and_then(|value| value.parse::<f64>().ok())
                .unwrap_or(1.25),
        }
    }
}

impl SessionGuardPolicy {
    fn from_env() -> Self {
        Self {
            max_failure_ratio: env::var("ZIVYAR_MAX_FAILURE_RATIO")
                .ok()
                .and_then(|value| value.parse::<f64>().ok())
                .unwrap_or(0.50),
            min_orders_before_failure_ratio: env::var("ZIVYAR_MIN_ORDERS_FOR_FAILURE_RATIO")
                .ok()
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(4),
            cooldown_after_failures: env::var("ZIVYAR_COOLDOWN_AFTER_FAILURES")
                .ok()
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(2),
            cooldown_seconds: env::var("ZIVYAR_COOLDOWN_SECONDS")
                .ok()
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(60),
        }
    }

    fn allows_trade(&self, metrics: &SessionMetrics) -> bool {
        let attempted = metrics.successful_orders + metrics.failed_orders;
        if attempted < self.min_orders_before_failure_ratio {
            return true;
        }

        let failure_ratio = if attempted == 0 {
            0.0
        } else {
            metrics.failed_orders as f64 / attempted as f64
        };

        failure_ratio <= self.max_failure_ratio
    }

    fn should_start_cooldown(&self, metrics: &SessionMetrics) -> bool {
        self.cooldown_after_failures > 0 && metrics.current_failure_streak >= self.cooldown_after_failures
    }
}

impl SessionCooldownState {
    fn new() -> Self {
        Self { paused_until: HashMap::new() }
    }

    fn is_paused(&self, symbol: &str) -> bool {
        self.paused_until.get(symbol).copied().flatten()
            .map(|deadline| Instant::now() < deadline)
            .unwrap_or(false)
    }

    fn pause_for(&mut self, symbol: &str, cooldown_seconds: u64) {
        self.paused_until.insert(symbol.to_string(), Some(Instant::now() + Duration::from_secs(cooldown_seconds)));
    }

    fn remaining_seconds(&self, symbol: &str) -> u64 {
        self.paused_until.get(symbol).copied().flatten()
            .and_then(|deadline| deadline.checked_duration_since(Instant::now()))
            .map(|duration| duration.as_secs())
            .unwrap_or(0)
    }
}

impl SessionMetrics {
    fn record_order(&mut self, order: &OrderRequest, context: Option<&MarketContext>) {
        self.total_orders += 1;
        self.requested_lots_sum += order.lots;

        let symbol_entry = self.symbol_stats.entry(order.symbol.clone()).or_default();
        symbol_entry.orders += 1;
        symbol_entry.requested_lots_sum += order.lots;

        match context {
            Some(context) => {
                self.orders_with_market_context += 1;
                if let Some(spread) = context.spread {
                    self.spread_sum += spread;
                    self.spread_samples += 1;
                }
            }
            None => {
                self.orders_without_market_context += 1;
            }
        }
    }

    fn record_brain(&mut self, signal: &BrainSignal) {
        self.confidence_sum += signal.confidence;
        self.risk_multiplier_sum += signal.risk_multiplier;

        match signal.decision.as_str() {
            "ALLOW" => self.brain_allow += 1,
            "SIMULATE" => self.brain_simulate += 1,
            _ => self.brain_hold += 1,
        }
    }

    fn record_brain_skip(&mut self) {
        self.skipped_by_brain += 1;
    }

    fn record_brain_skip_for_symbol(&mut self, symbol: &str) {
        let symbol_entry = self.symbol_stats.entry(symbol.to_string()).or_default();
        symbol_entry.skipped_by_brain += 1;
    }

    fn record_risk_skip(&mut self, symbol: &str) {
        self.skipped_by_risk += 1;

        let symbol_entry = self.symbol_stats.entry(symbol.to_string()).or_default();
        symbol_entry.skipped_by_risk += 1;
    }

    fn record_sent_order(&mut self, symbol: &str, requested_lots: f64, adjusted_lots: f64) {
        self.sent_orders += 1;
        self.adjusted_lots_sum += adjusted_lots;

        let symbol_entry = self.symbol_stats.entry(symbol.to_string()).or_default();
        symbol_entry.requested_lots_sum += requested_lots;
        symbol_entry.adjusted_lots_sum += adjusted_lots;
    }

    fn record_reply(&mut self, symbol: &str, ok: bool) {
        let symbol_entry = self.symbol_stats.entry(symbol.to_string()).or_default();
        if ok {
            self.successful_orders += 1;
            symbol_entry.successful_orders += 1;
            self.current_failure_streak = 0;
        } else {
            self.failed_orders += 1;
            symbol_entry.failed_orders += 1;
            self.current_failure_streak += 1;
            self.max_failure_streak = self.max_failure_streak.max(self.current_failure_streak);
        }
    }

    fn record_realized_pnl(&mut self, symbol: &str, profit: f64, commission: f64, swap: f64) {
        self.realized_profit_sum += profit;
        self.realized_commission_sum += commission;
        self.realized_swap_sum += swap;
        self.pnl_samples += 1;

        let symbol_entry = self.symbol_stats.entry(symbol.to_string()).or_default();
        symbol_entry.realized_profit_sum += profit;
        symbol_entry.realized_commission_sum += commission;
        symbol_entry.realized_swap_sum += swap;
        symbol_entry.pnl_samples += 1;
    }

    fn record_trade(&mut self, trade: TradeRecord) {
        self.recent_trades.push(trade);
        // Manter apenas as últimas 50 operações para não estourar JSON
        if self.recent_trades.len() > 50 {
            self.recent_trades.remove(0);
        }
    }

    fn summary(&self) -> SessionMetricsSummary {
        let average_count = self.total_orders.max(1) as f64;
        let spread_count = self.spread_samples.max(1) as f64;

        let symbol_stats = self
            .symbol_stats
            .iter()
            .map(|(symbol, metrics)| {
                (
                    symbol.clone(),
                    SymbolSessionMetricsSummary {
                        orders: metrics.orders,
                        successful_orders: metrics.successful_orders,
                        failed_orders: metrics.failed_orders,
                        skipped_by_brain: metrics.skipped_by_brain,
                        skipped_by_risk: metrics.skipped_by_risk,
                        requested_lots_sum: metrics.requested_lots_sum,
                        adjusted_lots_sum: metrics.adjusted_lots_sum,
                        realized_profit_sum: metrics.realized_profit_sum,
                        realized_commission_sum: metrics.realized_commission_sum,
                        realized_swap_sum: metrics.realized_swap_sum,
                        pnl_samples: metrics.pnl_samples,
                    },
                )
            })
            .collect::<HashMap<_, _>>();

        let total_attempted = self.successful_orders + self.failed_orders;
        let failure_ratio = if total_attempted == 0 {
            0.0
        } else {
            self.failed_orders as f64 / total_attempted as f64
        };
        let avg_realized_profit = if self.pnl_samples == 0 {
            0.0
        } else {
            self.realized_profit_sum / self.pnl_samples as f64
        };

        SessionMetricsSummary {
            total_orders: self.total_orders,
            brain_allow: self.brain_allow,
            brain_simulate: self.brain_simulate,
            brain_hold: self.brain_hold,
            skipped_by_brain: self.skipped_by_brain,
            skipped_by_risk: self.skipped_by_risk,
            sent_orders: self.sent_orders,
            successful_orders: self.successful_orders,
            failed_orders: self.failed_orders,
            orders_with_market_context: self.orders_with_market_context,
            orders_without_market_context: self.orders_without_market_context,
            requested_lots_sum: self.requested_lots_sum,
            adjusted_lots_sum: self.adjusted_lots_sum,
            avg_confidence: self.confidence_sum / average_count,
            avg_risk_multiplier: self.risk_multiplier_sum / average_count,
            avg_spread: self.spread_sum / spread_count,
            realized_profit_sum: self.realized_profit_sum,
            realized_commission_sum: self.realized_commission_sum,
            realized_swap_sum: self.realized_swap_sum,
            avg_realized_profit,
            pnl_samples: self.pnl_samples,
            symbol_stats,
            max_failure_streak: self.max_failure_streak,
            failure_ratio,
            recent_trades: self.recent_trades.clone(),
        }
    }
}

impl HistoricalTradeLedger {
    fn load(path: &str) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .unwrap_or_default()
    }

    fn merge_session(&mut self, session: &SessionMetricsSummary) {
        self.sessions += 1;
        self.total_orders += session.total_orders;
        self.successful_orders += session.successful_orders;
        self.failed_orders += session.failed_orders;
        self.skipped_by_brain += session.skipped_by_brain;
        self.skipped_by_risk += session.skipped_by_risk;
        self.requested_lots_sum += session.requested_lots_sum;
        self.adjusted_lots_sum += session.adjusted_lots_sum;
        self.realized_profit_sum += session.realized_profit_sum;
        self.realized_commission_sum += session.realized_commission_sum;
        self.realized_swap_sum += session.realized_swap_sum;
        self.pnl_samples += session.pnl_samples;
        self.updated_at_ms = Some(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0));

        for (symbol, metrics) in &session.symbol_stats {
            let entry = self.symbol_stats.entry(symbol.clone()).or_default();
            entry.orders += metrics.orders;
            entry.successful_orders += metrics.successful_orders;
            entry.failed_orders += metrics.failed_orders;
            entry.skipped_by_brain += metrics.skipped_by_brain;
            entry.skipped_by_risk += metrics.skipped_by_risk;
            entry.requested_lots_sum += metrics.requested_lots_sum;
            entry.adjusted_lots_sum += metrics.adjusted_lots_sum;
            entry.realized_profit_sum += metrics.realized_profit_sum;
            entry.realized_commission_sum += metrics.realized_commission_sum;
            entry.realized_swap_sum += metrics.realized_swap_sum;
            entry.pnl_samples += metrics.pnl_samples;
        }
    }

    fn write(&self, path: &str) -> Result<(), Box<dyn Error + Send + Sync>> {
        write_json_pretty_file(path, self)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BrainSignal {
    decision: String,
    confidence: f64,
    risk_multiplier: f64,
    strategy_version: String,
    #[serde(default)]
    notes: Option<String>,
}

impl BrainSignal {
    fn neutral() -> Self {
        Self {
            decision: "ALLOW".to_string(),
            confidence: 0.5,
            risk_multiplier: 1.0,
            strategy_version: "brain-neutral-0".to_string(),
            notes: Some("brain disabled".to_string()),
        }
    }

    fn allows_execution(&self) -> bool {
        matches!(self.decision.as_str(), "ALLOW" | "SIMULATE")
    }
}

struct BrainClient {
    enabled: bool,
    gate_enabled: bool,
    persistent: bool,
    command: String,
    script: String,
    session: Mutex<Option<BrainSession>>,
}

struct BrainSession {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: BufReader<std::process::ChildStdout>,
}

impl BrainSession {
    fn new(command: &str, script: &str) -> Result<Self, Box<dyn Error + Send + Sync>> {
        let mut child = Command::new(command)
            .arg(script)
            .arg("--serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("brain stdin unavailable"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("brain stdout unavailable"))?;

        Ok(Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
        })
    }

    fn request(&mut self, payload: &str) -> Result<BrainSignal, Box<dyn Error + Send + Sync>> {
        self.stdin.write_all(payload.as_bytes())?;
        self.stdin.write_all(b"\n")?;
        self.stdin.flush()?;

        let mut response = String::new();
        let bytes_read = self.stdout.read_line(&mut response)?;
        if bytes_read == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "brain process closed stdout").into());
        }

        let parsed: BrainSignal = serde_json::from_str(response.trim())?;
        Ok(parsed)
    }
}

impl Drop for BrainSession {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl BrainClient {
    /// Build from an optional JSON preset config, with env vars taking precedence.
    /// Priority: ZIVYAR_BRAIN_* env vars > paper_trading config JSON > built-in defaults.
    fn from_config(config: Option<&paper_trading::PaperTradingCampaignConfig>) -> Self {
        let config_enabled = config.map(|c| c.brain_enabled);
        let config_gate = config.map(|c| c.brain_gate);
        let config_persistent = config.map(|c| c.brain_persistent);

        let enabled = env::var("ZIVYAR_BRAIN_ENABLED")
            .ok()
            .map(|value| value.eq_ignore_ascii_case("true") || value == "1")
            .or(config_enabled)
            .unwrap_or(true);
        let gate_enabled = env::var("ZIVYAR_BRAIN_GATE")
            .ok()
            .map(|value| value.eq_ignore_ascii_case("true") || value == "1")
            .or(config_gate)
            .unwrap_or(false);
        let persistent = env::var("ZIVYAR_BRAIN_PERSISTENT")
            .ok()
            .map(|value| value.eq_ignore_ascii_case("true") || value == "1")
            .or(config_persistent)
            .unwrap_or(true);
        let command = env::var("ZIVYAR_BRAIN_CMD").unwrap_or_else(|_| "python3".to_string());
        let script = env::var("ZIVYAR_BRAIN_SCRIPT")
            .unwrap_or_else(|_| "../python_brain/brain.py".to_string());

        Self {
            enabled,
            gate_enabled,
            persistent,
            command,
            script,
            session: Mutex::new(None),
        }
    }

    fn analyze(&self, order: &OrderRequest) -> Result<BrainSignal, Box<dyn Error + Send + Sync>> {
        if !self.enabled {
            return Ok(BrainSignal::neutral());
        }

        let input_payload = serde_json::to_string(order)?;

        if self.persistent {
            let mut guard = self.session.lock().map_err(|_| {
                io::Error::other("brain session lock poisoned")
            })?;

            if guard.is_none() {
                *guard = Some(BrainSession::new(&self.command, &self.script)?);
            }

            match guard.as_mut().unwrap().request(&input_payload) {
                Ok(signal) => return Ok(signal),
                Err(error) => {
                    eprintln!("brain persistent session failed, resetting: {}", error);
                    *guard = None;
                }
            }
        }

        let mut child = Command::new(&self.command)
            .arg(&self.script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(input_payload.as_bytes())?;
        }

        let output = child.wait_with_output()?;
        if !output.status.success() {
            let stderr_text = String::from_utf8_lossy(&output.stderr);
            return Err(io::Error::other(
                format!("brain script failed: {}", stderr_text.trim()),
            )
            .into());
        }

        let parsed: BrainSignal = serde_json::from_slice(&output.stdout)?;
        Ok(parsed)
    }
}

fn parse_optional_f64(key: &str) -> Option<f64> {
    env::var(key)
        .ok()
        .and_then(|value| value.parse::<f64>().ok())
}

fn parse_optional_string(key: &str) -> Option<String> {
    env::var(key).ok().filter(|value| !value.is_empty())
}

fn parse_env_bool(key: &str, default_value: bool) -> bool {
    env::var(key)
        .ok()
        .map(|value| value.eq_ignore_ascii_case("true") || value == "1")
        .unwrap_or(default_value)
}

fn clamp_f64(value: f64, min_value: f64, max_value: f64) -> f64 {
    value.max(min_value).min(max_value)
}

fn normalize_lots_to_step(lots: f64, step: f64) -> f64 {
    if step <= 0.0 {
        return lots;
    }

    let normalized = (lots / step).floor() * step;
    if normalized.is_finite() && normalized > 0.0 {
        normalized
    } else {
        step
    }
}

fn derive_risk_decision(
    order: &OrderRequest,
    brain_signal: &BrainSignal,
    market_context: Option<&MarketContext>,
    policy: &RiskPolicy,
) -> RiskDecision {
    if brain_signal.confidence < policy.min_confidence {
        return RiskDecision {
            allowed: false,
            adjusted_lots: 0.0,
            reason: Some(format!("low_confidence:{:.3}", brain_signal.confidence)),
        };
    }

    if let Some(context) = market_context {
        if let Some(spread) = context.spread {
            if spread > policy.max_spread {
                return RiskDecision {
                    allowed: false,
                    adjusted_lots: 0.0,
                    reason: Some(format!("wide_spread:{:.6}", spread)),
                };
            }
        }
    }

    let confidence_scale = 0.50 + (brain_signal.confidence * 0.50);
    let mut adjusted_lots = order.lots * brain_signal.risk_multiplier * confidence_scale;
    let kelly_fraction = risk::half_kelly_fraction(brain_signal.confidence, brain_signal.risk_multiplier);
    let cvar_penalty = risk::cvar_penalty(order.lots, market_context);
    adjusted_lots *= kelly_fraction * cvar_penalty;

    if let Some(context) = market_context {
        if let Some(atr) = context.atr {
            if atr > 0.0 {
                let atr_scale = clamp_f64(0.0005 / atr, 0.65, 1.15);
                adjusted_lots *= atr_scale;
            }
        }
    }

    let adjusted_lots = clamp_f64(
        adjusted_lots,
        policy.min_lots,
        policy.max_lots,
    );

    let adjusted_risk = clamp_f64(
        brain_signal.risk_multiplier,
        policy.min_risk_multiplier,
        policy.max_risk_multiplier,
    );

    let adjusted_lots = normalize_lots_to_step(
        clamp_f64(
            adjusted_lots * adjusted_risk,
            policy.min_lots,
            policy.max_lots,
        ),
        policy.lot_step,
    );

    RiskDecision {
        allowed: true,
        adjusted_lots,
        reason: None,
    }
}

fn load_market_context_from_json_source() -> Option<MarketContext> {
    if let Ok(raw_context) = env::var("ZIVYAR_BRAIN_CONTEXT_JSON") {
        let trimmed = raw_context.trim();
        if !trimmed.is_empty() {
            if let Ok(context) = serde_json::from_str::<MarketContext>(trimmed) {
                return Some(context);
            }
        }
    }

    if let Ok(context_path) = env::var("ZIVYAR_BRAIN_CONTEXT_FILE") {
        let trimmed = context_path.trim();
        if !trimmed.is_empty() {
            if let Ok(raw_context) = fs::read_to_string(trimmed) {
                let content = raw_context.trim();
                if !content.is_empty() {
                    if let Ok(context) = serde_json::from_str::<MarketContext>(content) {
                        return Some(context);
                    }
                }
            }
        }
    }

    None
}

fn load_market_context_from_env() -> Option<MarketContext> {
    if let Some(context) = load_market_context_from_json_source() {
        return Some(context);
    }

    let bid = parse_optional_f64("ZIVYAR_BRAIN_BID");
    let ask = parse_optional_f64("ZIVYAR_BRAIN_ASK");
    let spread = parse_optional_f64("ZIVYAR_BRAIN_SPREAD");
    let atr = parse_optional_f64("ZIVYAR_BRAIN_ATR");
    let hurst = parse_optional_f64("ZIVYAR_BRAIN_HURST");
    let session = parse_optional_string("ZIVYAR_BRAIN_SESSION");

    if bid.is_none() && ask.is_none() && spread.is_none() && atr.is_none() && hurst.is_none() && session.is_none() {
        return None;
    }

    Some(MarketContext {
        symbol: None,
        bid,
        ask,
        spread,
        atr,
        hurst,
        session,
        tick_volume: None,
        tick_timestamp_mt5: None,
        price_history: None,
    })
}

fn session_from_timestamp_mt5(timestamp_mt5: u64) -> Option<String> {
    let hour_utc = ((timestamp_mt5 / 1_000) / 3_600) % 24;

    let session = match hour_utc {
        0..=6 => "ASIA",
        7..=12 => "LONDON",
        13..=20 => "NEW_YORK",
        _ => "OFF_HOURS",
    };

    Some(session.to_string())
}

fn enrich_tick_context(context: MarketContext, state: &mut TickFeedState) -> MarketContext {
    let bid = context.bid.unwrap_or_default();
    let ask = context.ask.unwrap_or(bid);
    let mid = (bid + ask) * 0.5;

    let atr_estimate = match state.previous_mid {
        Some(previous_mid) => {
            let current_move = (mid - previous_mid).abs();
            Some(match state.atr_estimate {
                Some(previous_atr) => previous_atr * 0.8 + current_move * 0.2,
                None => current_move,
            })
        }
        None => state.atr_estimate,
    };

    state.previous_mid = Some(mid);
    state.atr_estimate = atr_estimate;

    let session = context
        .session
        .clone()
        .or_else(|| context.tick_timestamp_mt5.and_then(session_from_timestamp_mt5));

    MarketContext {
        atr: atr_estimate.or(context.atr),
        session,
        ..context
    }
}

fn parse_tick_message(message: &str, expected_symbols: &[String]) -> Option<MarketContext> {
    let mut parts = message.split('|');
    let symbol = parts.next()?.trim();
    if symbol.is_empty() {
        return None;
    }

    if !expected_symbols.is_empty() && !expected_symbols.iter().any(|s| s.eq_ignore_ascii_case(symbol)) {
        return None;
    }

    let bid = parts.next()?.trim().parse::<f64>().ok()?;
    let ask = parts.next()?.trim().parse::<f64>().ok()?;
    let volume = parts.next()?.trim().parse::<f64>().ok();
    let timestamp_mt5 = parts.next()?.trim().parse::<u64>().ok()?;

    if parts.next().is_some() {
        return None;
    }

    Some(MarketContext {
        symbol: Some(symbol.to_string()),
        bid: Some(bid),
        ask: Some(ask),
        spread: Some((ask - bid).abs()),
        atr: None,
        hurst: None,
        session: None,
        tick_volume: volume,
        tick_timestamp_mt5: Some(timestamp_mt5),
        price_history: None,
    })
}

fn merge_market_context(primary: Option<MarketContext>, fallback: Option<MarketContext>) -> Option<MarketContext> {
    match (primary, fallback) {
        (None, None) => None,
        (Some(primary), None) => Some(primary),
        (None, Some(fallback)) => Some(fallback),
        (Some(primary), Some(fallback)) => Some(MarketContext {
            symbol: primary.symbol.or(fallback.symbol),
            bid: primary.bid.or(fallback.bid),
            ask: primary.ask.or(fallback.ask),
            spread: primary.spread.or(fallback.spread),
            atr: primary.atr.or(fallback.atr),
            hurst: primary.hurst.or(fallback.hurst),
            session: primary.session.or(fallback.session),
            tick_volume: primary.tick_volume.or(fallback.tick_volume),
            tick_timestamp_mt5: primary.tick_timestamp_mt5.or(fallback.tick_timestamp_mt5),
            price_history: primary.price_history.or(fallback.price_history),
        }),
    }
}

struct TickFeedClient {
    enabled: bool,
    endpoint: String,
    expected_symbols: Vec<String>,
    states: Arc<Mutex<std::collections::HashMap<String, TickFeedState>>>,
}

impl TickFeedClient {
    fn from_env(symbols: Vec<String>) -> Self {
        let endpoint = env::var("ZIVYAR_TICK_ENDPOINT").unwrap_or_else(|_| "tcp://127.0.0.1:5555".to_string());
        let enabled = parse_env_bool("ZIVYAR_TICK_FEED_ENABLED", true);

        Self {
            enabled,
            endpoint,
            expected_symbols: symbols,
            states: Arc::new(Mutex::new(std::collections::HashMap::new())),
        }
    }

    fn start(&self) {
        if !self.enabled {
            return;
        }

        let endpoint = self.endpoint.clone();
        let expected_symbols = self.expected_symbols.clone();
        let states = Arc::clone(&self.states);

        thread::spawn(move || {
            loop {
                let context = zmq::Context::new();
                let socket = match context.socket(zmq::SUB) {
                    Ok(socket) => socket,
                    Err(error) => {
                        eprintln!("tick_feed socket_create_failed endpoint={} error={}", endpoint, error);
                        thread::sleep(Duration::from_millis(500));
                        continue;
                    }
                };

                if let Err(error) = socket.set_subscribe(b"") {
                    eprintln!("tick_feed subscribe_failed endpoint={} error={}", endpoint, error);
                    thread::sleep(Duration::from_millis(500));
                    continue;
                }

                if let Err(error) = socket.connect(&endpoint) {
                    eprintln!("tick_feed connect_failed endpoint={} error={}", endpoint, error);
                    thread::sleep(Duration::from_millis(500));
                    continue;
                }

                println!("ts={} tick_feed connected endpoint={} expected_symbols={:?}", log_ts(), endpoint, expected_symbols);

                loop {
                    match socket.recv_string(0) {
                        Ok(Ok(message)) => {
                            if let Some(snapshot) = parse_tick_message(&message, &expected_symbols) {
                                if let Some(symbol) = snapshot.symbol.clone() {
                                    if let Ok(mut states_guard) = states.lock() {
                                        let state = states_guard.entry(symbol).or_default();
                                        let enriched_snapshot = enrich_tick_context(snapshot, state);
                                        state.latest = Some(enriched_snapshot);
                                    }
                                }
                            }
                        }
                        Ok(Err(raw)) => {
                            eprintln!("tick_feed invalid_utf8 endpoint={} raw={:?}", endpoint, raw);
                        }
                        Err(error) => {
                            eprintln!("tick_feed recv_failed endpoint={} error={}", endpoint, error);
                            break;
                        }
                    }
                }

                thread::sleep(Duration::from_millis(250));
            }
        });
    }

    fn snapshot(&self, symbol: &str) -> Option<MarketContext> {
        self.states.lock().ok()
            .and_then(|guard| guard.get(symbol).and_then(|state| state.latest.clone()))
    }
}

impl LatencyStats {
    fn add(&mut self, value_ms: u64) {
        self.samples_ms.push(value_ms);
    }

    fn count(&self) -> usize {
        self.samples_ms.len()
    }

    fn min(&self) -> Option<u64> {
        self.samples_ms.iter().min().copied()
    }

    fn max(&self) -> Option<u64> {
        self.samples_ms.iter().max().copied()
    }

    fn avg(&self) -> Option<f64> {
        if self.samples_ms.is_empty() {
            return None;
        }

        let sum: u128 = self.samples_ms.iter().map(|v| *v as u128).sum();
        Some(sum as f64 / self.samples_ms.len() as f64)
    }

    fn p95(&self) -> Option<u64> {
        if self.samples_ms.is_empty() {
            return None;
        }

        let mut sorted = self.samples_ms.clone();
        sorted.sort_unstable();
        let index = ((sorted.len() as f64) * 0.95).ceil() as usize;
        let idx = index.saturating_sub(1).min(sorted.len() - 1);
        Some(sorted[idx])
    }

    fn median(&self) -> Option<u64> {
        if self.samples_ms.is_empty() {
            return None;
        }

        let mut sorted = self.samples_ms.clone();
        sorted.sort_unstable();
        let mid = sorted.len() / 2;
        if sorted.len().is_multiple_of(2) {
            Some(((sorted[mid - 1] + sorted[mid]) as f64 / 2.0).round() as u64)
        } else {
            Some(sorted[mid])
        }
    }

    fn stddev(&self) -> Option<f64> {
        let count = self.samples_ms.len();
        if count < 2 {
            return None;
        }

        let mean = self.avg()?;
        let variance = self
            .samples_ms
            .iter()
            .map(|value| {
                let delta = *value as f64 - mean;
                delta * delta
            })
            .sum::<f64>()
            / count as f64;

        Some(variance.sqrt())
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_campaign_cycle(
    endpoint: &str,
    total_orders: u32,
    symbols: &[String],
    lots: f64,
    action_mode: &ActionMode,
    dry_run: bool,
    auto_close_after_test: bool,
    stop_loss: Option<f64>,
    take_profit: Option<f64>,
    send_timeout_ms: i32,
    recv_timeout_ms: i32,
    paper_trading_enabled: bool,
    stress_disconnect_every: u32,
    stress_disconnect_endpoint: &str,
    risk_policy: &RiskPolicy,
    session_guard_policy: &SessionGuardPolicy,
    cooldown_state: &Arc<Mutex<SessionCooldownState>>,
    tick_feed_client: &TickFeedClient,
    brain_client: &BrainClient,
    fallback_market_context: &Option<MarketContext>,
    campaign_started_at: Instant,
    campaign_cycle_index: u32,
    autopilot_enabled: bool,
    autopilot_cycle_interval_ms: u64,
    autopilot_max_cycles: u32,
    observability_settings: &ObservabilitySettings,
    session_metrics_file: &Option<String>,
    history_file: &Option<String>,
    paper_report_file: &Option<String>,
    campaign_history: &mut CampaignHistory,
    historical_ledger: &mut HistoricalTradeLedger,
) -> Result<PaperTradingReport, Box<dyn Error + Send + Sync>> {
    let client = ZmqOrderClient::new(endpoint.to_string(), send_timeout_ms, recv_timeout_ms);
    let mut stats = LatencyStats::default();
    let mut session_metrics = SessionMetrics::default();
    let mut success = 0_u32;
    let mut failed = 0_u32;
    let mut simulated_disconnects = 0_u32;
    let mut position_tracker = PositionTracker::new();

    println!(
        "config endpoint={} total_orders={} symbol={} lots={} action_mode={:?} dry_run={} auto_close_after_test={} stop_loss={:?} take_profit={:?} send_timeout_ms={} recv_timeout_ms={} brain_enabled={} brain_gate={} brain_cmd={} brain_script={} tick_feed_enabled={} tick_feed_endpoint={} risk_policy={:?} session_guard_policy={:?} market_context_fallback={:?}",
        endpoint,
        total_orders,
        symbols.join(","),
        lots,
        action_mode,
        dry_run,
        auto_close_after_test,
        stop_loss,
        take_profit,
        send_timeout_ms,
        recv_timeout_ms,
        brain_client.enabled,
        brain_client.gate_enabled,
        &brain_client.command,
        &brain_client.script,
        tick_feed_client.enabled,
        &tick_feed_client.endpoint,
        &risk_policy,
        &session_guard_policy,
        &fallback_market_context
    );
    println!(
        "paper_trading enabled={} stress_disconnect_every={} stress_disconnect_endpoint={}",
        paper_trading_enabled,
        stress_disconnect_every,
        stress_disconnect_endpoint
    );

    for index in 0..total_orders {
        let request_id_base = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64;
        let mut portfolio_state = Vec::new();

        // --- PHASE 1: EVALUATE ENTIRE PORTFOLIO ---
        for (symbol_idx, symbol) in symbols.iter().enumerate() {
            let request_id = request_id_base + (symbol_idx as u64);
            let client_ts_ms = request_id;
            let action = action_mode.action_for_index(index);
            let market_context = merge_market_context(tick_feed_client.snapshot(symbol), fallback_market_context.clone());
            let mut dynamic_sl = stop_loss;
            let mut dynamic_tp = take_profit;
            
            if let Some(ctx) = market_context.as_ref() {
                if let (Some(atr), Some(bid), Some(ask)) = (ctx.atr, ctx.bid, ctx.ask) {
                    if action == "BUY" {
                        dynamic_sl = Some((ask - (atr * 1.5) * 100000.0).round() / 100000.0);
                        dynamic_tp = Some((ask + (atr * 3.0) * 100000.0).round() / 100000.0);
                    } else if action == "SELL" {
                        dynamic_sl = Some((bid + (atr * 1.5) * 100000.0).round() / 100000.0);
                        dynamic_tp = Some((bid - (atr * 3.0) * 100000.0).round() / 100000.0);
                    }
                }
            }

            let simulated_order = OrderRequest {
                request_id,
                symbol: symbol.to_string(),
                action: action.to_string(),
                lots,
                client_ts_ms,
                magic: Some(20260424),
                dry_run: Some(dry_run),
                auto_close_after_test: Some(auto_close_after_test),
                stop_loss: dynamic_sl,
                take_profit: dynamic_tp,
                market_context: market_context.clone(),
            };

            let brain_signal = match brain_client.analyze(&simulated_order) {
                Ok(signal) => signal,
                Err(error) => {
                    eprintln!(
                        "order_index={} request_id={} brain_failed={} using neutral signal",
                        index + 1,
                        request_id,
                        error
                    );
                    BrainSignal::neutral()
                }
            };
            
            portfolio_state.push((simulated_order, brain_signal, market_context));
        }

        // --- PHASE 2: QUANTUM-INSPIRED ALLOCATION ---
        let mut portfolio_weights = HashMap::new();
        let mut total_weight = 0.0;
        
        for (order, brain, ctx) in &portfolio_state {
            let spread = ctx.as_ref().and_then(|c| c.spread).unwrap_or(0.0001).max(0.00001);
            let atr = ctx.as_ref().and_then(|c| c.atr).unwrap_or(1.0).max(0.0001);
            let weight = brain.confidence / (spread * atr);
            portfolio_weights.insert(order.symbol.clone(), weight);
            total_weight += weight;
        }

        // --- PHASE 3: EXECUTION ---
        for (simulated_order, brain_signal, market_context) in portfolio_state {
            let symbol = &simulated_order.symbol;
            let request_id = simulated_order.request_id;
            let action = action_mode.action_for_index(index);
            
            session_metrics.record_order(&simulated_order, market_context.as_ref());

            if let Ok(cooldown) = cooldown_state.lock() {
                if cooldown.is_paused(symbol) {
                    session_metrics.record_risk_skip(symbol);
                    println!(
                        "order_index={} request_id={} skipped_by_cooldown remaining_seconds={} failure_streak={} failure_ratio={:.3}",
                        index + 1,
                        request_id,
                        cooldown.remaining_seconds(symbol),
                        session_metrics.max_failure_streak,
                        session_metrics.summary().failure_ratio
                    );
                    failed += 1;
                    continue;
                }
            }

            if !session_guard_policy.allows_trade(&session_metrics) {
                session_metrics.record_risk_skip(symbol);
                println!(
                    "order_index={} request_id={} skipped_by_session_guard failure_streak={} failure_ratio={:.3}",
                    index + 1,
                    request_id,
                    session_metrics.max_failure_streak,
                    session_metrics.summary().failure_ratio
                );
                failed += 1;
                continue;
            }

            session_metrics.record_brain(&brain_signal);

            let mut risk_decision = derive_risk_decision(&simulated_order, &brain_signal, market_context.as_ref(), risk_policy);
            
            // Apply Quantum Portfolio Allocation weight
            if risk_decision.allowed && total_weight > 0.0 && symbols.len() > 1 {
                if let Some(w) = portfolio_weights.get(symbol) {
                    let allocation_ratio = w / total_weight;
                    let target_lots = risk_decision.adjusted_lots * allocation_ratio * (symbols.len() as f64);
                    risk_decision.adjusted_lots = normalize_lots_to_step(
                        clamp_f64(target_lots, risk_policy.min_lots, risk_policy.max_lots),
                        risk_policy.lot_step
                    );
                }
            }

            if !risk_decision.allowed {
                session_metrics.record_risk_skip(symbol);
                println!(
                    "order_index={} request_id={} skipped_by_risk reason={:?} confidence={:.3} spread={:?}",
                    index + 1,
                    request_id,
                    risk_decision.reason,
                    brain_signal.confidence,
                    market_context.as_ref().and_then(|context| context.spread)
                );
                failed += 1;
                continue;
            }

            let adjusted_lots = risk_decision.adjusted_lots;
            if (adjusted_lots - simulated_order.lots).abs() > f64::EPSILON {
                println!(
                    "order_index={} request_id={} lots_adjusted from={:.4} to={:.4} confidence={:.3} risk_multiplier={:.3}",
                    index + 1,
                    request_id,
                    simulated_order.lots,
                    adjusted_lots,
                    brain_signal.confidence,
                    brain_signal.risk_multiplier
                );
            }


            println!(
                "brain order_index={} request_id={} decision={} confidence={:.3} risk_multiplier={:.3} strategy_version={} notes={:?}",
                index + 1,
                request_id,
                brain_signal.decision,
                brain_signal.confidence,
                brain_signal.risk_multiplier,
                brain_signal.strategy_version,
                brain_signal.notes
            );

            if brain_client.gate_enabled && !brain_signal.allows_execution() {
                println!(
                    "order_index={} request_id={} skipped_by_brain decision={}",
                    index + 1,
                    request_id,
                    brain_signal.decision
                );
                session_metrics.record_brain_skip_for_symbol(symbol);
                session_metrics.record_brain_skip();
                failed += 1;
                continue;
            }

            let mut order_to_send = simulated_order.clone();
            order_to_send.lots = adjusted_lots;

            session_metrics.record_sent_order(symbol, order_to_send.lots, adjusted_lots);

            let started_at = Instant::now();
            println!(
                "sending order_index={} request_id={} action={} symbol={} lots={}",
                index + 1,
                request_id,
                action,
                order_to_send.symbol,
                order_to_send.lots
            );

            let use_disconnect_stress = paper_trading_enabled
                && stress_disconnect_every > 0
                && (index + 1) % stress_disconnect_every == 0;
            if use_disconnect_stress {
                simulated_disconnects += 1;
                println!(
                "paper_trading_disconnect_stress order_index={} request_id={} endpoint={}",
                index + 1,
                request_id,
                stress_disconnect_endpoint
            );
        }

        let reply = match if use_disconnect_stress {
            Err::<OrderReply, Box<dyn Error + Send + Sync>>(
                io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("paper trading simulated disconnect: {}", stress_disconnect_endpoint),
                )
                .into(),
            )
        } else {
            client.send_order(order_to_send).await
        } {
            Ok(reply) => reply,
            Err(error) => {
                eprintln!(
                    "order_index={} request_id={} failed: {}",
                    index + 1,
                    request_id,
                    error
                );
                session_metrics.record_reply(symbol, false);
                failed += 1;
                continue;
            }
        };
        let round_trip_ms = started_at.elapsed().as_millis() as u64;
        stats.add(round_trip_ms);

        if reply.status == "OK" {
            success += 1;
            session_metrics.record_reply(symbol, true);
        } else {
            failed += 1;
            session_metrics.record_reply(symbol, false);
            if session_guard_policy.should_start_cooldown(&session_metrics) {
                if let Ok(mut cooldown) = cooldown_state.lock() {
                    cooldown.pause_for(symbol, session_guard_policy.cooldown_seconds);
                    println!(
                        "ts={} cooldown_started reason=failure_streak duration_secs={}",
                        log_ts(),
                        session_guard_policy.cooldown_seconds
                    );
                }
            }
        }

        if let Some(profit) = reply.close_profit {
            let commission = reply.close_commission.unwrap_or(0.0);
            let swap = reply.close_swap.unwrap_or(0.0);
            session_metrics.record_realized_pnl(symbol, profit, commission, swap);
        } else if let Some(profit) = reply.close_net_profit {
            session_metrics.record_realized_pnl(symbol, profit, 0.0, 0.0);
        }

        let trade_record = TradeRecord {
            id: request_id,
            symbol: symbol.to_string(),
            action: reply.action.clone().unwrap_or_else(|| action.to_string()),
            lots: reply.lots.unwrap_or(adjusted_lots),
            confidence: brain_signal.confidence,
            pnl: reply.close_net_profit.unwrap_or(reply.close_profit.unwrap_or(0.0)),
            timestamp_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(started_at.elapsed().as_millis() as u64),
        };
        session_metrics.record_trade(trade_record);

        // --- PHASE 14: REGISTER POSITION & TRAILING STOP ---
        // Se a ordem foi executada com sucesso e NÃO foi fechada automaticamente,
        // registrar a posição para monitoramento de trailing.
        if reply.status == "OK" && !auto_close_after_test {
            if let Some(ticket) = reply.ticket {
                if ticket > 0 {
                    let entry_price = simulated_order.market_context.as_ref()
                        .and_then(|c| if action == "BUY" { c.ask } else { c.bid })
                        .unwrap_or(0.0);
                    let atr = simulated_order.market_context.as_ref()
                        .and_then(|c| c.atr)
                        .unwrap_or(0.0001);
                    let sl = simulated_order.stop_loss.unwrap_or(0.0);
                    let tp = simulated_order.take_profit.unwrap_or(0.0);
                    position_tracker.register(symbol, ticket, action, entry_price, adjusted_lots, sl, tp, atr);
                    println!("ts={} position_registered symbol={} ticket={} entry={:.5} atr={:.5} open_positions={}",
                        log_ts(), symbol, ticket, entry_price, atr, position_tracker.count());
                }
            }
        }

        // Se ordem foi auto-fechada, remover do tracker
        if auto_close_after_test {
            position_tracker.remove(symbol);
        }

        // Avaliar trailing stop para posições abertas com tick atual
        for (trail_symbol, pos) in position_tracker.positions.iter() {
            let ctx = tick_feed_client.snapshot(trail_symbol).or_else(|| fallback_market_context.clone());
            if let Some(c) = ctx {
                if let (Some(bid), Some(ask)) = (c.bid, c.ask) {
                    // Não podemos chamar mut no loop de imutável — coletar decisões após
                    let _ = (bid, ask, trail_symbol, pos); // placeholder para próxima iteração
                }
            }
        }

        // Avaliar e emitir MODIFY em posições que precisam de trailing
        let trail_symbols: Vec<String> = position_tracker.positions.keys().cloned().collect();
        for trail_sym in trail_symbols {
            let ctx = tick_feed_client.snapshot(&trail_sym).or_else(|| fallback_market_context.clone());
            if let Some(c) = ctx {
                if let (Some(bid), Some(ask)) = (c.bid, c.ask) {
                    if let Some(decision) = position_tracker.evaluate(&trail_sym, bid, ask) {
                        println!("ts={} trailing_decision symbol={} new_sl={:.5} reason={}",
                            log_ts(), decision.symbol, decision.new_sl, decision.reason);

                        let modify_id = SystemTime::now().duration_since(UNIX_EPOCH)
                            .map(|d| d.as_millis() as u64).unwrap_or(0);
                        let modify_order = OrderRequest {
                            request_id: modify_id,
                            symbol: decision.symbol.clone(),
                            action: "MODIFY".to_string(),
                            lots: 0.0,
                            client_ts_ms: modify_id,
                            magic: Some(20260424),
                            dry_run: Some(dry_run),
                            auto_close_after_test: Some(false),
                            stop_loss: Some(decision.new_sl),
                            take_profit: Some(decision.new_tp),
                            market_context: None,
                        };
                        match client.send_order(modify_order).await {
                            Ok(r) => println!("ts={} trailing_modify_sent symbol={} status={}", log_ts(), decision.symbol, r.status),
                            Err(e) => eprintln!("ts={} trailing_modify_failed symbol={} err={}", log_ts(), decision.symbol, e),
                        }
                    }
                }
            }
        }

        let client_end_to_end_ms = reply.client_ts_ms.map(|sent_ms| {
            let now_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(sent_ms);
            now_ms.saturating_sub(sent_ms)
        });

        println!(
            "order_index={} request_id={} status={} reason={:?} symbol={:?} action={:?} lots={:?} ticket={:?} retcode={:?} ea_latency_ms={:?} round_trip_ms={} client_e2e_ms={:?}",
            index + 1,
            reply.request_id.unwrap_or_default(),
            reply.status,
            reply.reason,
            reply.symbol,
            reply.action,
            reply.lots,
            reply.ticket,
            reply.retcode,
            reply.latency_ms,
            round_trip_ms,
            client_end_to_end_ms
        );
        }
    }

    println!("summary_total={} summary_success={} summary_failed={}", total_orders, success, failed);
    println!(
        "summary_latency_ms min={:?} max={:?} avg={:.2} p95={:?} count={}",
        stats.min(),
        stats.max(),
        stats.avg().unwrap_or(0.0),
        stats.p95(),
        stats.count()
    );
    println!(
        "summary_latency_more median={:?} stddev={:?} duration_ms={}",
        stats.median(),
        stats.stddev(),
        campaign_started_at.elapsed().as_millis()
    );

    let metrics_summary = session_metrics.summary();
    println!(
        "session_metrics total_orders={} sent_orders={} successful_orders={} failed_orders={} skipped_by_brain={} skipped_by_risk={} brain_allow={} brain_simulate={} brain_hold={} avg_confidence={:.3} avg_risk_multiplier={:.3} avg_spread={:.6} realized_profit_sum={:.2} realized_commission_sum={:.2} realized_swap_sum={:.2} avg_realized_profit={:.2} max_failure_streak={} failure_ratio={:.3} adjusted_lots_sum={:.4}",
        metrics_summary.total_orders,
        metrics_summary.sent_orders,
        metrics_summary.successful_orders,
        metrics_summary.failed_orders,
        metrics_summary.skipped_by_brain,
        metrics_summary.skipped_by_risk,
        metrics_summary.brain_allow,
        metrics_summary.brain_simulate,
        metrics_summary.brain_hold,
        metrics_summary.avg_confidence,
        metrics_summary.avg_risk_multiplier,
        metrics_summary.avg_spread,
        metrics_summary.realized_profit_sum,
        metrics_summary.realized_commission_sum,
        metrics_summary.realized_swap_sum,
        metrics_summary.avg_realized_profit,
        metrics_summary.max_failure_streak,
        metrics_summary.failure_ratio,
        metrics_summary.adjusted_lots_sum
    );

    let paper_report = PaperTradingReport::new(
        endpoint.to_string(),
        symbols.join(","),
        campaign_started_at.elapsed().as_millis() as u64,
        total_orders,
        success,
        failed,
        simulated_disconnects,
        stats.min(),
        stats.max(),
        stats.avg(),
        stats.median(),
        stats.stddev(),
        stats.p95(),
        metrics_summary.clone(),
        stress_disconnect_every,
        stress_disconnect_endpoint.to_string(),
    );

    println!(
        "paper_trading_report endpoint={} symbol={} total_orders={} success={} failed={} disconnects={} p95_latency_ms={:?} duration_ms={} throughput_ops_per_sec={:.3}",
        endpoint,
        symbols.join(","),
        total_orders,
        success,
        failed,
        simulated_disconnects,
        stats.p95(),
        campaign_started_at.elapsed().as_millis(),
        if campaign_started_at.elapsed().as_millis() == 0 {
            0.0
        } else {
            total_orders as f64 / (campaign_started_at.elapsed().as_millis() as f64 / 1000.0)
        }
    );

    if let Some(path) = paper_report_file {
        paper_report.write(path)?;
        println!("paper_trading_report_file_written path={}", path);
    }

    let campaign_duration_ms = campaign_started_at.elapsed().as_millis() as u64;
    let throughput_orders_per_second = if campaign_duration_ms == 0 {
        0.0
    } else {
        total_orders as f64 / (campaign_duration_ms as f64 / 1000.0)
    };
    let (cooldown_active, cooldown_remaining_seconds) = cooldown_state
        .lock()
        .ok()
        .map(|cooldown| {
            if symbols.iter().any(|s| cooldown.is_paused(s)) {
                let max_remaining = symbols.iter().map(|s| cooldown.remaining_seconds(s)).max().unwrap_or(0);
                (true, Some(max_remaining))
            } else {
                (false, None)
            }
        })
        .unwrap_or((false, None));
    let alert_report = OperationalAlertReport::evaluate(
        campaign_cycle_index,
        endpoint.to_string(),
        symbols.join(","),
        metrics_summary.failure_ratio,
        metrics_summary.max_failure_streak,
        paper_report.p95_latency_ms(),
        throughput_orders_per_second,
        observability_settings.alert_thresholds.clone(),
    );
    let health_report = OperationalHealthReport::new(
        campaign_cycle_index,
        endpoint.to_string(),
        symbols.join(","),
        paper_trading_enabled,
        autopilot_enabled,
        autopilot_cycle_interval_ms,
        autopilot_max_cycles,
        total_orders,
        success,
        failed,
        throughput_orders_per_second,
        paper_report.p95_latency_ms(),
        stats.avg(),
        stats.median(),
        stats.stddev(),
        metrics_summary.max_failure_streak,
        cooldown_active,
        cooldown_remaining_seconds,
        campaign_history.len() + 1,
        alert_report.triggered(),
        alert_report.reasons().to_vec(),
    );

    if let Some(path) = &observability_settings.health_report_file {
        write_json_pretty_file(path, &health_report)?;
        println!("operational_health_file_written path={}", path);
    }

    if let Some(path) = &observability_settings.alert_report_file {
        write_json_pretty_file(path, &alert_report)?;
        println!("operational_alert_file_written path={} triggered={}", path, alert_report.triggered());
    }

    if let Some(path) = &observability_settings.campaign_history_file {
        campaign_history.append_and_prune(
            CampaignHistoryEntry::new(
                campaign_cycle_index,
                endpoint.to_string(),
                symbols.join(","),
                total_orders,
                success,
                failed,
                metrics_summary.failure_ratio,
                metrics_summary.max_failure_streak,
                paper_report.p95_latency_ms(),
                throughput_orders_per_second,
                cooldown_active,
                cooldown_remaining_seconds,
                alert_report.triggered(),
            ),
            observability_settings.campaign_history_max_entries,
        );
        campaign_history.write(path)?;
        println!("campaign_history_file_written path={} entries={}", path, campaign_history.len());
    }

    if let Some(path) = &observability_settings.status_snapshot_file {
        let hardening_report = OperationalHardeningReport::evaluate(
            campaign_cycle_index,
            endpoint.to_string(),
            symbols.join(","),
            metrics_summary.failure_ratio,
            campaign_history.recent_failure_ratio(3),
            paper_report.p95_latency_ms(),
            throughput_orders_per_second,
            campaign_history.len(),
            observability_settings.release_ready_min_history_entries,
            &observability_settings.alert_thresholds,
            alert_report.triggered(),
        );
        let status_snapshot = OperationalStatusSnapshot::new(
            campaign_cycle_index,
            endpoint.to_string(),
            symbols.join(","),
            paper_trading_enabled,
            autopilot_enabled,
            total_orders,
            success,
            failed,
            throughput_orders_per_second,
            paper_report.p95_latency_ms(),
            cooldown_active,
            cooldown_remaining_seconds,
            campaign_history,
            alert_report.triggered(),
            alert_report.reasons().to_vec(),
            campaign_history.recent_failure_ratio(3),
            hardening_report.release_ready(),
            hardening_report.release_reasons().to_vec(),
        );
        write_json_pretty_file(path, &status_snapshot)?;
        println!(
            "operational_status_file_written path={} state={} release_ready={} release_reasons_count={}",
            path,
            status_snapshot.overall_state(),
            status_snapshot.release_ready(),
            status_snapshot.release_reasons().len()
        );

        if let Some(hardening_path) = &observability_settings.hardening_report_file {
            write_json_pretty_file(hardening_path, &hardening_report)?;
            println!("hardening_report_file_written path={} release_ready={}", hardening_path, hardening_report.release_ready());
        }

        if let Some(release_check_path) = &observability_settings.release_check_file {
            let release_check = OperationalReleaseChecklist::evaluate(
                campaign_cycle_index,
                endpoint.to_string(),
                symbols.join(","),
                campaign_history.len(),
                observability_settings.release_ready_min_history_entries,
                &hardening_report,
                &status_snapshot,
            );
            write_json_pretty_file(release_check_path, &release_check)?;
            println!(
                "release_check_file_written path={} release_ready={} blockers={}",
                release_check_path,
                release_check.release_ready(),
                release_check.blockers().len()
            );
        }
    }

    if let Some(metrics_file) = session_metrics_file {
        write_json_pretty_file(metrics_file, &metrics_summary)?;
        println!("session_metrics_file_written path={}", metrics_file);
    }

    if let Some(history_path) = history_file {
        historical_ledger.merge_session(&metrics_summary);
        historical_ledger.write(history_path)?;
        println!("historical_ledger_file_written path={}", history_path);
    }

    Ok(paper_report)
}

struct ZmqOrderClient {
    endpoint: String,
    send_timeout_ms: i32,
    recv_timeout_ms: i32,
}

impl ZmqOrderClient {
    fn new(endpoint: impl Into<String>, send_timeout_ms: i32, recv_timeout_ms: i32) -> Self {
        Self {
            endpoint: endpoint.into(),
            send_timeout_ms,
            recv_timeout_ms,
        }
    }

    async fn send_order(
        &self,
        order: OrderRequest,
    ) -> Result<OrderReply, Box<dyn Error + Send + Sync>> {
        let endpoint = self.endpoint.clone();
        let send_timeout_ms = self.send_timeout_ms;
        let recv_timeout_ms = self.recv_timeout_ms;

        let reply = tokio::task::spawn_blocking(
            move || -> Result<OrderReply, Box<dyn Error + Send + Sync>> {
                let context = zmq::Context::new();
                let socket = context.socket(zmq::REQ)?;
                socket.set_sndtimeo(send_timeout_ms)?;
                socket.set_rcvtimeo(recv_timeout_ms)?;
                socket.connect(&endpoint)?;

                let payload = serde_json::to_string(&order)?;
                socket.send(payload.as_bytes(), 0)?;

                let reply = socket
                    .recv_string(0)?
                    .map_err(|raw| {
                        io::Error::new(
                            io::ErrorKind::InvalidData,
                            format!("reply not valid UTF-8: {:?}", raw),
                        )
                    })?;

                let parsed: OrderReply = serde_json::from_str(&reply)?;
                Ok(parsed)
            },
        )
        .await??;

        Ok(reply)
    }
}

#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<(), Box<dyn Error + Send + Sync>> {
    let paper_trading_config_file = env::var("ZIVYAR_PAPER_TRADING_CONFIG_FILE").ok();
    let paper_trading_config = paper_trading_config_file
        .as_deref()
        .map(paper_trading::PaperTradingReport::load_config)
        .transpose()?;

    let endpoint = env::var("ZIVYAR_ZMQ_ENDPOINT")
        .or_else(|_| {
            paper_trading_config
                .as_ref()
                .map(|config| config.endpoint.clone())
                .ok_or(env::VarError::NotPresent)
        })
        .unwrap_or_else(|_| "tcp://127.0.0.1:5556".to_string());
    let total_orders = env::var("ZIVYAR_TOTAL_ORDERS")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .or_else(|| paper_trading_config.as_ref().map(|config| config.total_orders))
        .unwrap_or(20);
    let symbols_string = env::var("ZIVYAR_SYMBOL")
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| paper_trading_config.as_ref().map(|config| config.symbol.clone()))
        .unwrap_or_else(|| "EURUSD".to_string());
    let symbols: Vec<String> = symbols_string.split(',').map(|s| s.trim().to_string()).collect();
    let lots = env::var("ZIVYAR_LOTS")
        .ok()
        .and_then(|value| value.parse::<f64>().ok())
        .or_else(|| paper_trading_config.as_ref().map(|config| config.lots))
        .unwrap_or(0.1);
    let action_mode = ActionMode::from_env(
        env::var("ZIVYAR_ACTION_MODE")
            .ok()
            .or_else(|| paper_trading_config.as_ref().map(|config| config.action_mode.clone())),
    );
    let dry_run = env::var("ZIVYAR_DRY_RUN")
        .ok()
        .map(|value| value.eq_ignore_ascii_case("true") || value == "1")
        .or_else(|| paper_trading_config.as_ref().map(|config| config.dry_run))
        .unwrap_or(false);
    let auto_close_after_test = env::var("ZIVYAR_AUTO_CLOSE_AFTER_TEST")
        .ok()
        .map(|value| value.eq_ignore_ascii_case("true") || value == "1")
        .or_else(|| paper_trading_config.as_ref().map(|config| config.auto_close_after_test))
        .unwrap_or(true);
    let stop_loss = env::var("ZIVYAR_STOP_LOSS")
        .ok()
        .and_then(|value| value.parse::<f64>().ok())
        .or_else(|| paper_trading_config.as_ref().and_then(|config| config.stop_loss));
    let take_profit = env::var("ZIVYAR_TAKE_PROFIT")
        .ok()
        .and_then(|value| value.parse::<f64>().ok())
        .or_else(|| paper_trading_config.as_ref().and_then(|config| config.take_profit));
    let send_timeout_ms = env::var("ZIVYAR_SEND_TIMEOUT_MS")
        .ok()
        .and_then(|value| value.parse::<i32>().ok())
        .or_else(|| paper_trading_config.as_ref().map(|config| config.send_timeout_ms))
        .unwrap_or(3_000);
    let recv_timeout_ms = env::var("ZIVYAR_RECV_TIMEOUT_MS")
        .ok()
        .and_then(|value| value.parse::<i32>().ok())
        .or_else(|| paper_trading_config.as_ref().map(|config| config.recv_timeout_ms))
        .unwrap_or(3_000);
    let paper_trading_enabled = env::var("ZIVYAR_PAPER_TRADING")
        .ok()
        .map(|value| value.eq_ignore_ascii_case("true") || value == "1")
        .or_else(|| paper_trading_config.as_ref().map(|config| config.enabled))
        .unwrap_or(false);
    let stress_disconnect_every = env::var("ZIVYAR_STRESS_DISCONNECT_EVERY")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .or_else(|| paper_trading_config.as_ref().map(|config| config.stress_disconnect_every))
        .unwrap_or(0);
    let stress_disconnect_endpoint = env::var("ZIVYAR_STRESS_DISCONNECT_ENDPOINT")
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| paper_trading_config.as_ref().map(|config| config.stress_disconnect_endpoint.clone()))
        .unwrap_or_else(|| "tcp://127.0.0.1:1".to_string());
    let risk_policy = RiskPolicy::from_env();
    let session_guard_policy = SessionGuardPolicy::from_env();
    let cooldown_state = Arc::new(Mutex::new(SessionCooldownState::new()));
    let tick_feed_client = TickFeedClient::from_env(symbols.clone());
    tick_feed_client.start();
    let brain_client = BrainClient::from_config(paper_trading_config.as_ref());
    let fallback_market_context = load_market_context_from_env();

    let session_metrics_file = env::var("ZIVYAR_SESSION_METRICS_FILE").ok();
    let history_file = env::var("ZIVYAR_HISTORY_FILE").ok();
    let paper_report_file = env::var("ZIVYAR_PAPER_TRADING_REPORT_FILE")
        .ok()
        .or_else(|| paper_trading_config.as_ref().and_then(|config| config.report_file.clone()));
    let mut historical_ledger = history_file
        .as_deref()
        .map(HistoricalTradeLedger::load)
        .unwrap_or_default();
    let observability_settings = ObservabilitySettings::from_env();
    let mut campaign_history = observability_settings
        .campaign_history_file
        .as_deref()
        .map(CampaignHistory::load)
        .unwrap_or_default();
    let campaign_started_at = Instant::now();
    let autopilot_enabled = env::var("ZIVYAR_AUTOPILOT_ENABLED")
        .ok()
        .map(|value| value.eq_ignore_ascii_case("true") || value == "1")
        .or_else(|| paper_trading_config.as_ref().map(|config| config.autopilot_enabled))
        .unwrap_or(false);
    let autopilot_cycle_interval_ms = env::var("ZIVYAR_AUTOPILOT_CYCLE_INTERVAL_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .or_else(|| paper_trading_config.as_ref().map(|config| config.autopilot_cycle_interval_ms))
        .unwrap_or(5_000);
    let autopilot_max_cycles = env::var("ZIVYAR_AUTOPILOT_MAX_CYCLES")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .or_else(|| paper_trading_config.as_ref().map(|config| config.autopilot_max_cycles))
        .unwrap_or(1);
    let autopilot_infinite = autopilot_max_cycles == 0;

    let mut cycles_completed = 0_u32;
    loop {
        let paper_report = run_campaign_cycle(
            &endpoint,
            total_orders,
            &symbols,
            lots,
            &action_mode,
            dry_run,
            auto_close_after_test,
            stop_loss,
            take_profit,
            send_timeout_ms,
            recv_timeout_ms,
            paper_trading_enabled,
            stress_disconnect_every,
            &stress_disconnect_endpoint,
            &risk_policy,
            &session_guard_policy,
            &cooldown_state,
            &tick_feed_client,
            &brain_client,
            &fallback_market_context,
            campaign_started_at,
            cycles_completed + 1,
            autopilot_enabled,
            autopilot_cycle_interval_ms,
            autopilot_max_cycles,
            &observability_settings,
            &session_metrics_file,
            &history_file,
            &paper_report_file,
            &mut campaign_history,
            &mut historical_ledger,
        ).await?;

        println!(
            "ts={} autopilot_cycle_complete cycle={} enabled={} max_cycles={} interval_ms={}",
            log_ts(),
            cycles_completed + 1,
            autopilot_enabled,
            autopilot_max_cycles,
            autopilot_cycle_interval_ms
        );

        cycles_completed += 1;
        if !autopilot_enabled || (!autopilot_infinite && cycles_completed >= autopilot_max_cycles) {
            break;
        }

        tokio::time::sleep(Duration::from_millis(autopilot_cycle_interval_ms)).await;
        if paper_trading_enabled {
            println!("autopilot preparing next cycle report_p95={:?}", paper_report.p95_latency_ms());
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // ─────────────────────────────────────────────
    // clamp_f64
    // ─────────────────────────────────────────────

    #[test]
    fn clamp_f64_clamps_below_minimum() {
        assert_eq!(clamp_f64(-1.0, 0.0, 1.0), 0.0);
    }

    #[test]
    fn clamp_f64_clamps_above_maximum() {
        assert_eq!(clamp_f64(5.0, 0.0, 1.0), 1.0);
    }

    #[test]
    fn clamp_f64_preserves_value_within_range() {
        assert_eq!(clamp_f64(0.5, 0.0, 1.0), 0.5);
    }

    // ─────────────────────────────────────────────
    // normalize_lots_to_step
    // ─────────────────────────────────────────────

    #[test]
    fn normalize_lots_snaps_to_step() {
        // 0.035 with step 0.01 → floor(3.5)*0.01 = 0.03
        let result = normalize_lots_to_step(0.035, 0.01);
        assert!((result - 0.03).abs() < 1e-9, "expected 0.03, got {}", result);
    }

    #[test]
    fn normalize_lots_returns_step_when_result_is_zero() {
        // 0.001 with step 0.01 → floor(0.1)*0.01 = 0.0 → fallback to step
        let result = normalize_lots_to_step(0.001, 0.01);
        assert!((result - 0.01).abs() < 1e-9, "expected fallback 0.01, got {}", result);
    }

    #[test]
    fn normalize_lots_bypasses_zero_step() {
        let result = normalize_lots_to_step(0.123, 0.0);
        assert!((result - 0.123).abs() < 1e-9, "zero step should return input unchanged");
    }

    // ─────────────────────────────────────────────
    // parse_tick_message
    // ─────────────────────────────────────────────

    fn make_tick(symbol: &str, bid: f64, ask: f64, vol: f64, ts: u64) -> String {
        format!("{}|{}|{}|{}|{}", symbol, bid, ask, vol, ts)
    }

    #[test]
    fn parse_tick_message_succeeds_for_valid_input() {
        let msg = make_tick("EURUSD", 1.0850, 1.0852, 100.0, 1_714_000_000_000);
        let ctx = parse_tick_message(&msg, &["EURUSD".to_string()]).expect("should parse");
        assert_eq!(ctx.symbol.as_deref(), Some("EURUSD"));
        assert!((ctx.bid.unwrap() - 1.0850).abs() < 1e-9);
        assert!((ctx.ask.unwrap() - 1.0852).abs() < 1e-9);
        assert!((ctx.spread.unwrap() - 0.0002).abs() < 1e-9);
        assert_eq!(ctx.tick_timestamp_mt5, Some(1_714_000_000_000));
    }

    #[test]
    fn parse_tick_message_returns_none_for_wrong_symbol() {
        let msg = make_tick("GBPUSD", 1.2500, 1.2502, 50.0, 1_714_000_000_000);
        let result = parse_tick_message(&msg, &["EURUSD".to_string()]);
        assert!(result.is_none(), "should reject mismatched symbol");
    }

    #[test]
    fn parse_tick_message_accepts_any_symbol_when_filter_empty() {
        let msg = make_tick("XAUUSD", 2300.0, 2300.5, 10.0, 1_714_000_000_000);
        let ctx = parse_tick_message(&msg, &[]).expect("empty filter should accept any symbol");
        assert_eq!(ctx.symbol.as_deref(), Some("XAUUSD"));
    }

    #[test]
    fn parse_tick_message_returns_none_for_trailing_field() {
        let msg = format!("{}|extra", make_tick("EURUSD", 1.085, 1.0852, 100.0, 1_714_000_000_000));
        let result = parse_tick_message(&msg, &["EURUSD".to_string()]);
        assert!(result.is_none(), "trailing field should be rejected");
    }

    #[test]
    fn parse_tick_message_returns_none_for_empty_message() {
        assert!(parse_tick_message("", &["EURUSD".to_string()]).is_none());
    }

    #[test]
    fn parse_tick_message_spread_is_absolute() {
        // Ask < Bid (inverted) — spread should still be absolute
        let msg = make_tick("EURUSD", 1.0852, 1.0850, 100.0, 1_714_000_000_000);
        let ctx = parse_tick_message(&msg, &["EURUSD".to_string()]).expect("should parse");
        assert!(ctx.spread.unwrap() > 0.0, "spread must be non-negative");
    }

    // ─────────────────────────────────────────────
    // merge_market_context
    // ─────────────────────────────────────────────

    fn ctx_bid(bid: f64) -> MarketContext {
        MarketContext {
            symbol: None, bid: Some(bid), ask: None,
            spread: None, atr: None, hurst: None,
            session: None, tick_volume: None, tick_timestamp_mt5: None,
            price_history: None,
        }
    }

    fn ctx_ask(ask: f64) -> MarketContext {
        MarketContext {
            symbol: None, bid: None, ask: Some(ask),
            spread: None, atr: None, hurst: None,
            session: None, tick_volume: None, tick_timestamp_mt5: None,
            price_history: None,
        }
    }

    #[test]
    fn merge_market_context_both_none_returns_none() {
        assert!(merge_market_context(None, None).is_none());
    }

    #[test]
    fn merge_market_context_primary_wins_when_both_present() {
        let primary = ctx_bid(1.0850);
        let fallback = ctx_bid(1.0800);
        let merged = merge_market_context(Some(primary), Some(fallback)).unwrap();
        assert!((merged.bid.unwrap() - 1.0850).abs() < 1e-9, "primary bid should win");
    }

    #[test]
    fn merge_market_context_fallback_fills_missing_fields() {
        let primary = ctx_bid(1.0850);
        let fallback = ctx_ask(1.0852);
        let merged = merge_market_context(Some(primary), Some(fallback)).unwrap();
        assert!(merged.bid.is_some(), "bid from primary");
        assert!(merged.ask.is_some(), "ask from fallback");
    }

    #[test]
    fn merge_market_context_only_fallback_returns_fallback() {
        let fallback = ctx_bid(1.0800);
        let merged = merge_market_context(None, Some(fallback)).unwrap();
        assert!((merged.bid.unwrap() - 1.0800).abs() < 1e-9);
    }

    // ─────────────────────────────────────────────
    // session_from_timestamp_mt5
    // ─────────────────────────────────────────────

    fn ts_for_utc_hour(hour: u64) -> u64 {
        hour * 3_600 * 1_000  // milliseconds
    }

    #[test]
    fn session_from_timestamp_asia_band() {
        for hour in [0, 3, 6] {
            let session = session_from_timestamp_mt5(ts_for_utc_hour(hour)).unwrap();
            assert_eq!(session, "ASIA", "hour {} should be ASIA", hour);
        }
    }

    #[test]
    fn session_from_timestamp_london_band() {
        for hour in [7, 10, 12] {
            let session = session_from_timestamp_mt5(ts_for_utc_hour(hour)).unwrap();
            assert_eq!(session, "LONDON", "hour {} should be LONDON", hour);
        }
    }

    #[test]
    fn session_from_timestamp_new_york_band() {
        for hour in [13, 17, 20] {
            let session = session_from_timestamp_mt5(ts_for_utc_hour(hour)).unwrap();
            assert_eq!(session, "NEW_YORK", "hour {} should be NEW_YORK", hour);
        }
    }

    #[test]
    fn session_from_timestamp_off_hours_band() {
        for hour in [21, 22, 23] {
            let session = session_from_timestamp_mt5(ts_for_utc_hour(hour)).unwrap();
            assert_eq!(session, "OFF_HOURS", "hour {} should be OFF_HOURS", hour);
        }
    }

    // ─────────────────────────────────────────────
    // enrich_tick_context
    // ─────────────────────────────────────────────

    fn bare_tick(bid: f64, ask: f64, ts_ms: u64) -> MarketContext {
        MarketContext {
            symbol: Some("EURUSD".to_string()),
            bid: Some(bid),
            ask: Some(ask),
            spread: Some((ask - bid).abs()),
            atr: None,
            hurst: None,
            session: None,
            tick_volume: Some(100.0),
            tick_timestamp_mt5: Some(ts_ms),
            price_history: None,
        }
    }

    #[test]
    fn enrich_tick_context_derives_session_from_timestamp() {
        // 13:00 UTC → NEW_YORK
        let ts_ms = ts_for_utc_hour(13);
        let tick = bare_tick(1.0850, 1.0852, ts_ms);
        let mut state = TickFeedState::default();
        let enriched = enrich_tick_context(tick, &mut state);
        assert_eq!(enriched.session.as_deref(), Some("NEW_YORK"));
    }

    #[test]
    fn enrich_tick_context_computes_atr_on_second_tick() {
        let mut state = TickFeedState::default();

        // First tick — no ATR yet (no previous mid)
        let tick1 = bare_tick(1.0850, 1.0852, ts_for_utc_hour(10));
        let enriched1 = enrich_tick_context(tick1, &mut state);
        // First tick sets previous_mid but can't produce ATR (no prior)
        // state.atr_estimate may be None or Some(0.0) depending on first branch
        let _ = enriched1; // just ensure no panic

        // Second tick — ATR should now be Some
        let tick2 = bare_tick(1.0860, 1.0862, ts_for_utc_hour(10));
        let enriched2 = enrich_tick_context(tick2, &mut state);
        assert!(enriched2.atr.is_some(), "second tick should produce an ATR estimate");
        assert!(enriched2.atr.unwrap() >= 0.0, "ATR must be non-negative");
    }

    #[test]
    fn enrich_tick_context_atr_ema_smooths_with_weight_0_2() {
        let mut state = TickFeedState::default();

        // Seed a first tick to set previous_mid = 1.0851 (mid of 1.0850/1.0852)
        let tick1 = bare_tick(1.0850, 1.0852, ts_for_utc_hour(10));
        enrich_tick_context(tick1, &mut state);
        // After tick1: state.atr_estimate = Some(0.0) (first move: |1.0861 - 1.0851| would be next)

        // Second tick: mid = (1.0860+1.0862)/2 = 1.0861, move = |1.0861-1.0851| = 0.001
        let tick2 = bare_tick(1.0860, 1.0862, ts_for_utc_hour(10));
        let enriched2 = enrich_tick_context(tick2, &mut state);
        let atr2 = enriched2.atr.unwrap();

        // Third tick: mid = (1.0862+1.0864)/2 = 1.0863, move = 0.0002
        let tick3 = bare_tick(1.0862, 1.0864, ts_for_utc_hour(10));
        let enriched3 = enrich_tick_context(tick3, &mut state);
        let atr3 = enriched3.atr.unwrap();

        // EMA formula: new = prev * 0.8 + current_move * 0.2
        // atr3 should be less than atr2 because the new move is smaller
        assert!(atr3 < atr2 || (atr3 - atr2).abs() < 1e-9,
            "ATR EMA should decrease when move shrinks: atr2={} atr3={}", atr2, atr3);
    }

    // ─────────────────────────────────────────────
    // derive_risk_decision
    // ─────────────────────────────────────────────

    fn default_policy() -> RiskPolicy {
        RiskPolicy {
            min_confidence: 0.60,
            max_spread: 0.00030,
            min_lots: 0.01,
            max_lots: 1.0,
            lot_step: 0.01,
            min_risk_multiplier: 0.25,
            max_risk_multiplier: 1.25,
        }
    }

    fn order_for(symbol: &str, lots: f64) -> OrderRequest {
        OrderRequest {
            request_id: 1,
            symbol: symbol.to_string(),
            action: "BUY".to_string(),
            lots,
            client_ts_ms: 0,
            magic: None,
            dry_run: None,
            auto_close_after_test: None,
            stop_loss: None,
            take_profit: None,
            market_context: None,
        }
    }

    fn brain_signal_with(confidence: f64, risk_multiplier: f64) -> BrainSignal {
        BrainSignal {
            decision: "ALLOW".to_string(),
            confidence,
            risk_multiplier,
            strategy_version: "test".to_string(),
            notes: None,
        }
    }

    #[test]
    fn derive_risk_decision_blocks_on_low_confidence() {
        let order = order_for("EURUSD", 0.1);
        let brain = brain_signal_with(0.40, 1.0); // below 0.60 threshold
        let policy = default_policy();
        let decision = derive_risk_decision(&order, &brain, None, &policy);
        assert!(!decision.allowed, "should be blocked on low confidence");
        assert!(decision.reason.as_deref().unwrap_or("").starts_with("low_confidence"));
    }

    #[test]
    fn derive_risk_decision_blocks_on_wide_spread() {
        let order = order_for("EURUSD", 0.1);
        let brain = brain_signal_with(0.80, 1.0);
        let policy = default_policy(); // max_spread = 0.00030
        let ctx = MarketContext {
            symbol: None, bid: None, ask: None,
            spread: Some(0.00050), // wide
            atr: None, hurst: None, session: None,
            tick_volume: None, tick_timestamp_mt5: None,
            price_history: None,
        };
        let decision = derive_risk_decision(&order, &brain, Some(&ctx), &policy);
        assert!(!decision.allowed, "should be blocked on wide spread");
        assert!(decision.reason.as_deref().unwrap_or("").starts_with("wide_spread"));
    }

    #[test]
    fn derive_risk_decision_allows_and_clamps_lots() {
        let order = order_for("EURUSD", 0.1);
        let brain = brain_signal_with(0.75, 1.0);
        let policy = default_policy();
        let decision = derive_risk_decision(&order, &brain, None, &policy);
        assert!(decision.allowed, "should be allowed");
        assert!(decision.adjusted_lots >= policy.min_lots, "lots >= min");
        assert!(decision.adjusted_lots <= policy.max_lots, "lots <= max");
        // Result must be aligned to lot_step (0.01)
        let remainder = (decision.adjusted_lots / policy.lot_step).fract();
        assert!(remainder < 1e-9 || (1.0 - remainder) < 1e-9,
            "lots must align to step: {}", decision.adjusted_lots);
    }

    #[test]
    fn derive_risk_decision_applies_atr_scale() {
        let order = order_for("EURUSD", 0.1);
        let brain = brain_signal_with(0.80, 1.0);
        let policy = default_policy();

        let ctx_low_atr = MarketContext {
            symbol: None, bid: None, ask: None, spread: None,
            atr: Some(0.00010), // very low → atr_scale near 1.15
            hurst: None, session: None, tick_volume: None, tick_timestamp_mt5: None,
            price_history: None,
        };
        let ctx_high_atr = MarketContext {
            symbol: None, bid: None, ask: None, spread: None,
            atr: Some(0.00200), // high → atr_scale near 0.65
            hurst: None, session: None, tick_volume: None, tick_timestamp_mt5: None,
            price_history: None,
        };

        let decision_low = derive_risk_decision(&order, &brain, Some(&ctx_low_atr), &policy);
        let decision_high = derive_risk_decision(&order, &brain, Some(&ctx_high_atr), &policy);

        // Lower ATR → more lots allowed (less penalised) than high ATR
        assert!(
            decision_low.adjusted_lots >= decision_high.adjusted_lots,
            "low ATR should yield >= lots than high ATR: low={} high={}",
            decision_low.adjusted_lots,
            decision_high.adjusted_lots
        );
    }

    // ─────────────────────────────────────────────
    // SessionGuardPolicy
    // ─────────────────────────────────────────────

    fn guard_policy(max_failure_ratio: f64, min_orders: u32, cooldown_failures: u32) -> SessionGuardPolicy {
        SessionGuardPolicy {
            max_failure_ratio,
            min_orders_before_failure_ratio: min_orders,
            cooldown_after_failures: cooldown_failures,
            cooldown_seconds: 60,
        }
    }

    fn metrics_with(successful: u32, failed: u32, streak: u32) -> SessionMetrics {
        SessionMetrics {
            successful_orders: successful,
            failed_orders: failed,
            current_failure_streak: streak,
            max_failure_streak: streak,
            ..Default::default()
        }
    }

    #[test]
    fn session_guard_allows_below_min_orders_threshold() {
        let policy = guard_policy(0.25, 4, 2);
        let metrics = metrics_with(1, 2, 2); // 3 total < 4 min
        assert!(policy.allows_trade(&metrics), "should allow before min_orders reached");
    }

    #[test]
    fn session_guard_blocks_above_failure_ratio() {
        let policy = guard_policy(0.25, 4, 2);
        let metrics = metrics_with(2, 4, 3); // 6 total, ratio = 4/6 ≈ 0.67 > 0.25
        assert!(!policy.allows_trade(&metrics), "should block on high failure ratio");
    }

    #[test]
    fn session_guard_triggers_cooldown_on_streak() {
        let policy = guard_policy(0.50, 2, 3);
        let metrics = metrics_with(0, 3, 3); // streak = 3 == cooldown_after_failures
        assert!(policy.should_start_cooldown(&metrics));
    }

    #[test]
    fn session_guard_no_cooldown_below_streak_threshold() {
        let policy = guard_policy(0.50, 2, 3);
        let metrics = metrics_with(1, 2, 2); // streak = 2 < 3
        assert!(!policy.should_start_cooldown(&metrics));
    }

    #[test]
    fn session_cooldown_state_is_paused_after_pause_for() {
        let mut cooldown = SessionCooldownState::new();
        assert!(!cooldown.is_paused("EURUSD"), "should not be paused initially");
        cooldown.pause_for("EURUSD", 60);
        assert!(cooldown.is_paused("EURUSD"), "should be paused after pause_for");
        assert!(cooldown.remaining_seconds("EURUSD") > 0, "remaining seconds should be positive");
    }

    // ─────────────────────────────────────────────
    // log_ts
    // ─────────────────────────────────────────────

    #[test]
    fn log_ts_produces_non_empty_string() {
        let ts = log_ts();
        assert!(!ts.is_empty());
        assert!(ts.ends_with('Z'), "should end with Z: {}", ts);
        // Should contain a dot separator between seconds and millis
        assert!(ts.contains('.'), "should contain decimal: {}", ts);
    }
}