// The in-browser mock backend installs first, so no request ever leaves the machine.
import './mock/install'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { App } from './app/App'
import { dataSource } from './data/source'
import '@fontsource-variable/inter'
import '@fontsource-variable/jetbrains-mono'
import './theme/tokens.css'
import './theme/base.css'

// The prototype only has the in-browser mock. Asking for the live source fails loudly rather than
// silently showing mock data as if it were real.
const source = dataSource()
if (source !== 'mock') throw new Error('The live data source is not available in the prototype')
document.documentElement.dataset.source = source

const container = document.getElementById('root')
if (!container) throw new Error('index.html is missing #root')

const queryClient = new QueryClient({
  defaultOptions: { queries: { refetchOnWindowFocus: false, retry: 2, gcTime: 60_000 } },
})

createRoot(container).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <App />
    </QueryClientProvider>
  </StrictMode>,
)
