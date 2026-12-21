import init, { run } from './pkg/wisp.js';

const EXAMPLE = `(define (make-counter start)
  (lambda (step)
    (+ start step)))

(defmacro (when test body)
  (list 'if test body nil))

(define counter (make-counter 40))
(when (> (counter 2) 41)
  (print "the answer is" (counter 2)))`;

const source = document.querySelector('#source');
const lines = document.querySelector('#line-numbers');
const result = document.querySelector('#result');
const status = document.querySelector('#status');
const stepCount = document.querySelector('#step-count');
const tracePosition = document.querySelector('#trace-position');
const traceCard = document.querySelector('#trace-card');
const environment = document.querySelector('#environment');
const callStack = document.querySelector('#call-stack');
let trace = [];
let selected = -1;
let wasmReady = false;

source.value = EXAMPLE;

function updateLines() {
  const count = source.value.split('\n').length;
  lines.textContent = Array.from({ length: count }, (_, index) => index + 1).join('\n');
}

function escapeHtml(value) {
  return String(value).replace(/[&<>'"]/g, character => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', "'": '&#39;', '"': '&quot;' }[character]));
}

function renderInspector(items, empty) {
  if (!items.length) return `<span class="muted">${empty}</span>`;
  return items.map(item => `<span><b class="name">${escapeHtml(item.name)}</b> <span class="value">${escapeHtml(item.value)}</span></span>`).join('');
}

function renderStep(index) {
  selected = index;
  const event = trace[index];
  tracePosition.textContent = trace.length ? `${index + 1} / ${trace.length}` : '0 / 0';
  if (!event) {
    traceCard.classList.add('empty');
    traceCard.innerHTML = '<div class="trace-expression">No trace yet</div><div class="trace-meta">The current expression, bindings, and call stack appear here.</div>';
    environment.innerHTML = '<span class="muted">—</span>';
    callStack.innerHTML = '<span class="muted">—</span>';
    return;
  }
  traceCard.classList.remove('empty');
  traceCard.innerHTML = `<div class="trace-expression">${escapeHtml(event.expression)}</div><div class="trace-meta">line ${event.line || 1}, column ${event.column || 1} · step ${event.step}</div>`;
  environment.innerHTML = renderInspector(event.environment || [], 'global');
  callStack.innerHTML = event.call_stack?.length ? event.call_stack.map(name => `<span>↳ ${escapeHtml(name)}</span>`).join('') : '<span class="muted">top level</span>';
}

function showRun(payload) {
  trace = payload.trace || [];
  const output = payload.output?.length ? payload.output.join('\n') : '';
  if (payload.error) {
    result.className = 'result';
    result.innerHTML = `<span style="color:var(--pink)">✕ ${escapeHtml(payload.error)}</span>`;
    status.textContent = 'Error';
    status.classList.add('error');
  } else {
    result.className = 'result';
    result.textContent = `${output ? `${output}\n` : ''}⇒ ${payload.value ?? 'nil'}`;
    status.textContent = 'Ran successfully';
    status.classList.remove('error');
  }
  stepCount.textContent = `${trace.length} step${trace.length === 1 ? '' : 's'}`;
  renderStep(trace.length ? 0 : -1);
}

async function execute() {
  if (!wasmReady) {
    status.textContent = 'Loading runtime…';
    return;
  }
  try {
    showRun(JSON.parse(run(source.value)));
  } catch (error) {
    showRun({ error: error.message, trace: [] });
  }
}

source.addEventListener('input', updateLines);
source.addEventListener('scroll', () => { lines.scrollTop = source.scrollTop; });
document.querySelector('#run').addEventListener('click', execute);
document.querySelector('#hero-run').addEventListener('click', execute);
document.querySelector('#reset').addEventListener('click', () => { source.value = EXAMPLE; updateLines(); execute(); });
document.querySelector('#prev').addEventListener('click', () => renderStep(Math.max(0, selected - 1)));
document.querySelector('#next').addEventListener('click', () => renderStep(Math.min(trace.length - 1, selected + 1)));
document.addEventListener('keydown', event => {
  if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') { event.preventDefault(); execute(); }
});
updateLines();

init().then(() => { wasmReady = true; status.textContent = 'Runtime ready'; execute(); }).catch(error => {
  status.textContent = 'Runtime unavailable';
  status.classList.add('error');
  result.className = 'result';
  result.textContent = `WASM could not load: ${error.message}`;
});
