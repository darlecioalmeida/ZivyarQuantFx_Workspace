import { useState, useEffect } from 'react';
import { 
  Activity, 
  BrainCircuit, 
  TrendingUp, 
  Zap,
  Clock,
  ShieldCheck,
  Server,
  BarChart2
} from 'lucide-react';
import { 
  LineChart, 
  Line, 
  XAxis, 
  YAxis, 
  CartesianGrid, 
  Tooltip, 
  ResponsiveContainer,
  AreaChart,
  Area
} from 'recharts';

import './index.css';

const ZivyarDashboard = () => {
  const [metrics, setMetrics] = useState({
    status: 'OFFLINE',
    uptime: '0h 0m 0s',
    totalOrders: 0,
    winRate: 0.0,
    pnl: 0.0,
    confidenceAvg: 0.0,
    activeAssets: [],
    brainStatus: 'PENDING',
    riskMode: 'QUANTUM_PORTFOLIO',
    recentTrades: [],
    equityData: [],
    brainData: []
  });

  useEffect(() => {
    const fetchMetrics = async () => {
      try {
        const response = await fetch('/api/metrics');
        if (response.ok) {
          const data = await response.json();
          // Converter o JSON bruto do Rust para a estrutura do React
          const session = data.session_metrics || {};
          
          setMetrics(prev => {
            // Histórico de Equity
            const newEquity = [...prev.equityData, { 
              time: new Date().toLocaleTimeString('en-US', {hour12: false}), 
              equity: 100000 + (session.realized_profit_sum || 0), 
              baseline: 100000 
            }].slice(-20); // Keep last 20
            
            // Histórico de LNN
            const newBrain = [...prev.brainData, {
              time: new Date().toLocaleTimeString('en-US', {hour12: false}), 
              confidence: session.avg_confidence || 0
            }].slice(-20);

            // Determinar ativos
            const symbolsObj = session.symbol_stats || {};
            const assets = Object.keys(symbolsObj);
            
            return {
              status: 'ONLINE',
              uptime: 'LIVE',
              totalOrders: session.total_orders || 0,
              winRate: session.total_orders > 0 ? ((session.successful_orders / session.total_orders) * 100).toFixed(1) : 0,
              pnl: session.realized_profit_sum || 0,
              confidenceAvg: session.avg_confidence || 0,
              activeAssets: assets,
              brainStatus: 'LIQUID_STATE_ACTIVE',
              riskMode: 'QUANTUM_PORTFOLIO',
              recentTrades: (session.recent_trades || []).map((t: any) => ({
                id: t.id,
                symbol: t.symbol,
                action: t.action,
                lots: t.lots,
                confidence: t.confidence,
                pnl: t.pnl,
                time: new Date(t.timestamp_ms).toLocaleTimeString()
              })).reverse(),
              equityData: newEquity,
              brainData: newBrain
            };
          });
        }
      } catch (err) {
        setMetrics(prev => ({ ...prev, status: 'DISCONNECTED' }));
      }
    };

    fetchMetrics();
    const interval = setInterval(fetchMetrics, 2000);
    return () => clearInterval(interval);
  }, []);

  return (
    <div className="app-container">
      {/* Header */}
      <header className="header">
        <div className="header-title">
          <BrainCircuit className="text-accent-cyan" size={32} />
          <h1 className="text-gradient">ZivyarQuantFx</h1>
        </div>
        <div className="system-status">
          <span className={`status-indicator ${metrics.status === 'ONLINE' ? 'status-online' : 'status-offline'}`}></span>
          <span>Engine Status: {metrics.status}</span>
          <span className="text-muted ml-4">Uptime: {metrics.uptime}</span>
        </div>
      </header>

      {/* Main Grid */}
      <div className="dashboard-grid">
        
        {/* Top KPIs */}
        <div className="col-span-3 glass-card stat-card">
          <div className="stat-header">
            <span>Net P&L</span>
            <TrendingUp size={18} className="text-success" />
          </div>
          <div className="stat-value text-success">
            ${metrics.pnl.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}
          </div>
          <div className="stat-change text-success">
            <Activity size={14} />
            <span>+14.2% today</span>
          </div>
        </div>

        <div className="col-span-3 glass-card stat-card">
          <div className="stat-header">
            <span>Win Rate</span>
            <BarChart2 size={18} className="text-accent-blue" />
          </div>
          <div className="stat-value text-primary">
            {metrics.winRate}%
          </div>
          <div className="stat-change text-muted">
            <span>Across {metrics.totalOrders} total orders</span>
          </div>
        </div>

        <div className="col-span-3 glass-card stat-card">
          <div className="stat-header">
            <span>LNN Confidence</span>
            <Zap size={18} className="text-accent-purple" />
          </div>
          <div className="stat-value text-gradient-purple">
            {(metrics.confidenceAvg * 100).toFixed(1)}%
          </div>
          <div className="stat-change text-success">
            <span>High predictive state</span>
          </div>
        </div>

        <div className="col-span-3 glass-card stat-card">
          <div className="stat-header">
            <span>Risk Protection</span>
            <ShieldCheck size={18} className="text-accent-cyan" />
          </div>
          <div className="stat-value text-primary" style={{ fontSize: '1.25rem', marginTop: 'auto', marginBottom: 'auto' }}>
            {metrics.riskMode}
          </div>
        </div>

        {/* Charts Section */}
        <div className="col-span-8 glass-panel" style={{ padding: '24px' }}>
          <div className="card-title">
            <Activity className="text-accent-blue" size={20} />
            <span>Equity Curve (Real-time)</span>
          </div>
          <div className="chart-container">
            <ResponsiveContainer width="100%" height="100%">
              <AreaChart data={metrics.equityData} margin={{ top: 10, right: 10, left: 0, bottom: 0 }}>
                <defs>
                  <linearGradient id="colorEquity" x1="0" y1="0" x2="0" y2="1">
                    <stop offset="5%" stopColor="var(--accent-cyan)" stopOpacity={0.4}/>
                    <stop offset="95%" stopColor="var(--accent-cyan)" stopOpacity={0}/>
                  </linearGradient>
                </defs>
                <CartesianGrid strokeDasharray="3 3" stroke="rgba(255,255,255,0.05)" vertical={false} />
                <XAxis dataKey="time" stroke="var(--text-muted)" tick={{ fill: 'var(--text-secondary)' }} />
                <YAxis stroke="var(--text-muted)" tick={{ fill: 'var(--text-secondary)' }} tickFormatter={(value) => `$${value/1000}k`} />
                <Tooltip 
                  contentStyle={{ backgroundColor: 'var(--bg-card)', borderColor: 'var(--glass-border)', borderRadius: '8px', color: '#fff' }}
                  itemStyle={{ color: 'var(--accent-cyan)' }}
                />
                <Area type="monotone" dataKey="equity" stroke="var(--accent-cyan)" strokeWidth={3} fillOpacity={1} fill="url(#colorEquity)" />
                <Line type="monotone" dataKey="baseline" stroke="var(--text-muted)" strokeDasharray="5 5" strokeWidth={1} dot={false} />
              </AreaChart>
            </ResponsiveContainer>
          </div>
        </div>

        {/* Side Panel */}
        <div className="col-span-4 glass-panel" style={{ padding: '24px', display: 'flex', flexDirection: 'column', gap: '24px' }}>
          
          <div>
            <div className="card-title">
              <Server className="text-accent-purple" size={20} />
              <span>System Topology</span>
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: '12px' }}>
              <div className="glass-card" style={{ padding: '12px', display: 'flex', justifyContent: 'space-between' }}>
                <span className="text-secondary">Core Engine</span>
                <span className="badge badge-success">Rust Layer 2</span>
              </div>
              <div className="glass-card" style={{ padding: '12px', display: 'flex', justifyContent: 'space-between' }}>
                <span className="text-secondary">Intelligence</span>
                <span className="badge badge-info">Python LNN (Stateful)</span>
              </div>
              <div className="glass-card" style={{ padding: '12px', display: 'flex', justifyContent: 'space-between' }}>
                <span className="text-secondary">MT5 Gateway</span>
                <span className="badge badge-warning">ZMQ IPC</span>
              </div>
            </div>
          </div>

          <div style={{ flex: 1 }}>
            <div className="card-title">
              <Zap className="text-warning" size={20} />
              <span>Live LNN Inference</span>
            </div>
            <div className="chart-container" style={{ height: '150px' }}>
              <ResponsiveContainer width="100%" height="100%">
                <LineChart data={metrics.brainData}>
                  <CartesianGrid strokeDasharray="3 3" stroke="rgba(255,255,255,0.05)" vertical={false} />
                  <YAxis domain={[0, 1]} hide />
                  <Tooltip contentStyle={{ backgroundColor: 'var(--bg-card)', borderColor: 'var(--glass-border)' }} />
                  <Line type="stepAfter" dataKey="confidence" stroke="var(--accent-purple)" strokeWidth={2} dot={{ r: 3, fill: 'var(--accent-purple)' }} />
                </LineChart>
              </ResponsiveContainer>
            </div>
          </div>
        </div>

        {/* Transaction History */}
        <div className="col-span-12 glass-panel" style={{ padding: '24px' }}>
          <div className="card-title">
            <Clock className="text-primary" size={20} />
            <span>Recent Executions (Quantum Allocated)</span>
          </div>
          <div style={{ overflowX: 'auto' }}>
            <table className="data-table">
              <thead>
                <tr>
                  <th>Order ID</th>
                  <th>Symbol</th>
                  <th>Action</th>
                  <th>Size (Lots)</th>
                  <th>LNN Confidence</th>
                  <th>Net P&L</th>
                  <th>Time</th>
                </tr>
              </thead>
              <tbody>
                {metrics.recentTrades.map((trade) => (
                  <tr key={trade.id}>
                    <td className="text-secondary">#{trade.id}</td>
                    <td style={{ fontWeight: 600 }}>{trade.symbol}</td>
                    <td>
                      <span className={`badge ${trade.action === 'BUY' ? 'badge-success' : 'badge-danger'}`}>
                        {trade.action}
                      </span>
                    </td>
                    <td>{trade.lots.toFixed(2)}</td>
                    <td>
                      <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
                        <div style={{ width: '60px', height: '6px', background: 'rgba(255,255,255,0.1)', borderRadius: '3px', overflow: 'hidden' }}>
                          <div style={{ width: `${trade.confidence * 100}%`, height: '100%', background: 'var(--accent-purple)' }}></div>
                        </div>
                        <span className="text-muted" style={{ fontSize: '0.75rem' }}>{(trade.confidence * 100).toFixed(0)}%</span>
                      </div>
                    </td>
                    <td className={trade.pnl >= 0 ? 'text-success' : 'text-danger'} style={{ fontWeight: 600 }}>
                      {trade.pnl >= 0 ? '+' : ''}${Math.abs(trade.pnl).toFixed(2)}
                    </td>
                    <td className="text-muted">{trade.time}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>

      </div>
    </div>
  );
};

export default ZivyarDashboard;
