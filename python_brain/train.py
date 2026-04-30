#!/usr/bin/env python3
"""
ZivyarQuantFx - LNN Training Pipeline
Treina os pesos da Liquid Neural Network (LNN) baseada em NCPS.
Agora suporta ingestão de dados reais via arquivo CSV.
"""

import sys
import argparse
from pathlib import Path
import torch
import torch.nn as nn
import torch.optim as optim
import numpy as np

try:
    from ncps.torch import LTC
    from ncps.wirings import AutoNCP
except ImportError:
    print("ERRO: ncps não instalado. Ative o .venv e instale o requirements.txt.")
    sys.exit(1)

try:
    import pandas as pd
except ImportError:
    print("ERRO: pandas não instalado. Rode 'pip install pandas' na sua venv.")
    sys.exit(1)

class LNNPredictor(nn.Module):
    def __init__(self, input_size=1, units=8):
        super().__init__()
        wiring = AutoNCP(units, 1)
        self.rnn = LTC(input_size, wiring)
        
    def forward(self, x):
        # x shape: (batch_size, seq_len, features)
        out, _ = self.rnn(x)
        return out[:, -1, :] # Retorna o último step

def load_historical_data(csv_path: str, seq_len=16):
    """
    Carrega os dados do CSV exportado do MetaTrader 5 (ou similar).
    Gera sequências temporais normalizadas para treino.
    """
    path = Path(csv_path)
    if not path.exists():
        raise FileNotFoundError(f"Arquivo não encontrado: {csv_path}")

    print(f"Carregando histórico: {csv_path}...")
    
    # Tentando prever o formato (separador , ou \t)
    df = pd.read_csv(csv_path, sep=None, engine='python')
    
    # Identificar a coluna de preço. Geralmente é "Close" ou "<CLOSE>"
    price_col = None
    for col in df.columns:
        if "close" in col.lower():
            price_col = col
            break
            
    if price_col is None:
        # Fallback para usar a primeira coluna numérica caso não tenha header
        price_col = df.select_dtypes(include=np.number).columns[0]
        print(f"Coluna 'Close' não encontrada. Usando fallback: {price_col}")
    else:
        print(f"Utilizando a coluna de preços: {price_col}")

    # Converter para numérico, forçando NaNs em strings (como cabeçalhos duplos do yfinance)
    prices = pd.to_numeric(df[price_col], errors='coerce').dropna().values.astype(np.float32)
    
    if len(prices) < seq_len + 10:
        raise ValueError("O histórico precisa ter mais linhas para treinar!")

    # Calcular log returns
    rets = np.diff(prices) / prices[:-1]
    
    # Criar amostras sequenciais (Sliding Window)
    X = []
    y = []
    for i in range(len(rets) - seq_len - 1):
        window = rets[i : i + seq_len]
        # Alvo futuro: O retorno no step logo após a janela
        target_ret = rets[i + seq_len]
        
        # O modelo preverá o SINAL do movimento futuro (1 ou -1)
        # Suavizamos o target para evitar saltos usando uma classificação de magnitude
        target = np.sign(target_ret) if abs(target_ret) > 1e-6 else 0
        
        X.append(window.reshape(-1, 1))
        y.append([target])
        
    X_train = torch.tensor(np.array(X, dtype=np.float32))
    y_train = torch.tensor(np.array(y, dtype=np.float32))
    
    print(f"Base processada! Geradas {len(X_train)} amostras de treino de tamanho {seq_len}.")
    return X_train, y_train

def generate_synthetic_data(samples=1000, seq_len=16):
    X = np.random.randn(samples, seq_len, 1).astype(np.float32)
    y = np.sign(np.sum(X, axis=1)).astype(np.float32)
    return torch.tensor(X), torch.tensor(y)

def main():
    parser = argparse.ArgumentParser(description="Treina a LNN com dados históricos.")
    parser.add_argument("--csv", type=str, help="Caminho para o CSV de histórico (ex: EURUSD_H1.csv)", default=None)
    parser.add_argument("--epochs", type=int, default=50, help="Quantidade de épocas")
    parser.add_argument("--batch", type=int, default=64, help="Tamanho do lote")
    args = parser.parse_args()

    print("Inicializando Pipeline de Treinamento Quântico-Líquido...")
    
    if args.csv:
        X_train, y_train = load_historical_data(args.csv)
    else:
        print("Aviso: Nenhum CSV providenciado. Usando dados SINTÉTICOS para demonstração.")
        print("Para usar dados reais, rode: python3 train.py --csv /caminho/para/historico.csv")
        X_train, y_train = generate_synthetic_data(samples=2000, seq_len=16)
    
    model = LNNPredictor(input_size=1, units=8)
    criterion = nn.MSELoss()
    optimizer = optim.Adam(model.parameters(), lr=0.01)
    
    model.train()
    print(f"Treinando LNN por {args.epochs} épocas...")
    
    for epoch in range(args.epochs):
        permutation = torch.randperm(X_train.size()[0])
        epoch_loss = 0.0
        
        for i in range(0, X_train.size()[0], args.batch):
            indices = permutation[i:i+args.batch]
            batch_x, batch_y = X_train[indices], y_train[indices]
            
            optimizer.zero_grad()
            outputs = model(batch_x)
            loss = criterion(outputs, batch_y)
            loss.backward()
            optimizer.step()
            
            epoch_loss += loss.item()
            
        if (epoch + 1) % 10 == 0 or epoch == 0:
            print(f"Época {epoch+1:03d}/{args.epochs} - Loss Médio: {epoch_loss/len(X_train):.6f}")
            
    torch.save(model.state_dict(), "lnn_weights.pt")
    print("\n[SUCESSO] Treinamento finalizado.")
    print("Pesos salvos nativamente em 'lnn_weights.pt'.")
    print("O motor em Rust já está consumindo este cérebro.")

if __name__ == "__main__":
    main()
