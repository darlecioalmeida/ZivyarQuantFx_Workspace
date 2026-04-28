use crate::MarketContext;

pub fn half_kelly_fraction(confidence: f64, payoff_proxy: f64) -> f64 {
    let win_probability = confidence.clamp(0.0, 0.99);
    let payoff_ratio = payoff_proxy.clamp(0.1, 1.25);
    let raw_kelly = ((win_probability * (payoff_ratio + 1.0)) - 1.0) / payoff_ratio;
    let half_kelly = raw_kelly.max(0.0) * 0.5;

    half_kelly.clamp(0.10, 1.0)
}

pub fn cvar_penalty(base_lots: f64, market_context: Option<&MarketContext>) -> f64 {
    let Some(context) = market_context else {
        return 1.0;
    };

    let mut risk_score = 0.0;

    if let Some(spread) = context.spread {
        risk_score += (spread / 0.00020).clamp(0.0, 2.0) * 0.20;
    }

    if let Some(atr) = context.atr {
        risk_score += (atr / 0.00050).clamp(0.0, 3.0) * 0.25;
    }

    if let Some(hurst) = context.hurst {
        let regime_penalty = if hurst < 0.45 {
            0.15
        } else if hurst > 0.58 {
            0.05
        } else {
            0.10
        };
        risk_score += regime_penalty;
    }

    if let Some(volume) = context.tick_volume {
        if volume > 0.0 {
            risk_score += (base_lots / volume).clamp(0.0, 1.0) * 0.05;
        }
    }

    let penalty = 1.0 - risk_score.min(0.45);
    penalty.clamp(0.55, 1.0)
}