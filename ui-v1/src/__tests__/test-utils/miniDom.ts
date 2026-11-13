/**
 * Minimal in-memory DOM so react-dom/client can mount and re-render a tree
 * under vitest's node environment (the repo has no jsdom/happy-dom).
 *
 * Scope: render-count tests only. It supports the node operations React's
 * DOM host config uses (create, insert, remove, attributes, inline style,
 * text) and inert event listeners. It does not lay out, dispatch events or
 * parse HTML. Use `installMiniDom()` in beforeAll and the returned
 * `uninstall` in afterAll.
 */

type Listener = (ev: unknown) => void

class MiniStyle {
  [key: string]: unknown
  setProperty(name: string, value: string) { this[name] = value }
  removeProperty(name: string) { delete this[name] }
  getPropertyValue(name: string) { return (this[name] as string) ?? '' }
}

class MiniNode {
  nodeType: number
  nodeName: string
  parentNode: MiniNode | null = null
  childNodes: MiniNode[] = []
  ownerDocument: MiniDocument | null
  private _listeners: Record<string, Listener[]> = {}
  constructor(nodeType: number, nodeName: string, ownerDocument: MiniDocument | null) {
    this.nodeType = nodeType
    this.nodeName = nodeName
    this.ownerDocument = ownerDocument
  }
  get firstChild(): MiniNode | null { return this.childNodes[0] ?? null }
  get lastChild(): MiniNode | null { return this.childNodes[this.childNodes.length - 1] ?? null }
  get parentElement(): MiniNode | null { return this.parentNode }
  get nextSibling(): MiniNode | null {
    const p = this.parentNode
    if (!p) return null
    return p.childNodes[p.childNodes.indexOf(this) + 1] ?? null
  }
  get previousSibling(): MiniNode | null {
    const p = this.parentNode
    if (!p) return null
    return p.childNodes[p.childNodes.indexOf(this) - 1] ?? null
  }
  appendChild<T extends MiniNode>(child: T): T {
    if (child.parentNode) child.parentNode.removeChild(child)
    child.parentNode = this
    this.childNodes.push(child)
    return child
  }
  insertBefore<T extends MiniNode>(child: T, ref: MiniNode | null): T {
    if (ref == null) return this.appendChild(child)
    if (child.parentNode) child.parentNode.removeChild(child)
    const idx = this.childNodes.indexOf(ref)
    child.parentNode = this
    this.childNodes.splice(idx < 0 ? this.childNodes.length : idx, 0, child)
    return child
  }
  removeChild<T extends MiniNode>(child: T): T {
    const idx = this.childNodes.indexOf(child)
    if (idx >= 0) this.childNodes.splice(idx, 1)
    child.parentNode = null
    return child
  }
  contains(other: MiniNode | null): boolean {
    for (let n: MiniNode | null = other; n; n = n.parentNode) if (n === this) return true
    return false
  }
  get textContent(): string {
    return this.childNodes.map(c => c.textContent).join('')
  }
  set textContent(v: string) {
    for (const c of this.childNodes) c.parentNode = null
    this.childNodes = []
    if (v) this.appendChild(new MiniText(String(v), this.ownerDocument))
  }
  addEventListener(type: string, fn: Listener) {
    (this._listeners[type] ??= []).push(fn)
  }
  removeEventListener(type: string, fn: Listener) {
    this._listeners[type] = (this._listeners[type] ?? []).filter(f => f !== fn)
  }
  dispatchEvent() { return true }
}

class MiniText extends MiniNode {
  data: string
  constructor(data: string, doc: MiniDocument | null) {
    super(3, '#text', doc)
    this.data = data
  }
  get nodeValue() { return this.data }
  set nodeValue(v: string) { this.data = v }
  override get textContent() { return this.data }
  override set textContent(v: string) { this.data = v }
}

class MiniComment extends MiniNode {
  data: string
  constructor(data: string, doc: MiniDocument | null) {
    super(8, '#comment', doc)
    this.data = data
  }
  override get textContent() { return '' }
  override set textContent(_v: string) { /* inert */ }
}

class MiniElement extends MiniNode {
  tagName: string
  localName: string
  namespaceURI: string
  attributes: Record<string, string> = {}
  style = new MiniStyle()
  constructor(tag: string, doc: MiniDocument | null, ns = 'http://www.w3.org/1999/xhtml') {
    super(1, tag.toUpperCase(), doc)
    this.tagName = tag.toUpperCase()
    this.localName = tag.toLowerCase()
    this.namespaceURI = ns
  }
  setAttribute(name: string, value: unknown) { this.attributes[name] = String(value) }
  setAttributeNS(_ns: string | null, name: string, value: unknown) { this.setAttribute(name, value) }
  getAttribute(name: string) { return name in this.attributes ? this.attributes[name] : null }
  hasAttribute(name: string) { return name in this.attributes }
  removeAttribute(name: string) { delete this.attributes[name] }
  removeAttributeNS(_ns: string | null, name: string) { this.removeAttribute(name) }
  focus() { /* inert */ }
  blur() { /* inert */ }
}

class MiniDocument extends MiniNode {
  documentElement: MiniElement
  head: MiniElement
  body: MiniElement
  activeElement: MiniElement | null
  defaultView: unknown = null
  constructor() {
    super(9, '#document', null)
    this.ownerDocument = null
    this.documentElement = new MiniElement('html', this)
    this.head = new MiniElement('head', this)
    this.body = new MiniElement('body', this)
    this.documentElement.appendChild(this.head)
    this.documentElement.appendChild(this.body)
    this.appendChild(this.documentElement)
    this.activeElement = this.body
  }
  createElement(tag: string) { return new MiniElement(tag, this) }
  createElementNS(ns: string, tag: string) { return new MiniElement(tag, this, ns) }
  createTextNode(data: string) { return new MiniText(data, this) }
  createComment(data: string) { return new MiniComment(data, this) }
  getElementById() { return null }
  querySelector() { return null }
  querySelectorAll() { return [] }
}

const KEYS = ['window', 'document', 'navigator', 'localStorage', 'sessionStorage', 'HTMLElement', 'HTMLIFrameElement', 'Node', 'IS_REACT_ACT_ENVIRONMENT'] as const

export interface MiniDomHandle {
  document: MiniDocument
  /** A fresh detached container element to mount a root into. */
  container: () => MiniElement
  uninstall: () => void
}

export function installMiniDom(): MiniDomHandle {
  const g = globalThis as Record<string, unknown>
  const saved: Record<string, PropertyDescriptor | undefined> = {}
  for (const k of KEYS) saved[k] = Object.getOwnPropertyDescriptor(g, k)

  const document = new MiniDocument()
  const makeStorage = () => {
    const store: Record<string, string> = {}
    return {
      getItem: (k: string) => (k in store ? store[k] : null),
      setItem: (k: string, v: string) => { store[k] = String(v) },
      removeItem: (k: string) => { delete store[k] },
      clear: () => { for (const k of Object.keys(store)) delete store[k] },
    }
  }
  const localStorage = makeStorage()
  const sessionStorage = makeStorage()
  const win: Record<string, unknown> = {
    document,
    location: { protocol: 'http:', host: 'localhost', hash: '', href: 'http://localhost/', pathname: '/', search: '' },
    history: { replaceState() { /* inert */ }, pushState() { /* inert */ } },
    localStorage,
    sessionStorage,
    addEventListener() { /* inert */ },
    removeEventListener() { /* inert */ },
    getComputedStyle: () => new MiniStyle(),
    setTimeout, clearTimeout, setInterval, clearInterval,
  }
  const HTMLIFrameElement = class HTMLIFrameElement extends MiniElement {}
  win.window = win
  win.self = win
  win.HTMLElement = MiniElement
  win.HTMLIFrameElement = HTMLIFrameElement
  win.Node = MiniNode
  document.defaultView = win

  const define = (k: string, v: unknown) =>
    Object.defineProperty(g, k, { value: v, configurable: true, writable: true })
  define('window', win)
  define('document', document)
  define('navigator', { userAgent: 'node', platform: 'node' })
  define('localStorage', localStorage)
  define('sessionStorage', sessionStorage)
  define('HTMLElement', MiniElement)
  define('HTMLIFrameElement', HTMLIFrameElement)
  define('Node', MiniNode)
  define('IS_REACT_ACT_ENVIRONMENT', true)

  return {
    document,
    container: () => document.body.appendChild(new MiniElement('div', document)),
    uninstall: () => {
      for (const k of KEYS) {
        const d = saved[k]
        if (d) Object.defineProperty(g, k, d)
        else delete g[k]
      }
    },
  }
}
