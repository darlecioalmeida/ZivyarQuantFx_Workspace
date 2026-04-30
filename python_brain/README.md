# 🧠 Python Brain — ZivyarQuantFx

Sidecar analítico responsável pela **Camada 3: Cérebro Preditivo**.

## Arquitetura

O `brain.py` é invocado pelo core Rust via stdin/stdout (sidecar JSON). Ele recebe um `OrderRequest` serializado em JSON e retorna um `BrainSignal` com:

- `decision`: `ALLOW` | `SIMULATE` | `HOLD`
- `confidence`: probabilidade de vitória estimada (0.0–0.99)
- `risk_multiplier`: fator de ajuste de lote (0.1–1.25)
- `strategy_version`: identificador da versão da estratégia
- `market_regime`: classificação do regime de mercado

## Modo de Execução

### Modo Persistente (padrão — recomendado)

O Rust mantém o processo Python ativo entre chamadas, eliminando o overhead de inicialização:

```sh
# Instalação do ambiente virtual (obrigatório para LNNs - Fase 10):
cd python_brain
python3 -m venv .venv
source .venv/bin/activate
pip install -r requirements.txt

# Controlado por variável de ambiente no Rust:
ZIVYAR_BRAIN_PERSISTENT=true   # padrão
ZIVYAR_BRAIN_CMD=python3       # executará o python3 do venv ativo
ZIVYAR_BRAIN_SCRIPT=../python_brain/brain.py
```

O processo é iniciado com `--serve` e lê payloads JSON linha a linha do stdin.

### Modo One-Shot (fallback)

```sh
echo '{"symbol":"EURUSD","action":"BUY","lots":0.01}' | python3 brain.py
```

## Funcionalidades Implementadas

| Feature | Status | Detalhe |
|---------|--------|---------|
| Ajuste por spread | ✅ | Tight / Normal / Wide |
| Ajuste por ATR | ✅ | Low / High volatility |
| Ajuste por Hurst (input) | ✅ | TREND / NEUTRAL / MEAN_REVERT |
| Estimador de Hurst R/S | ✅ | Pura stdlib, sem deps externas |
| Ajuste por sessão | ✅ | LONDON / NEW_YORK / ASIA |
| Ajuste por tamanho de lote | ✅ | Micro / Small / Large |
| Penalty para XAU/ouro | ✅ | Volatilidade elevada |
| Classificação de regime | ✅ | `_market_regime()` |

## Estimador de Hurst (R/S Analysis)

Quando o `market_context` inclui um array `price_history` (mínimo 16 preços mid), o brain calcula o expoente de Hurst localmente via Análise de Escala R/S:

1. Constrói série de log-retornos
2. Calcula R/S para janelas de tamanho 4, 8, 16, 32…
3. Regressão OLS em escala log-log → H

O valor computado **substitui** o `hurst` recebido do `market_context`, com nota `hurst_computed_rs` para rastreabilidade.

## Evolução Futura (Fases 9–10)

- **Fase 9:** PyO3 FFI (zero-copy entre Rust e Python)
- **Fase 10:** Liquid Neural Networks (LNNs) via PyTorch + `ncps`

Ver `requirements.txt` para as dependências futuras.