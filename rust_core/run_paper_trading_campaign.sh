#!/bin/sh
set -eu

PRESET="${1:-demo}"
SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

if [ "$PRESET" = "status" ]; then
  STATUS_FILE="${ZIVYAR_OPERATIONAL_STATUS_FILE:-/tmp/zivyar_operational_status.json}"
  HARDENING_FILE="${ZIVYAR_HARDENING_REPORT_FILE:-/tmp/zivyar_hardening_report.json}"
  HEALTH_FILE="${ZIVYAR_OPERATIONAL_HEALTH_FILE:-/tmp/zivyar_operational_health.json}"
  ALERT_FILE="${ZIVYAR_OPERATIONAL_ALERT_FILE:-/tmp/zivyar_operational_alert.json}"
  HISTORY_FILE="${ZIVYAR_CAMPAIGN_HISTORY_FILE:-/tmp/zivyar_campaign_history.json}"

  python3 - "$STATUS_FILE" "$HARDENING_FILE" "$HEALTH_FILE" "$ALERT_FILE" "$HISTORY_FILE" <<'PY'
import json
import sys
from pathlib import Path

status_path = Path(sys.argv[1])
hardening_path = Path(sys.argv[2])
health_path = Path(sys.argv[3])
alert_path = Path(sys.argv[4])
history_path = Path(sys.argv[5])

def load_json(path):
  if not path.exists():
    return None
  try:
    return json.loads(path.read_text())
  except Exception as exc:
    return {"error": f"failed to parse {path}: {exc}"}

health = load_json(health_path)
alert = load_json(alert_path)
history = load_json(history_path)
status = load_json(status_path)
hardening = load_json(hardening_path)

def status_label(status_data, hardening_data, health_data, alert_data, history_data):
  if status_data is not None and "error" not in status_data:
    return status_data.get("overall_state", "UNKNOWN")
  if hardening_data is not None and "error" not in hardening_data:
    if hardening_data.get('release_ready'):
      return "OK"
    return "WARN"
  if health_data is None or alert_data is None or history_data is None:
    return "MISSING"
  if "error" in health_data or "error" in alert_data or "error" in history_data:
    return "BROKEN"
  if alert_data.get('triggered'):
    return "WARN"
  return "OK"

overall_state = status_label(status, hardening, health, alert, history)
print(f"overall_state={overall_state}")

print(f"status_file={status_path}")
if status is None:
  print("status_status=missing")
elif "error" in status:
  print(f"status_status=error detail={status['error']}")
else:
  print(
    "status_status=present "
    f"cycle_index={status.get('cycle_index')} "
    f"symbol={status.get('symbol')} "
    f"history_entries={status.get('history_entries')} "
    f"recent_failure_ratio={status.get('recent_failure_ratio')} "
    f"alert_triggered={status.get('alert_triggered')}"
  )
  reasons = status.get('alert_reasons') or []
  for reason in reasons[:3]:
    print(f"status_alert_reason={reason}")
  if len(reasons) > 3:
    print(f"status_alert_reasons_truncated={len(reasons) - 3}")

print(f"hardening_file={hardening_path}")
if hardening is None:
  print("hardening_status=missing")
elif "error" in hardening:
  print(f"hardening_status=error detail={hardening['error']}")
else:
  release_reasons = hardening.get('release_reasons') or []
  print(
    "hardening_status=present "
    f"release_ready={hardening.get('release_ready')} "
    f"history_entries={hardening.get('history_entries')} "
    f"min_history_entries={hardening.get('min_history_entries')} "
    f"current_failure_ratio={hardening.get('current_failure_ratio')} "
    f"recent_failure_ratio={hardening.get('recent_failure_ratio')}"
  )
  for reason in release_reasons[:3]:
    print(f"hardening_reason={reason}")
  if len(release_reasons) > 3:
    print(f"hardening_reasons_truncated={len(release_reasons) - 3}")

print(f"health_file={health_path}")
if health is None:
  print("health_status=missing")
elif "error" in health:
  print(f"health_status=error detail={health['error']}")
else:
  print(
    "health_status=present "
    f"cycle_index={health.get('cycle_index')} "
    f"symbol={health.get('symbol')} "
    f"total_orders={health.get('total_orders')} "
    f"success_rate={health.get('success_rate')} "
    f"failure_ratio={health.get('failure_ratio')} "
    f"p95_latency_ms={health.get('p95_latency_ms')} "
    f"cooldown_active={health.get('cooldown_active')} "
    f"alert_triggered={health.get('alert_triggered')}"
  )

  if health.get('alert_reasons'):
    print(f"health_alert_reasons_count={len(health.get('alert_reasons') or [])}")

print(f"alert_file={alert_path}")
if alert is None:
  print("alert_status=missing")
elif "error" in alert:
  print(f"alert_status=error detail={alert['error']}")
else:
  reasons = alert.get('reasons') or []
  print(
    "alert_status=present "
    f"triggered={alert.get('triggered')} "
    f"reasons_count={len(reasons)} "
    f"failure_ratio={alert.get('failure_ratio')} "
    f"max_failure_streak={alert.get('max_failure_streak')} "
    f"throughput_orders_per_second={alert.get('throughput_orders_per_second')}"
  )
  for reason in reasons[:3]:
    print(f"alert_reason={reason}")
  if len(reasons) > 3:
    print(f"alert_reasons_truncated={len(reasons) - 3}")

print(f"history_file={history_path}")
if history is None:
  print("history_status=missing")
elif "error" in history:
  print(f"history_status=error detail={history['error']}")
else:
  entries = history.get('entries') or []
  print(f"history_status=present entries={len(entries)} updated_at_ms={history.get('updated_at_ms')}")
  if entries:
    latest = entries[-1]
    print(
      "history_latest "
      f"cycle_index={latest.get('cycle_index')} "
      f"symbol={latest.get('symbol')} "
      f"total_orders={latest.get('total_orders')} "
      f"failed_orders={latest.get('failed_orders')} "
      f"failure_ratio={latest.get('failure_ratio')} "
      f"alert_triggered={latest.get('alert_triggered')}"
    )
PY
  exit 0
fi

if [ "$PRESET" = "release-check" ]; then
  STATUS_FILE="${ZIVYAR_OPERATIONAL_STATUS_FILE:-/tmp/zivyar_operational_status.json}"
  HARDENING_FILE="${ZIVYAR_HARDENING_REPORT_FILE:-/tmp/zivyar_hardening_report.json}"
  RELEASE_CHECK_FILE="${ZIVYAR_RELEASE_CHECK_FILE:-/tmp/zivyar_release_check.json}"

  python3 - "$STATUS_FILE" "$HARDENING_FILE" "$RELEASE_CHECK_FILE" <<'PY'
import json
import sys
from pathlib import Path

status_path = Path(sys.argv[1])
hardening_path = Path(sys.argv[2])
release_check_path = Path(sys.argv[3])

def load_json(path):
  if not path.exists():
    return None
  try:
    return json.loads(path.read_text())
  except Exception as exc:
    return {"error": f"failed to parse {path}: {exc}"}

status = load_json(status_path)
hardening = load_json(hardening_path)
release_check = load_json(release_check_path)

def release_label(status_data, hardening_data, release_check_data):
  if release_check_data is not None and "error" not in release_check_data:
    return "PASS" if release_check_data.get('release_ready') else "BLOCKED"
  if hardening_data is not None and "error" not in hardening_data:
    return "PASS" if hardening_data.get('release_ready') else "BLOCKED"
  if status_data is not None and "error" not in status_data:
    return "PASS" if status_data.get('release_ready') else "BLOCKED"
  return "MISSING"

overall_release = release_label(status, hardening, release_check)
print(f"release_state={overall_release}")

print(f"release_check_file={release_check_path}")
if release_check is None:
  print("release_check_status=missing")
elif "error" in release_check:
  print(f"release_check_status=error detail={release_check['error']}")
else:
  print(
    "release_check_status=present "
    f"cycle_index={release_check.get('cycle_index')} "
    f"symbol={release_check.get('symbol')} "
    f"release_ready={release_check.get('release_ready')} "
    f"history_entries={release_check.get('history_entries')} "
    f"hardening_ready={release_check.get('hardening_ready')} "
    f"status_overall_state={release_check.get('status_overall_state')}"
  )
  blockers = release_check.get('blockers') or []
  for blocker in blockers[:3]:
    print(f"release_blocker={blocker}")
  if len(blockers) > 3:
    print(f"release_blockers_truncated={len(blockers) - 3}")

if release_check is not None and "error" not in release_check:
  sys.exit(0 if release_check.get('release_ready') else 1)
if hardening is not None and "error" not in hardening:
  sys.exit(0 if hardening.get('release_ready') else 1)
if status is not None and "error" not in status:
  sys.exit(0 if status.get('release_ready') else 1)
sys.exit(2)
PY
  exit 0
fi

if [ "$PRESET" = "promote-release" ]; then
  RELEASE_CHECK_FILE="${ZIVYAR_RELEASE_CHECK_FILE:-/tmp/zivyar_release_check.json}"
  PROMOTION_FILE="${ZIVYAR_RELEASE_PROMOTION_FILE:-/tmp/zivyar_release_promotion.json}"

  sh "$SCRIPT_DIR/run_paper_trading_campaign.sh" pre-release

  python3 - "$RELEASE_CHECK_FILE" "$PROMOTION_FILE" <<'PY'
import json
import sys
from pathlib import Path
from datetime import datetime, timezone

release_check_path = Path(sys.argv[1])
promotion_path = Path(sys.argv[2])

if not release_check_path.exists():
  print(f"missing release check artifact: {release_check_path}", file=sys.stderr)
  sys.exit(2)

release_check = json.loads(release_check_path.read_text())
status = "PROMOTED" if release_check.get('release_ready') is True else "BLOCKED"
promotion = {
  "generated_at_ms": int(datetime.now(tz=timezone.utc).timestamp() * 1000),
  "release_ready": release_check.get('release_ready') is True,
  "release_check_file": str(release_check_path),
  "status": status,
  "cycle_index": release_check.get('cycle_index'),
  "endpoint": release_check.get('endpoint'),
  "symbol": release_check.get('symbol'),
  "history_entries": release_check.get('history_entries'),
  "hardening_ready": release_check.get('hardening_ready'),
  "status_overall_state": release_check.get('status_overall_state'),
  "blockers": release_check.get('blockers') or [],
}

promotion_path.parent.mkdir(parents=True, exist_ok=True)
promotion_path.write_text(json.dumps(promotion, indent=2, sort_keys=True) + "\n")
print(f"release_promotion_file_written path={promotion_path} status={status}")
if status != "PROMOTED":
  sys.exit(1)
PY
  exit 0
fi

if [ "$PRESET" = "daily-release" ]; then
  PROMOTION_FILE="${ZIVYAR_RELEASE_PROMOTION_FILE:-/tmp/zivyar_release_promotion.json}"
  DAILY_RELEASE_FILE="${ZIVYAR_DAILY_RELEASE_FILE:-/tmp/zivyar_daily_release.json}"

  sh "$SCRIPT_DIR/run_paper_trading_campaign.sh" promote-release

  python3 - "$PROMOTION_FILE" "$DAILY_RELEASE_FILE" <<'PY'
import json
import sys
from pathlib import Path
from datetime import datetime, timezone

promotion_path = Path(sys.argv[1])
daily_release_path = Path(sys.argv[2])

if not promotion_path.exists():
  print(f"missing promotion artifact: {promotion_path}", file=sys.stderr)
  sys.exit(2)

promotion = json.loads(promotion_path.read_text())
status = "DAILY_RELEASED" if promotion.get('status') == 'PROMOTED' else "DAILY_RELEASE_BLOCKED"
daily_release = {
  "generated_at_ms": int(datetime.now(tz=timezone.utc).timestamp() * 1000),
  "status": status,
  "promotion_file": str(promotion_path),
  "release_ready": promotion.get('release_ready') is True,
  "cycle_index": promotion.get('cycle_index'),
  "endpoint": promotion.get('endpoint'),
  "symbol": promotion.get('symbol'),
  "history_entries": promotion.get('history_entries'),
  "hardening_ready": promotion.get('hardening_ready'),
  "status_overall_state": promotion.get('status_overall_state'),
  "blockers": promotion.get('blockers') or [],
}

daily_release_path.parent.mkdir(parents=True, exist_ok=True)
daily_release_path.write_text(json.dumps(daily_release, indent=2, sort_keys=True) + "\n")
print(f"daily_release_file_written path={daily_release_path} status={status}")
if status != "DAILY_RELEASED":
  sys.exit(1)
PY
  exit 0
fi

case "$PRESET" in
  demo)
    CONFIG_FILE="$SCRIPT_DIR/paper_trading.demo.json"
    ;;
  soak-25)
    CONFIG_FILE="$SCRIPT_DIR/paper_trading.soak_25.json"
    ;;
  soak-50)
    CONFIG_FILE="$SCRIPT_DIR/paper_trading.soak_50.json"
    ;;
  soak-100)
    CONFIG_FILE="$SCRIPT_DIR/paper_trading.soak_100.json"
    ;;
  smoke)
    CONFIG_FILE="$SCRIPT_DIR/paper_trading.smoke.json"
    ;;
  autopilot)
    CONFIG_FILE="$SCRIPT_DIR/paper_trading.autopilot.json"
    ;;
  monitor)
    CONFIG_FILE="$SCRIPT_DIR/paper_trading.monitor.json"
    ;;
  release-check)
    CONFIG_FILE="$SCRIPT_DIR/paper_trading.smoke.json"
    ;;
  pre-release)
    CONFIG_FILE="$SCRIPT_DIR/paper_trading.smoke.json"
    ;;
  promote-release)
    CONFIG_FILE="$SCRIPT_DIR/paper_trading.smoke.json"
    ;;
  daily-release)
    CONFIG_FILE="$SCRIPT_DIR/paper_trading.smoke.json"
    ;;
  *)
    echo "usage: sh $0 [demo|soak-25|soak-50|soak-100|smoke|autopilot|monitor|release-check|pre-release|promote-release|daily-release]" >&2
    exit 2
    ;;
esac

if [ ! -f "$CONFIG_FILE" ]; then
  echo "missing campaign config: $CONFIG_FILE" >&2
  exit 1
fi

unset CARGO_TARGET_DIR
export ZIVYAR_PAPER_TRADING_CONFIG_FILE="$CONFIG_FILE"
export ZIVYAR_OPERATIONAL_HEALTH_FILE="${ZIVYAR_OPERATIONAL_HEALTH_FILE:-/tmp/zivyar_operational_health.json}"
export ZIVYAR_OPERATIONAL_ALERT_FILE="${ZIVYAR_OPERATIONAL_ALERT_FILE:-/tmp/zivyar_operational_alert.json}"
export ZIVYAR_CAMPAIGN_HISTORY_FILE="${ZIVYAR_CAMPAIGN_HISTORY_FILE:-/tmp/zivyar_campaign_history.json}"
export ZIVYAR_OPERATIONAL_STATUS_FILE="${ZIVYAR_OPERATIONAL_STATUS_FILE:-/tmp/zivyar_operational_status.json}"
export ZIVYAR_HARDENING_REPORT_FILE="${ZIVYAR_HARDENING_REPORT_FILE:-/tmp/zivyar_hardening_report.json}"
export ZIVYAR_RELEASE_CHECK_FILE="${ZIVYAR_RELEASE_CHECK_FILE:-/tmp/zivyar_release_check.json}"
export ZIVYAR_RELEASE_PROMOTION_FILE="${ZIVYAR_RELEASE_PROMOTION_FILE:-/tmp/zivyar_release_promotion.json}"
export ZIVYAR_DAILY_RELEASE_FILE="${ZIVYAR_DAILY_RELEASE_FILE:-/tmp/zivyar_daily_release.json}"
export ZIVYAR_CAMPAIGN_HISTORY_MAX_ENTRIES="${ZIVYAR_CAMPAIGN_HISTORY_MAX_ENTRIES:-100}"
export ZIVYAR_ALERT_MAX_FAILURE_RATIO="${ZIVYAR_ALERT_MAX_FAILURE_RATIO:-0.25}"
export ZIVYAR_ALERT_MAX_FAILURE_STREAK="${ZIVYAR_ALERT_MAX_FAILURE_STREAK:-3}"
export ZIVYAR_ALERT_MAX_P95_LATENCY_MS="${ZIVYAR_ALERT_MAX_P95_LATENCY_MS:-1500}"
export ZIVYAR_ALERT_MIN_THROUGHPUT_OPS_PER_SEC="${ZIVYAR_ALERT_MIN_THROUGHPUT_OPS_PER_SEC:-0.5}"

if [ "$PRESET" = "pre-release" ]; then
  sh "$SCRIPT_DIR/run_paper_trading_campaign.sh" smoke
  sh "$SCRIPT_DIR/run_paper_trading_campaign.sh" release-check
  exit 0
fi

exec cargo run --quiet "$@"