import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import fs from 'fs'
import path from 'path'

// Custom plugin to serve the latest metrics from the Rust engine
const rustMetricsPlugin = () => ({
  name: 'rust-metrics-api',
  configureServer(server) {
    server.middlewares.use('/api/metrics', (req, res) => {
      const metricsPath = '/tmp/zivyar_paper_autopilot_report.json';
      res.setHeader('Content-Type', 'application/json')
      if (fs.existsSync(metricsPath)) {
        res.end(fs.readFileSync(metricsPath))
      } else {
        res.statusCode = 404
        res.end(JSON.stringify({ error: 'Metrics file not found. Run the Rust engine first.' }))
      }
    })
  }
})

// https://vite.dev/config/
export default defineConfig({
  plugins: [react(), rustMetricsPlugin()],
})
