// Opens the review page in a real (headless) browser against a live
// einmo-review-server and reviews a suite with it, by keyboard and mouse.
// Unlike scripts/review_page_check.js (node only, a stand-in for the DOM),
// this checks what only a browser can: that the page runs under the
// security policy it is served with, that nothing lies over the buttons,
// that the keys work, and that the event stream arrives.
//
// Needs playwright-core and a Chromium it can launch (not a dependency of
// this repository):
//
//   npm install playwright-core && npx playwright-core install chromium-headless-shell
//   einmo-review-server serve --tcp 127.0.0.1:38471 --token <token> <suite> &
//   node scripts/review_page_browser_check.js '<the address the server printed>' [screenshot.png]
//
// The suite should have at least two cases at output/ and none at checked/.
const { chromium } = require('playwright-core');

(async () => {
  const [,, address, shot] = process.argv;
  if (!address) { console.log('usage: review_page_browser_check.js <address> [screenshot.png]'); process.exit(2); }
  const problems = [];
  const check = (ok, what) => { if (!ok) problems.push(what); };
  const browser = await chromium.launch();
  const page = await browser.newPage();
  page.on('console', m => { if (m.type() === 'error') problems.push('console: ' + m.text().slice(0, 300)); });
  page.on('pageerror', e => problems.push('page error: ' + String(e).slice(0, 300)));
  page.on('dialog', d => d.accept('a reason typed in the browser'));
  const text = sel => page.textContent(sel);
  const active = () => page.$$eval('#case-list .case-item.active .id', els => els.map(e => e.textContent).join());
  const settle = () => page.waitForTimeout(500);

  // 1. Without the token the page loads and says what is missing.
  const bare = address.replace(/#.*$/, '');
  const first = await page.goto(bare);
  await page.waitForTimeout(1200);
  check(first.status() === 200, `the page itself answered ${first.status()} without a token`);
  if (bare !== address) {
    check((await text('#pane-output')).includes('needs its token'), 'without a token the page does not say what is missing');
    // The refusal itself is expected here, and the browser logs it.
    for (let i = problems.length - 1; i >= 0; i--) if (problems[i].includes('401')) problems.splice(i, 1);
  }

  // 2. With the printed address: listed, and the token gone from the address bar.
  await page.goto('about:blank');
  await page.goto(address);
  await page.waitForTimeout(1500);
  check(!page.url().includes('token='), 'the token is still in the address bar');
  const names = await page.$$eval('#case-list .case-item .id', els => els.map(e => e.textContent));
  console.log(`${names.length} case(s): ${JSON.stringify(names)}`);
  check(names.length >= 2, 'fewer than two cases listed');
  check((await text('#event-log')) === 'connected', `event line says ${JSON.stringify(await text('#event-log'))}`);

  // 3. Mouse: open the first case; every stage pane says something plain.
  await page.click('#case-list .case-item >> nth=0'); await settle();
  check((await text('#pane-output')).includes('=== OUTPUT ==='), 'the output pane does not show the output');
  check(!(await text('#pane-input')).startsWith('('), 'the input pane does not show the input');
  check((await text('#pane-checked')) === '(nothing at checked yet)', `checked pane: ${JSON.stringify((await text('#pane-checked')).slice(0, 80))}`);

  // 4. Keys: move, decide, undo, diff.
  await page.keyboard.press('ArrowDown'); await settle();
  check((await active()) === names[1], `ArrowDown selected ${JSON.stringify(await active())}`);
  await page.keyboard.press('ArrowUp'); await settle();
  check((await active()) === names[0], `ArrowUp selected ${JSON.stringify(await active())}`);
  await page.keyboard.press('c'); await settle();
  check((await text('#toast')).startsWith('decided: promote'), `after "c": ${JSON.stringify(await text('#toast'))}`);
  check((await text('#event-log')).includes('decision-made'), 'no decision-made event arrived');
  await page.keyboard.press('u'); await settle();
  check((await text('#toast')).startsWith('undone'), `after "u": ${JSON.stringify(await text('#toast'))}`);
  await page.keyboard.press('d'); await settle();
  check((await text('#pane-checked')).includes('nothing at checked yet'), 'diff of an unchecked case is not explained');
  await page.keyboard.press('d'); await settle();

  // (EIMP-22 prototype.) A section that is a table is also drawn as one,
  // and what a cell holds is text: markup in a result makes no element.
  const cellTexts = await page.$$eval('.rendered td', els => els.map(e => e.textContent));
  console.log(`rendered table cell(s) on the open case: ${cellTexts.length}`);
  const made = await page.$$eval('.rendered img, .rendered script, .rendered b', els => els.length);
  check(made === 0, `a rendered table made ${made} element(s) out of a cell's text`);
  if (cellTexts.some(t => t.includes('<'))) {
    check(cellTexts.some(t => t.includes('<img')), 'the markup in a cell is not shown as the text it is');
  }

  // 5. Decide every case with the button (nothing may lie over it), then the plan.
  for (let i = 0; i < names.length; i++) {
    await page.click(`#case-list .case-item >> nth=${i}`); await settle();
    await page.click('button:has-text("c: checked")', { timeout: 5000 }); await settle();
  }
  await page.keyboard.press('p'); await settle();
  check(await page.$eval('#plan-overlay', e => getComputedStyle(e).display !== 'none'), '"p" did not open the plan');
  const planned = await page.$$eval('#plan-actions > :not(.coverage)', els => els.length);
  check(planned === names.length, `the plan shows ${planned} action(s) for ${names.length} decision(s)`);
  // (EIMP-22 prototype.) Before confirming: what the promotions rest on.
  const coverage = await page.$$eval('#plan-actions > .coverage', els => els.map(e => e.textContent).join('\n'));
  check(coverage.includes(`${names.length} case(s) to checked`), `the plan's coverage view does not count the cases: ${JSON.stringify(coverage)}`);
  check(coverage.includes('never served to this session'), 'the coverage view does not say what was never served');
  // Typing in the plan must not act as keys on the page behind it.
  await page.fill('#plan-confirm', 'PROMOTE');
  await page.click('#plan-overlay button:has-text("execute")', { timeout: 5000 });
  await page.waitForTimeout(1800);
  check((await text('#toast')) === `executed: ${names.length}, skipped: 0`, `after execute: ${JSON.stringify(await text('#toast'))}`);
  check((await text('#event-log')).includes('"executed"'), 'no executed event arrived');
  await page.click('#case-list .case-item >> nth=0'); await settle();
  check((await text('#pane-checked')).includes('=== OUTPUT ==='), 'the checked pane does not show the promoted result');
  await page.keyboard.press('d'); await settle();
  check((await page.$$('#pane-checked .diff-line')).length > 0, 'no diff lines after promotion');
  check((await text('#pane-checked')).includes('already reads the same as output'), 'an unchanged stage is not called unchanged');
  await page.keyboard.press('d'); await settle();

  // 6. A reload keeps working (the token is kept for this tab).
  await page.reload(); await page.waitForTimeout(1200);
  check((await page.$$('#case-list .case-item')).length === names.length, 'after a reload the cases are not listed');

  if (shot) await page.screenshot({ path: shot });
  await browser.close();
  const unique = [...new Set(problems)];
  if (unique.length === 0) { console.log('review page browser check: passed'); process.exit(0); }
  console.log('review page browser check: FAILED'); for (const p of unique) console.log('  ' + p);
  process.exit(1);
})().catch(e => { console.log('review page browser check: FAILED', String(e).slice(0, 700)); process.exit(1); });
