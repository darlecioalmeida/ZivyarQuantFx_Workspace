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
import math
import itertools

try:
    import torch
    import torch.nn as nn
    from ncps.torch import LTC
    from ncps.wirings import AutoNCP
    LNN_AVAILABLE = True
except ImportError:
    LNN_AVAILABLE = False

if LNN_AVAILABLE:
    class LNNPredictor(nn.Module):
        def __init__(self, input_size=1, units=8):
            super().__init__()
            wiring = AutoNCP(units, 1) # 1 output
            self.rnn = LTC(input_size, wiring)
            
        def forward(self, x, hx=None):
            out, new_hx = self.rnn(x, hx)
            return out[:, -1, :], new_hx

    _lnn_model = LNNPredictor()
    _lnn_states = {} # Dicionário de Hidden States por símbolo
    import os
    weights_path = os.path.join(os.path.dirname(__file__), "lnn_weights.pt")
    if os.path.exists(weights_path):
        try:
            _lnn_model.load_state_dict(torch.load(weights_path, map_location=torch.device('cpu')))
            # Model loaded successfully
        except Exception:
            pass
    _lnn_model.eval()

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


def _hurst_rs(prices: list) -> Optional[float]:
    """Estimate the Hurst exponent via Rescaled Range (R/S) analysis.

    This is a pure-stdlib implementation that works without NumPy.
    Requires at least 16 price observations for a meaningful estimate.
    Returns None if the series is too short or degenerate.
    """
    n = len(prices)
    if n < 16:
        return None

    # Build log-returns series
    returns = []
    for i in range(1, n):
        if prices[i - 1] <= 0 or prices[i] <= 0:
            continue
        import math
        try:
            returns.append(math.log(prices[i] / prices[i - 1]))
        except (ValueError, ZeroDivisionError):
            continue

    if len(returns) < 8:
        return None

    def _rs_for_window(series: list) -> float:
        """Compute R/S statistic for a single window."""
        m = len(series)
        mean_val = sum(series) / m
        deviations = [x - mean_val for x in series]
        cumulative = []
        running = 0.0
        for d in deviations:
            running += d
            cumulative.append(running)
        r = max(cumulative) - min(cumulative)
        import math
        variance = sum(d * d for d in deviations) / m
        s = math.sqrt(variance) if variance > 0 else 0.0
        return r / s if s > 0 else 0.0

    import math

    # Use sub-period sizes as powers of 2 from 4 up to n//2
    sizes = []
    k = 4
    while k <= len(returns) // 2:
        sizes.append(k)
        k *= 2

    if len(sizes) < 2:
        return None

    log_n_vals = []
    log_rs_vals = []

    for size in sizes:
        rs_values = []
        for start in range(0, len(returns) - size + 1, size):
            window = returns[start : start + size]
            rs = _rs_for_window(window)
            if rs > 0:
                rs_values.append(rs)
        if not rs_values:
            continue
        avg_rs = sum(rs_values) / len(rs_values)
        if avg_rs > 0:
            log_n_vals.append(math.log(size))
            log_rs_vals.append(math.log(avg_rs))

    if len(log_n_vals) < 2:
        return None

    # OLS regression: log(R/S) = H * log(n) + c
    n_pts = len(log_n_vals)
    mean_x = sum(log_n_vals) / n_pts
    mean_y = sum(log_rs_vals) / n_pts
    numerator = sum((log_n_vals[i] - mean_x) * (log_rs_vals[i] - mean_y) for i in range(n_pts))
    denominator = sum((log_n_vals[i] - mean_x) ** 2 for i in range(n_pts))

    if denominator == 0:
        return None

    hurst = numerator / denominator
    # Clamp to sane range
    return max(0.0, min(1.0, hurst))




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

    # Compute Hurst from local price history when available (overrides incoming value)
    price_history = market_context.get("price_history")
    if isinstance(price_history, list) and len(price_history) >= 16:
        computed_hurst = _hurst_rs(price_history)
        if computed_hurst is not None:
            hurst = computed_hurst
            notes.append("hurst_computed_rs")

        if LNN_AVAILABLE and len(price_history) >= 16:
            import numpy as np
            prices = np.array(price_history, dtype=np.float32)
            rets = np.diff(prices) / prices[:-1]
            if len(rets) > 0:
                mean_r = np.mean(rets)
                std_r = np.std(rets)
                if std_r > 0:
                    rets = (rets - mean_r) / std_r
                seq = torch.tensor(rets).unsqueeze(0).unsqueeze(-1)
                with torch.no_grad():
                    hx = _lnn_states.get(symbol)
                    lnn_pred_tensor, new_hx = _lnn_model(seq, hx)
                    lnn_pred = lnn_pred_tensor.item()
                    _lnn_states[symbol] = new_hx
                notes.append("lnn_inference_active")
                if (action == "BUY" and lnn_pred > 0) or (action == "SELL" and lnn_pred < 0):
                    confidence += 0.08
                    notes.append("lnn_signal_agree")
                else:
                    confidence -= 0.05
                    notes.append("lnn_signal_disagree")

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


def _run_tests() -> int:
    """Built-in unit tests — no pytest required.

    Run via: python3 brain.py --test
    """
    import math
    errors = []

    # --- Test 1: _hurst_rs returns None for short series ---
    result = _hurst_rs([1.0, 1.1, 1.2])
    if result is not None:
        errors.append(f"Expected None for short series, got {result}")

    # --- Test 2: _hurst_rs returns plausible H for trending series ---
    # Geometric Brownian Motion with strong drift → H near 0.7+
    prices = [1.0]
    for i in range(63):
        prices.append(prices[-1] * (1.0 + 0.001 * (1 + 0.5 * math.sin(i / 3.0))))
    h = _hurst_rs(prices)
    if h is None:
        errors.append("Expected non-None for 64-price trending series")
    elif not (0.0 <= h <= 1.0):
        errors.append(f"Hurst out of [0,1]: {h}")

    # --- Test 3: _hurst_rs returns plausible H for mean-reverting series ---
    prices_mr = [1.0 + 0.001 * ((-1) ** i) for i in range(64)]
    h_mr = _hurst_rs(prices_mr)
    if h_mr is not None and not (0.0 <= h_mr <= 1.0):
        errors.append(f"Mean-revert Hurst out of [0,1]: {h_mr}")

    # --- Test 4: evaluate ALLOW with valid BUY order ---
    signal = evaluate({
        "symbol": "EURUSD",
        "action": "BUY",
        "lots": 0.01,
        "dry_run": False,
        "auto_close_after_test": True,
        "market_context": {"spread": 0.00010, "session": "LONDON"},
    })
    if signal.decision != "ALLOW":
        errors.append(f"Expected ALLOW, got {signal.decision}")
    if not (0.0 < signal.confidence < 1.0):
        errors.append(f"Confidence out of range: {signal.confidence}")

    # --- Test 5: evaluate HOLD for invalid action ---
    signal_hold = evaluate({
        "symbol": "EURUSD",
        "action": "HODL",
        "lots": 0.01,
        "dry_run": False,
        "auto_close_after_test": True,
    })
    if signal_hold.decision != "HOLD":
        errors.append(f"Expected HOLD for invalid action, got {signal_hold.decision}")

    # --- Test 6: evaluate with price_history triggers hurst_computed_rs ---
    prices_h = [1.0 + 0.0001 * i for i in range(32)]
    signal_h = evaluate({
        "symbol": "EURUSD",
        "action": "BUY",
        "lots": 0.01,
        "dry_run": False,
        "auto_close_after_test": True,
        "market_context": {"price_history": prices_h},
    })
    if "hurst_computed_rs" not in (signal_h.notes or ""):
        errors.append(f"Expected hurst_computed_rs note, got notes={signal_h.notes!r}")

    # --- Test 7: _market_regime classifications ---
    assert _market_regime(0.70, None, None) == "TREND", "High hurst should be TREND"
    assert _market_regime(0.35, None, None) == "MEAN_REVERT", "Low hurst should be MEAN_REVERT"
    assert _market_regime(None, None, 0.00030) == "UNKNOWN_WIDE", "Wide spread suffix"

    if errors:
        for error in errors:
            print(f"FAIL: {error}", file=sys.stderr)
        return 1

    print(f"OK: {7} tests passed")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(add_help=False)
    parser.add_argument("--serve", action="store_true")
    parser.add_argument("--test", action="store_true")
    args, _ = parser.parse_known_args()

    if args.test:
        return _run_tests()

    if args.serve:
        return serve()

    signal = handle_payload(sys.stdin.read())
    print(json.dumps(signal, separators=(",", ":")))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
