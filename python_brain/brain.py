#!/usr/bin/env python3
"""Simple Python brain sidecar for ZivyarQuantFx.

Reads an order JSON payload from stdin and emits a JSON signal.
The first version is intentionally deterministic so it can be used
for integration tests and latency baselines.
"""

from __future__ import annotations

import argparse
import json
import sys
from dataclasses import dataclass
from typing import Any, Dict, Optional


@dataclass
class BrainSignal:
    decision: str
    confidence: float
    risk_multiplier: float
    strategy_version: str
    notes: str
    request_id: Optional[int] = None
    client_ts_ms: Optional[int] = None
    market_regime: Optional[str] = None

    def to_dict(self) -> Dict[str, Any]:
        payload = {
            "decision": self.decision,
            "confidence": self.confidence,
            "risk_multiplier": self.risk_multiplier,
            "strategy_version": self.strategy_version,
            "notes": self.notes,
        }

        if self.request_id is not None:
            payload["request_id"] = self.request_id
        if self.client_ts_ms is not None:
            payload["client_ts_ms"] = self.client_ts_ms
        if self.market_regime is not None:
            payload["market_regime"] = self.market_regime

        return payload


def _parse_bool(value: Any, default: bool = False) -> bool:
    if isinstance(value, bool):
        return value
    if value is None:
        return default
    if isinstance(value, (int, float)):
        return bool(value)

    text = str(value).strip().lower()
    if text in {"true", "1", "yes", "on"}:
        return True
    if text in {"false", "0", "no", "off"}:
        return False
    return default


def _safe_float(value: Any) -> Optional[float]:
    if value is None:
        return None
    try:
        return float(value)
    except (TypeError, ValueError):
        return None


def _market_regime(hurst: Optional[float], atr: Optional[float], spread: Optional[float]) -> str:
    if hurst is not None:
        if hurst > 0.58:
            regime = "TREND"
        elif hurst < 0.42:
            regime = "MEAN_REVERT"
        else:
            regime = "NEUTRAL"
    else:
        regime = "UNKNOWN"

    if spread is not None and spread > 0.00020:
        regime = f"{regime}_WIDE"
    elif atr is not None and atr >= 0.00100:
        regime = f"{regime}_VOLATILE"

    return regime


def evaluate(order: Dict[str, Any]) -> BrainSignal:
    symbol = str(order.get("symbol", "")).upper()
    action = str(order.get("action", "")).upper()
    lots = _safe_float(order.get("lots")) or 0.0
    dry_run = _parse_bool(order.get("dry_run"), False)
    auto_close = _parse_bool(order.get("auto_close_after_test"), True)
    request_id = order.get("request_id")
    client_ts_ms = order.get("client_ts_ms")
    market_context = order.get("market_context") or {}

    confidence = 0.55
    risk_multiplier = 1.0
    notes = ["deterministic-phase-3", "phase_3_enhanced"]

    bid = _safe_float(market_context.get("bid"))
    ask = _safe_float(market_context.get("ask"))
    spread = _safe_float(market_context.get("spread"))
    atr = _safe_float(market_context.get("atr"))
    hurst = _safe_float(market_context.get("hurst"))
    session = str(market_context.get("session", "")).upper()

    if bid is not None and ask is not None:
        try:
            market_spread = abs(float(ask) - float(bid))
            if market_spread > 0:
                spread = market_spread
        except (TypeError, ValueError):
            pass

    if spread is not None:
        spread = float(spread)
        if spread <= 0.00005:
            confidence += 0.10
            notes.append("tight_spread")
        elif spread <= 0.00020:
            confidence += 0.04
            notes.append("normal_spread")
        else:
            confidence -= 0.12
            risk_multiplier *= 0.80
            notes.append("wide_spread")

    if atr is not None:
        atr = float(atr)
        if atr <= 0.00030:
            confidence += 0.05
            notes.append("low_atr")
        elif atr >= 0.00100:
            confidence -= 0.08
            risk_multiplier *= 0.85
            notes.append("high_atr")

    if hurst is not None:
        hurst = float(hurst)
        if hurst > 0.55:
            confidence += 0.07
            notes.append("trend_regime")
        elif hurst < 0.45:
            confidence -= 0.05
            risk_multiplier *= 0.90
            notes.append("mean_reversion_regime")

    if session in {"LONDON", "NEW_YORK"}:
        confidence += 0.03
        notes.append(f"session_{session.lower()}")
    elif session in {"ASIA", "TOKYO"}:
        confidence -= 0.03
        notes.append(f"session_{session.lower()}")

    if lots <= 0.01:
        confidence += 0.18
        notes.append("micro_lot")
    elif lots <= 0.10:
        confidence += 0.08
        notes.append("small_lot")
    else:
        confidence -= 0.12
        risk_multiplier *= 0.75
        notes.append("larger_lot")

    if symbol.startswith("XAU"):
        risk_multiplier *= 0.70
        confidence -= 0.05
        notes.append("gold_volatility")

    market_regime = _market_regime(hurst, atr, spread)
    notes.append(f"regime_{market_regime.lower()}")

    if action == "BUY":
        confidence += 0.02
    elif action == "SELL":
        confidence += 0.02
    else:
        return BrainSignal(
            decision="HOLD",
            confidence=0.0,
            risk_multiplier=0.0,
            strategy_version="python-brain-0.1",
            notes="invalid_action",
            request_id=int(request_id) if isinstance(request_id, (int, float)) else None,
            client_ts_ms=int(client_ts_ms) if isinstance(client_ts_ms, (int, float)) else None,
            market_regime=market_regime,
        )

    if dry_run:
        decision = "SIMULATE"
        notes.append("dry_run")
    elif auto_close:
        decision = "ALLOW"
        notes.append("auto_close_enabled")
    else:
        decision = "HOLD"
        notes.append("auto_close_disabled")

    confidence = max(0.0, min(confidence, 0.99))
    risk_multiplier = max(0.1, min(risk_multiplier, 1.25))

    return BrainSignal(
        decision=decision,
        confidence=confidence,
        risk_multiplier=risk_multiplier,
        strategy_version="python-brain-0.1",
        notes=";".join(notes),
        request_id=int(request_id) if isinstance(request_id, (int, float)) else None,
        client_ts_ms=int(client_ts_ms) if isinstance(client_ts_ms, (int, float)) else None,
        market_regime=market_regime,
    )


def handle_payload(raw: str) -> Dict[str, Any]:
    payload = raw.strip()
    if not payload:
        return BrainSignal(
            decision="HOLD",
            confidence=0.0,
            risk_multiplier=0.0,
            strategy_version="python-brain-0.1",
            notes="empty_input",
            market_regime="UNKNOWN",
        ).to_dict()

    order = json.loads(payload)
    return evaluate(order).to_dict()


def serve() -> int:
    for raw in sys.stdin:
        try:
            signal = handle_payload(raw)
        except Exception as exc:  # pragma: no cover - defensive fallback
            signal = BrainSignal(
                decision="HOLD",
                confidence=0.0,
                risk_multiplier=0.0,
                strategy_version="python-brain-0.1",
                notes=f"error:{exc.__class__.__name__}",
                market_regime="UNKNOWN",
            ).to_dict()

        print(json.dumps(signal, separators=(",", ":")), flush=True)

    return 0


def main() -> int:
    parser = argparse.ArgumentParser(add_help=False)
    parser.add_argument("--serve", action="store_true")
    args, _ = parser.parse_known_args()

    if args.serve:
        return serve()

    signal = handle_payload(sys.stdin.read())
    print(json.dumps(signal, separators=(",", ":")))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
