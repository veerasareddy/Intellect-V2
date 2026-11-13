import '@fontsource/inter/400.css'
import '@fontsource/inter/600.css'
import '@fontsource/inter/800.css'
import '@fontsource/jetbrains-mono/400.css'
import '@fontsource/jetbrains-mono/700.css'
import '@fontsource/dancing-script/700.css'
import './dna/tokens.css'
import './app/app.css'
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import App from './app/App'
import { installNetworkGuard } from './client/networkGuard'

installNetworkGuard()
createRoot(document.getElementById('root')!).render(<StrictMode><App /></StrictMode>)
