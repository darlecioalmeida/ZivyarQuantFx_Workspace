use serde::Serialize;
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

/// Uma posição em aberto monitorada pelo motor para fins de trailing stop.
#[derive(Debug, Clone, Serialize)]
pub struct OpenPosition {
    pub ticket: i64,
    pub symbol: String,
    pub action: String,          // "BUY" | "SELL"
    pub entry_price: f64,
    pub current_sl: f64,
    pub current_tp: f64,
    pub lots: f64,
    pub atr_at_entry: f64,
    pub break_even_activated: bool,
    pub opened_at_ms: u64,
}

/// Mapa de posições abertas indexado por símbolo.
#[derive(Debug, Default, Serialize)]
pub struct PositionTracker {
    pub positions: HashMap<String, OpenPosition>,
}

/// Decisão de trailing emitida pelo motor para uma posição específica.
#[derive(Debug, Clone)]
pub struct TrailingDecision {
    pub symbol: String,
    pub new_sl: f64,
    pub new_tp: f64,
    pub reason: &'static str,
}

impl PositionTracker {
    pub fn new() -> Self {
        Self {
            positions: HashMap::new(),
        }
    }

    /// Registra uma nova posição após execução bem-sucedida de ordem BUY/SELL.
    pub fn register(
        &mut self,
        symbol: &str,
        ticket: i64,
        action: &str,
        entry_price: f64,
        lots: f64,
        sl: f64,
        tp: f64,
        atr: f64,
    ) {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        self.positions.insert(
            symbol.to_string(),
            OpenPosition {
                ticket,
                symbol: symbol.to_string(),
                action: action.to_string(),
                entry_price,
                current_sl: sl,
                current_tp: tp,
                lots,
                atr_at_entry: atr,
                break_even_activated: false,
                opened_at_ms: now_ms,
            },
        );
    }

    /// Remove posição após fechamento.
    pub fn remove(&mut self, symbol: &str) {
        self.positions.remove(symbol);
    }

    /// Avalia todas as posições abertas contra o preço atual e retorna
    /// decisões de MODIFY para aquelas que precisam atualizar SL.
    ///
    /// Lógica de Trailing Quântico em duas fases:
    ///   Fase 1 (Break-Even): Quando o preço avança 1.0 * ATR na direção favorável,
    ///                        move o SL para o preço de entrada (break-even).
    ///   Fase 2 (Trail):     Quando o preço avança 2.0+ * ATR, trail SL acompanhando
    ///                        o preço a 1.5 * ATR de distância.
    pub fn evaluate(&mut self, symbol: &str, bid: f64, ask: f64) -> Option<TrailingDecision> {
        let pos = self.positions.get_mut(symbol)?;
        let atr = pos.atr_at_entry;
        let min_move = atr * 0.0001; // precisão mínima de ajuste

        match pos.action.as_str() {
            "BUY" => {
                let current_price = bid; // para saída de BUY usa bid
                let profit_distance = current_price - pos.entry_price;

                // Fase 1: Break-Even
                if !pos.break_even_activated && profit_distance >= atr {
                    let new_sl = pos.entry_price + (atr * 0.1); // ligeiramente acima do entry
                    if new_sl > pos.current_sl + min_move {
                        pos.current_sl = new_sl;
                        pos.break_even_activated = true;
                        return Some(TrailingDecision {
                            symbol: symbol.to_string(),
                            new_sl,
                            new_tp: pos.current_tp,
                            reason: "break_even_activated",
                        });
                    }
                }

                // Fase 2: Trail dinâmico
                if pos.break_even_activated && profit_distance >= atr * 2.0 {
                    let trail_sl = current_price - (atr * 1.5);
                    if trail_sl > pos.current_sl + min_move {
                        pos.current_sl = trail_sl;
                        return Some(TrailingDecision {
                            symbol: symbol.to_string(),
                            new_sl: trail_sl,
                            new_tp: pos.current_tp,
                            reason: "quantum_trail_buy",
                        });
                    }
                }
            }
            "SELL" => {
                let current_price = ask; // para saída de SELL usa ask
                let profit_distance = pos.entry_price - current_price;

                // Fase 1: Break-Even
                if !pos.break_even_activated && profit_distance >= atr {
                    let new_sl = pos.entry_price - (atr * 0.1);
                    if new_sl < pos.current_sl - min_move {
                        pos.current_sl = new_sl;
                        pos.break_even_activated = true;
                        return Some(TrailingDecision {
                            symbol: symbol.to_string(),
                            new_sl,
                            new_tp: pos.current_tp,
                            reason: "break_even_activated",
                        });
                    }
                }

                // Fase 2: Trail dinâmico
                if pos.break_even_activated && profit_distance >= atr * 2.0 {
                    let trail_sl = current_price + (atr * 1.5);
                    if trail_sl < pos.current_sl - min_move {
                        pos.current_sl = trail_sl;
                        return Some(TrailingDecision {
                            symbol: symbol.to_string(),
                            new_sl: trail_sl,
                            new_tp: pos.current_tp,
                            reason: "quantum_trail_sell",
                        });
                    }
                }
            }
            _ => {}
        }

        None
    }

    /// Retorna o número de posições abertas.
    pub fn count(&self) -> usize {
        self.positions.len()
    }
}
