import base from './playwright.config'
const web = Array.isArray(base.webServer) ? base.webServer[0] : base.webServer
export default { ...base, use: { ...base.use, baseURL: 'http://127.0.0.1:5397' }, webServer: { ...web, command: 'npx vite build --mode development && npx vite preview --host 127.0.0.1 --port 5397 --strictPort', url: 'http://127.0.0.1:5397/' } }
