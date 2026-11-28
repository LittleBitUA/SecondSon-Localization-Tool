import React from 'react'
import ReactDOM from 'react-dom/client'
import App from './App'
import './index.css'

class Boundary extends React.Component<{ children: React.ReactNode }, { err: Error | null }> {
  state = { err: null as Error | null }
  static getDerivedStateFromError(err: Error) { return { err } }
  render() {
    if (!this.state.err) return this.props.children
    return (
      <div style={{ padding: 24, color: '#f1f3f5', background: '#0b0d10', height: '100%', overflow: 'auto', fontFamily: 'sans-serif' }}>
        <h2>Сталася помилка інтерфейсу</h2>
        <p>Дані проєкту не пошкоджено — вони зберігаються в базі після кожної зміни. Перезапустіть програму.</p>
        <pre style={{ whiteSpace: 'pre-wrap', color: '#f06a6a' }}>{String(this.state.err.stack || this.state.err)}</pre>
      </div>
    )
  }
}

ReactDOM.createRoot(document.getElementById('root')!).render(
  <Boundary>
    <App />
  </Boundary>,
)
