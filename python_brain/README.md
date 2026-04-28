# Python Brain

Sidecar Python used by the Rust core during Phase 3.

Current behavior:
- Reads an order JSON payload from stdin.
- Emits a deterministic brain signal as JSON.
- Can be used as a gate or as an annotation layer.
- Echoes `request_id` and `client_ts_ms` when present so the Rust core can correlate round-trips.
- Adds a derived `market_regime` field from the current market context.
- Accepts optional market context via `ZIVYAR_BRAIN_CONTEXT_JSON` or `ZIVYAR_BRAIN_CONTEXT_FILE`.
- Falls back to the legacy `ZIVYAR_BRAIN_BID`, `ZIVYAR_BRAIN_ASK`, `ZIVYAR_BRAIN_SPREAD`, `ZIVYAR_BRAIN_ATR`, `ZIVYAR_BRAIN_HURST`, and `ZIVYAR_BRAIN_SESSION` variables.
- Supports persistent line-by-line serving with `--serve` for the Rust client.

Example:

```bash
python3 python_brain/brain.py <<'JSON'
{"request_id":1,"symbol":"EURUSD","action":"BUY","lots":0.01,"client_ts_ms":1}
JSON
```