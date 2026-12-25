// The lint of REQ-UI-056 (T-UI-056): no rule evaluation, sizing, ledger, protection or fill logic
// under `ui/`. A lint cannot read meaning. It knows these five by two marks: the words in the two
// sides of a calculation or a comparison, and the name of a function. `eslint.config.js` says where
// it holds; the frozen mock is its only exception.

const PRICE = ['price', 'premium', 'ask', 'bid', 'cost', 'debit', 'credit']
const COUNT = ['qty', 'quantity', 'contracts', 'filled', 'multiplier']
const MONEY_TO_SPEND = ['amount', 'budget', 'capital', 'balance', 'equity', 'risk']
const STOP = ['stop', 'sl', 'tp', 'floor', 'ratchet', 'trail', 'trailing']
const MARKET = ['price', 'bid', 'ask', 'mark', 'last', 'mid', 'premium', 'high', 'low']
const INDICATOR = ['vwap', 'ema', 'sma', 'rsi', 'macd', 'vix', 'vog', 'moxy', 'atr', 'adx']

const COMPARE = ['<', '<=', '>', '>=']
const TIMES = ['*', '*=']
const OVER = ['/', '/=']

/** Each kind of logic: the operators, and the words one side and the other side must hold. */
const CALCULATIONS = [
  { kind: 'rule evaluation', operators: COMPARE, one: INDICATOR, other: null },
  { kind: 'sizing', operators: OVER, one: MONEY_TO_SPEND, other: [...PRICE, 'loss'], ordered: true },
  { kind: 'ledger', operators: TIMES, one: [...PRICE, 'mark', 'entry', 'exit'], other: COUNT },
  { kind: 'ledger', operators: OVER, one: ['price', 'cost', 'premium'], other: COUNT, ordered: true },
  { kind: 'protection', operators: COMPARE, one: STOP, other: MARKET },
  { kind: 'protection', operators: TIMES, one: STOP, other: ['price', 'premium', 'cost', 'entry'] },
  { kind: 'fill', operators: COMPARE, one: ['limit'], other: MARKET },
]

/** Names a function of each kind would have, as whole words with a space between. */
const FUNCTIONS = [
  ['rule evaluation', /\b(evaluate (rule|condition|signal|scanner|gate)|cross(es|ed) (above|below)|(rule|condition) (matches|holds|passes))s?\b/],
  ['sizing', /\b(position size|size (position|order|trade)|(compute|calc) size|(contracts|quantity|qty) for|max (contracts|qty))s?\b/],
  ['ledger', /\b((realized|unrealized|compute|calc) pn ?l|cost basis|(avg|average) cost|(apply|book) fill|post ledger)s?\b/],
  ['protection', /\b(stop (price|level)|trail(ing)? stop|ratchet|protective stop|should exit|exit due)s?\b/],
  ['fill', /\b((simulate|try) fill|fill price|fill order|match order)s?\b/],
]

const wordsOf = (name) => name.split(/_|(?<=[a-z0-9])(?=[A-Z])|(?<=[A-Z])(?=[A-Z][a-z])/).map((word) => word.toLowerCase())

/** The words of every value named in an expression, and of a function called by its own name. Method names and property keys are not read. */
function wordsIn(node, found = new Set()) {
  if (node.type === 'Identifier') {
    for (const word of wordsOf(node.name)) found.add(word)
  } else if (node.type === 'MemberExpression') {
    wordsIn(node.computed ? node.object : node.property, found)
    if (node.computed) wordsIn(node.property, found)
  } else if (node.type === 'CallExpression') {
    // `ema(…)` is read; `Math.floor` is not, or every rounding would name a protection floor.
    wordsIn(node.callee.type === 'MemberExpression' ? node.callee.object : node.callee, found)
    node.arguments.forEach((argument) => { wordsIn(argument, found) })
  } else {
    for (const key of ['left', 'right', 'argument', 'expression', 'test', 'consequent', 'alternate']) {
      if (node[key]?.type) wordsIn(node[key], found)
    }
  }
  return found
}

const holds = (words, list) => list === null || list.some((word) => words.has(word))

function kindOfCalculation(operator, left, right) {
  const [a, b] = [wordsIn(left), wordsIn(right)]
  return CALCULATIONS.find((c) => c.operators.includes(operator)
    && ((holds(a, c.one) && holds(b, c.other)) || (!c.ordered && holds(b, c.one) && holds(a, c.other))))?.kind
}

/** A name with a capital first letter is a component, and one with such an ending gives a text or a part of a page: they show and do not compute. */
const kindOfFunction = (name) => (/^[A-Z]|(Text|Label|Tone|Cell|Row|Note|Form)$/.test(name) ? undefined : FUNCTIONS.find(([, pattern]) => pattern.test(wordsOf(name).join(' ')))?.[0])

/** The name a function goes by, or null. */
function functionName(node) {
  if (node.id) return node.id.name
  const holder = node.parent
  if (holder.type === 'VariableDeclarator') return holder.id.name
  return holder.type === 'Property' || holder.type === 'MethodDefinition' || holder.type === 'PropertyDefinition' ? holder.key.name : null
}

const noLogic = {
  meta: {
    type: 'problem',
    schema: [],
    messages: { logic: 'This looks like {{kind}} logic. It belongs to the engine; the page shows what the engine says (REQ-UI-056).' },
  },
  create(context) {
    const report = (node, kind) => { if (kind) context.report({ node, messageId: 'logic', data: { kind } }) }
    const calculation = (node) => { report(node, kindOfCalculation(node.operator, node.left, node.right)) }
    const named = (node) => {
      const name = functionName(node)
      if (name) report(node, kindOfFunction(name))
    }
    return {
      BinaryExpression: calculation,
      AssignmentExpression: calculation,
      FunctionDeclaration: named,
      FunctionExpression: named,
      ArrowFunctionExpression: named,
    }
  },
}

export const engineLogic = { rules: { 'no-logic': noLogic } }
