// Runs the review page's own script (src/dhtml/review.html) against a live
// einmo-review-server, without a browser: a minimal stand-in for the DOM,
// with fetch routed to the server's unix socket. It opens every case, asks
// for its diff, decides "promote to checked" for each, shows the plan and
// executes it — and fails if the page reports an error, cannot show a
// case's output, or sends a request a browser would cut short.
//
// It checks the page's logic and its requests. It does not check layout,
// styling, keyboard handling or the event stream: those need a browser.
//
//   einmo-review-server serve --socket /tmp/s.sock <suite> &     # prints the session id
//   node scripts/review_page_check.js src/dhtml/review.html /tmp/s.sock <session>
//
// The suite should have cases at output/ and none yet at checked/.
const http = require('http'), fs = require('fs'), vm = require('vm');
const [,, htmlPath, socketPath, session] = process.argv;
const html = fs.readFileSync(htmlPath, 'utf8');
const script = html.match(/<script>([\s\S]*)<\/script>/)[1];
class El {
  constructor(id){ this.id=id; this.children=[]; this._text=''; this._html=''; this.style={}; this.value='';
    this.className=''; const set=new Set(); this.classList={add:c=>set.add(c),remove:c=>set.delete(c),contains:c=>set.has(c)}; }
  set textContent(v){ this._text=String(v); this._html=''; this.children=[]; } get textContent(){ return this._text; }
  set innerHTML(v){ this._html=String(v); this._text=''; if(v==='') this.children=[]; } get innerHTML(){ return this._html; }
  appendChild(c){ this.children.push(c); return c; } addEventListener(){} scrollIntoView(){}
}
const els = {}; const requests = [];
const document = { getElementById: id => els[id] || (els[id]=new El(id)), createElement: t => new El(null),
  addEventListener: (n,f) => { document['_'+n]=f; } };
const location = { origin: 'http://page', pathname: `/review/${session}`, search: '', hash: '' };
function fetch(url, opts={}) {
  const u = new URL(url);                    // what a browser would do with the string
  requests.push(`${opts.method||'GET'} ${u.pathname}${u.search}${u.hash?'  [dropped fragment '+u.hash+']':''}`);
  return new Promise((resolve, reject) => {
    const req = http.request({ socketPath, path: u.pathname+u.search, method: opts.method||'GET', headers: opts.headers||{} }, res => {
      let body=''; res.on('data', d => body+=d); res.on('end', () => resolve({ ok: res.statusCode<300, status: res.statusCode,
        statusText: String(res.statusCode), json: async () => JSON.parse(body), text: async () => body }));
    });
    req.on('error', reject); if (opts.body) req.write(opts.body); req.end();
  });
}
const toasts = [];
const ctx = { document, location, fetch, history:{replaceState(){}}, sessionStorage:{getItem(){return null},setItem(){}}, TextDecoder, URLSearchParams, console, setTimeout, clearTimeout,
  EventSource: class { addEventListener(){} }, prompt: () => 'flag reason from the page', JSON, Math, Error, String };
vm.createContext(ctx);
vm.runInContext(script + `
;globalThis.__t = { cases: () => cases, selectCase, toggleDiff, showPlan, decide, flagCurrent, retractCurrent, claimCurrent, undecide, refreshCases, executePlan };
const _toast = toast; toast = (m) => { __toasts.push(m); };`, Object.assign(ctx, { __toasts: toasts }));
const sleep = ms => new Promise(r => setTimeout(r, ms));
const problems = [];
(async () => {
  await sleep(800);
  const t = ctx.__t; const names = t.cases().map(c => c.id);
  console.log(`${names.length} case(s): ${JSON.stringify(names)}`);
  if (names.length === 0) problems.push('the page listed no cases');
  for (let i = 0; i < names.length; i++) {
    await t.selectCase(i); await sleep(150);
    const out = els['pane-output'].textContent;
    if (!out.includes('=== OUTPUT ===')) problems.push(`${names[i]}: output pane shows ${JSON.stringify(out.slice(0, 120))}`);
    await t.toggleDiff(); await sleep(150);
    await t.toggleDiff(); await sleep(100);
    await t.claimCurrent(); await sleep(100);
    await t.decide('promote', 'checked'); await sleep(150);
  }
  await t.showPlan(); await sleep(300);
  const planned = els['plan-actions'].children.length;
  if (planned < names.length) problems.push(`the plan shows ${planned} action(s) for ${names.length} decision(s)`);
  els['plan-confirm'].value = 'PROMOTE'; await t.executePlan(); await sleep(1500);
  for (const m of toasts) if (/^(error|execute failed)/.test(m)) problems.push(`the page reported: ${m}`);
  if (!toasts.some(m => m.startsWith(`executed: ${names.length},`))) problems.push(`no "executed: ${names.length}" report; last: ${toasts[toasts.length - 1]}`);
  for (const r of requests) if (r.includes('dropped fragment')) problems.push(`request cut short: ${r}`);
  if (problems.length === 0) { console.log('review page check: passed'); process.exit(0); }
  console.log('review page check: FAILED'); for (const p of [...new Set(problems)]) console.log('  ' + p);
  process.exit(1);
})().catch(e => { console.log('review page check: the page threw', e); process.exit(1); });
