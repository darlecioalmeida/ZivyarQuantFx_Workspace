# ZivyarQuantFx: Documentação Oficial e Arquitetura de Sistema

## 1. Visão Geral e Filosofia do Fundo
O **ZivyarQuantFx** foi projetado para operar como um "Hedge Fund em uma caixa". É um motor quantitativo de execução ininterrupta (24/7) que une matemática financeira de ponta, inteligência artificial inspirada em conceitos quânticos e infraestrutura de rede de baixíssima latência. 

O sistema separa a ficção da realidade: a execução de alta frequência (HFT) não ocorre dentro de um computador quântico devido aos gargalos físicos de rede. Em vez disso, utilizamos algoritmos de inspiração quântica e Machine Learning (QML) em nuvem para treinamento de modelos preditivos densos, enquanto a execução na ponta (junto à corretora) é processada localmente em linguagens de alta performance estruturadas em memória.

## 2. A Arquitetura Híbrida (Multi-Camadas)
O ecossistema adota um padrão de projeto híbrido, garantindo compatibilidade com múltiplas corretoras (FBS, FTMO, Exness, etc.) sem sacrificar a velocidade de execução.

* **Camada 1: O Extrator/Executor (MQL5 - MetaTrader 5):** O MT5 atua estritamente como um "Terminal Zumbi". Ele não processa cálculos nem abriga indicadores. Sua única função é extrair Ticks de preço da corretora e repassar para o núcleo do sistema, e receber ordens do núcleo para acionar compras e vendas nativamente.
* **Camada 2: O Motor de Execução e Risco (Rust):** O "músculo" do sistema. É responsável pela ingestão massiva de dados em frações de milissegundo através de *sockets* TCP locais, gestão implacável do capital e roteamento imediato de ordens. Esta camada roda normalmente no macOS, enquanto o MT5 permanece no Windows/VM como executor remoto.
* **Camada 3: O Cérebro Preditivo (Python):** Integrado inicialmente como sidecar em JSON, o Python processa sinais analíticos e pode atuar como filtro de risco antes da execução. A evolução para `PyO3` permanece como etapa posterior.

A comunicação entre a Camada 1 e a Camada 2 é garantida pela biblioteca de mensageria assíncrona **ZeroMQ**, utilizando os padrões `PUB/SUB` (para fluxo contínuo de preços) e `REQ/REP` (para execução exata de ordens). No fluxo operacional principal, o core Rust roda no macOS e o MT5 atua como terminal executor acessível por rede.

---

## 3. O Motor Matemático (Inteligência Artificial 2026)
A dependência de indicadores lineares como médias móveis foi substituída por modelagem estocástica e equações diferenciais dinâmicas.

### 3.1. Movimento Browniano Fracionário (fBm)
Modelamos a persistência da tendência assumindo que os incrementos de mercado não são independentes. O preço do ativo ($S_t$) é calculado através da equação diferencial estocástica:

$$dS_t = \mu S_t dt + \sigma S_t dW^H_t$$

O expoente de Hurst ($H$) atua como o farol do regime de mercado:
* Se $H > 0.5$: O ativo apresenta memória longa (forte tendência).
* Se $H < 0.5$: O ativo está em forte reversão à média (ruído elevado).

### 3.2. Redes Neurais Líquidas (LNNs)
Utilizamos Redes Neurais Líquidas (Liquid Neural Networks) em vez de redes estáticas tradicionais. As equações diferenciais ocultas da LNN adaptam seus parâmetros continuamente, permitindo que o bot reaja instantaneamente a choques de volatilidade repentinos (como dados de payroll em USD ou quebras cripto) sem a necessidade de retreinamento prévio.

### 3.3. Alocação de Inspiração Quântica
A definição de exposição em um portfólio multipar é resolvida através de algoritmos de *Quantum Annealing* simulado. O objetivo é maximizar o Índice de Sharpe consolidado enquanto minimiza a covariância, alocando o capital de forma assimétrica entre ativos descorrelacionados.

---

## 4. O Escudo Institucional (Gestão de Risco)
A premissa do sistema é a preservação de capital perante Cisnes Negros. A alocação nunca obedece a lotes fixos arbitrários.

* **Critério de Kelly Fracionado:** O tamanho exato da posição ($f^*$) é computado a cada milissegundo através da equação probabilística de Kelly:

$$f^* = \frac{p(b+1) - 1}{b}$$

Onde $p$ é a probabilidade de vitória estipulada pela IA e $b$ é a razão entre o lucro alvo e o stop dinâmico. O sistema opera em "Half-Kelly" para amortecer a volatilidade e zerar a probabilidade matemática de ruína.

* **CVaR (Conditional Value at Risk):** O núcleo em Rust avalia o risco de cauda profunda das posições abertas, forçando a liquidação de ativos caso a projeção aponte para quebras repentinas na liquidez da corretora.

---

## 5. Histórico de Implementação e Engenharia (Log de Atualizações)

### Construção da Infraestrutura Base (Fase 1) - `[CONCLUÍDO]`
O alicerce de dados foi estabelecido com sucesso para permitir *Data Ingestion* em tempo real:
1.  **Integração C++ / MQL5:** A biblioteca `mql-zmq` foi refatorada cirurgicamente para obedecer aos padrões *Strict Mode* do compilador moderno do MetaTrader 5 (conversão forçada de `char` legados para `uchar` UTF-8 em rotinas de criptografia de curva Z85).
2.  **Extrator ZMQ MQL5:** Implementação do Expert Advisor `ZMQ_Tick_Publisher.mq5` abrindo a porta TCP 5555 e emitindo *strings* formatadas nativamente no padrão `SIMBOLO|BID|ASK|VOLUME|TIMESTAMP`.
3.  **Servidor Rust (Receptor):** Criação do núcleo `zivyar_quant_fx` em Rust. O processo ouvinte (Subscriber) conecta-se via `localhost:5555`, lê o fluxo sem bloqueio de CPU (*non-blocking*) e estrutura os dados binariamente usando `struct TickData`.

---

## 6. Pipeline de Desenvolvimento Imediato (Roadmap)

* **Fase 2: Motor de Execução (Ativo):** Implementação da via dupla de comunicação. Abertura do socket `REQ` no Rust para enviar comandos transacionais parametrizados (JSON) pela porta 5556, e o socket `REP` no MT5 para acionar o disparo na corretora e devolver a confirmação de latência. O Rust fica no macOS; o MT5 roda no Windows/Parallels apenas como executor.
* **Fase 3: O Cérebro em Python:** Criação do ambiente Virtual Python 3.11+, integração inicial do sidecar Python via JSON e evolução posterior para cálculos vetoriais em `NumPy`/`PyTorch` com o *feed* de mercado local.
* **Fase 4: Paper Trading (Validação e Operação):** Rodagem integral do sistema contra servidores reais de *demo* da corretora FBS para avaliação estatística do *Round-Trip Time* (ping de ordem) e estresse do gerenciador de risco simulando desconexões forçadas. Esta fase já está operacional no core Rust, com presets de campanha, relatório JSON e modo autopilot contínuo controlado por ciclo.

	* **Execução prática:** `sh rust_core/run_paper_trading_campaign.sh demo`, `soak-25`, `soak-50`, `soak-100` e `autopilot`.
	* **Modo autônomo:** `autopilot_max_cycles=0` mantém o bot em execução contínua até interrupção manual.
	* **Monitoramento operacional:** `sh rust_core/run_paper_trading_campaign.sh smoke` roda um ciclo diário de validação; `sh rust_core/run_paper_trading_campaign.sh monitor` gera health, alert, history, hardening, release check e status consolidado; `sh rust_core/run_paper_trading_campaign.sh status` exibe o snapshot atual; `sh rust_core/run_paper_trading_campaign.sh release-check` valida o checkpoint de release; `sh rust_core/run_paper_trading_campaign.sh pre-release` executa smoke + release-check em sequência; `sh rust_core/run_paper_trading_campaign.sh promote-release` grava a promoção final; `sh rust_core/run_paper_trading_campaign.sh daily-release` registra o ciclo diário completo.
* **Estados do Gate de Release:** `PROMOTED` indica aprovação e gravamento bem-sucedido do artefato; `BLOCKED` indica que o release-check falhou e a promoção foi rejeitada; `DAILY_RELEASE_BLOCKED` indica que o ciclo diário foi executado, mas a promoção não foi liberada.

* **Fase 5: Estabilização e Observabilidade - [CONCLUÍDA]:** Consolidação do uso diário com retenção de métricas, soak prolongado, monitoramento de falhas recorrentes e preparação para alertas e painéis operacionais. O core já emite snapshots de health, alert, campaign history e status consolidado em arquivos JSON, com retenção configurável para a história recente.

	* **Fechamento da fase:** o fluxo de campanha, o modo autopilot, o monitoramento e o status consolidado já estão operacionais e validados com execução real.

* **Fase 6: Hardening Operacional e Release Diário - [CONCLUÍDA]:** Refinamento do uso contínuo com rotina de smoke test, revisão de limites de alerta, retenção ampliada de histórico, e preparação para checkpoints diários de operação. O core já publica um hardening report que marca release readiness com base em alertas, latência e tendência recente.
	* **Fechamento da fase:** o release checklist diário e o hardening report estão operacionais e podem ser verificados sem rodar campanha.

* **Fase 7: Release Diário e Checkpoint Operacional - [CONCLUÍDA]:** Validação diária com checklist de release, leitura do snapshot consolidado e confirmação de prontidão antes de promover a versão para uso contínuo. O gate padrão agora é o comando `pre-release`, a promoção final é feita por `promote-release`, e o checkpoint diário completo é `daily-release`, com estados claros de aprovação ou bloqueio.
	* **Correções aplicadas:** Bug crítico no fluxo `promote-release` (bloco mal posicionado dentro do heredoc `release-check`) foi corrigido — o `promote-release` agora tem seu próprio `if [ "$PRESET" = "promote-release" ]` com guard independente.

* **Fase 8: Qualidade de Código e Estimador de Hurst Local - [CONCLUÍDA]:** Refatorações de qualidade e evolução do cérebro Python com cálculo próprio do expoente de Hurst.
	* **Clamp triplicado removido:** `derive_risk_decision` no core Rust tinha 3 chamadas redundantes a `clamp_f64` com parâmetros idênticos, eliminadas sem alteração de comportamento.
	* **Timestamp nos logs:** Função `log_ts()` adicionada ao core Rust — linhas operacionais críticas (conexão tick feed, ciclo autopilot) emitem timestamp `epoch_secs.millis`.
	* **Estimador de Hurst R/S (pura stdlib):** O `python_brain/brain.py` agora inclui `_hurst_rs(prices)` — implementação pura Python sem dependências externas usando análise de Escala R/S e regressão OLS em escala log-log. Quando o `market_context` traz `price_history` (≥ 16 preços mid), o Hurst é calculado localmente e substitui o valor recebido (rastreável via nota `hurst_computed_rs`).
	* **Testes internos do brain:** `python3 brain.py --test` roda 7 testes unitários de stdlib sem pytest — cobrindo Hurst (séries curtas, trending, mean-reverting), evaluate (ALLOW/HOLD/price_history) e `_market_regime`.

* **Fase 9: Arquitetura Multi-Símbolos e Execução Concorrente - [CONCLUÍDA]:**
	* **TickFeedClient Hashing:** O ouvinte TCP não descarta mais nenhum ativo; utiliza um `HashMap<String, TickFeedState>` no Rust para receber e armazenar o MarketContext de N ativos simultaneamente na Camada 2.
	* **Ciclo Multi-Ativo Paralelo:** O `run_campaign_cycle` agora aceita a propriedade `symbols: &[String]`, extraída do CSV em `ZIVYAR_SYMBOL`, e itera perfeitamente as transações sobre os pares solicitados dentro da mesma campanha.
	* **Isolamento de Risco por Ativo:** O `SessionCooldownState` e o `SessionMetrics` foram refatorados para atuar sobre `HashMap`, permitindo que "streaks de perda" e paradas de emergência em um ativo (ex: `XAUUSD`) não bloqueiem as operações saudáveis no outro (ex: `EURUSD`).

* **Fase 10: Inteligência Avançada (Liquid Neural Networks) - [CONCLUÍDA]:**
	* **Setup de IA Isolado:** Ambiente virtual (`.venv`) contendo as dependências científicas `torch`, `ncps`, `numpy` e `scipy` formalmente mapeadas no `requirements.txt`.
	* **LNNPredictor Integrado:** Classe implementada em `python_brain/brain.py` utilizando `ncps.torch.LTC` (Liquid Time-Constant networks) e auto-fiação `AutoNCP`.
	* **Inferência Dinâmica em Tempo Real:** O `evaluate_order` do Python converte os vetores do Rust (`price_history`) em tensores de log-retornos normalizados e repassa à Rede Líquida, permitindo que a LNN adapte sua confiança sem necessidade de retreinamento estático da EDO contínua. 
	* **CI/CD Aprovado:** `ci.yml` instala e garante rodagens unitárias do ecossistema PyTorch e NCPS limpas.

* **Fase 11: Otimizador de Portfólio de Inspiração Quântica (QA) - [CONCLUÍDA]:**
	* **Loop Multi-Fásico de Alocação:** O ciclo do `run_campaign_cycle` foi refatorado de um *stream* puramente sequencial para um loop multi-fásico: 1) Avaliação Total da Carteira, 2) Distribuição Quântica de Pesos e 3) Execução Escalonada.
	* **Kelly Fracionado e Dinâmico:** O motor agora aloca risco dinamicamente entre os múltiplos ativos (ex: EURUSD e XAUUSD), penalizando o lote no ativo com maior risco sistêmico (`spread * atr`) e recompensando o ativo com a maior `confidence` mapeada pela Rede Líquida. O risco total da carteira é matematicamente protegido pela normalização de lotes.

* **Fase 12: Gestão de Risco Quântica Transacional (Dynamic SL/TP) - [CONCLUÍDA]:**
	* **Limites de Risco Matemáticos:** O núcleo do Rust agora computa em tempo real os limites transacionais absolutos usando o contexto de volatilidade (`ATR`). Em ordens reais de Compra (`BUY`), o SL é cravado precisamente em `Ask - (1.5 * ATR)` e o TP em `Ask + (3.0 * ATR)` (e o inverso para `SELL`).
	* **Fechamento de Circuito ZeroMQ:** Estes alvos exatos de preço são embutidos nativamente no payload JSON via IPC. O Gateway MQL5 foi validado para acatar, registrar e posicionar de forma cirúrgica na corretora de imediato as ordens FOK (Fill or Kill). A máquina quantitativa agora protege sua alocação de banca a cada milissegundo de forma autônoma.

* **Fase 13: Centro de Comando (Web Dashboard) - [CONCLUÍDA]:**
	* **Interface de Observabilidade Premium:** Desenvolvido um dashboard frontend de ponta em React.js + Vite, arquitetado sob princípios de Glassmorphism e tipografia premium (`Inter`/`Outfit`), sem dependência de Tailwind.
	* **Telemetria de LNNs em Tempo Real:** O dashboard mapeia as saídas da inteligência de Rust para componentes visuais interativos usando `recharts`, plotando a curva de equidade do portfólio (Net P&L) contra o grau de confiança (`confidence`) da Liquid Neural Network minuto a minuto.
	* **Transparência de Risco:** Visualização instantânea das operações alocadas e fatiadas pela formula de Kelly, contendo win rate e status de mitigação por ATR.

* **Fase 14: Trailing Stop Quântico (Gestão Dinâmica de Posições Abertas) - [CONCLUÍDA]:**
	* **Módulo `position_tracker.rs`:** Criado em Rust puro, o `PositionTracker` mantém um `HashMap<String, OpenPosition>` com todas as posições vivas da sessão, armazenando ticket, preço de entrada, ATR original, status de break-even e o SL corrente.
	* **Lógica de Trail em Duas Fases:** Fase 1 (Break-Even) — quando o preço avança 1 ATR no sentido favorável, o SL é movido para o preço de entrada + 10% do ATR, eliminando risco de perda. Fase 2 (Trail Dinâmico) — ao superar 2 ATRs de distância, o SL segue o preço a 1.5 ATR de distância, maximizando captura de lucro.
	* **Instrução `MODIFY` no Gateway MQL5:** O arquivo `ZMQ_Order_Executor.mq5` recebeu suporte nativo ao comando `TRADE_ACTION_SLTP` via mensagem JSON `action=MODIFY`. O motor envia a instrução ZeroMQ cirurgicamente para o MT5 sem abrir nova posição, apenas reposicionando as barricadas de proteção.