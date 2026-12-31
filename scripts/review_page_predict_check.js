// Opens the review page in a real (headless) browser against a live
// einmo-review-server and checks the prediction prompt of EIMP-22 §S.4's
// prototype: with it on, a case's result is not on the page until the
// reviewer has written what they expect (or chosen to see it without),
// nothing can be promoted meanwhile, and the withheld case is not counted
// as served.
//
// Needs playwright-core and a Chromium it can launch (not a dependency of
// this repository); see scripts/review_page_browser_check.js.
//
// The suite, made with `--command 'tr a-z A-Z'` and promoted to output:
//   input/a.txt  alpha       input/b.txt  bravo       input/c.txt  charlie
//   input/d.txt  delta   (optional: the off-and-on check)
//
//   node scripts/review_page_predict_check.js '<the address the server printed>' [screenshot-prefix]
const { chromium } = require('playwright-core');

(async () => {
  const [,, address, shot] = process.argv;
  if (!address) { console.log('usage: review_page_predict_check.js <address> [screenshot-prefix]'); process.exit(2); }
  const problems = [];
  const check = (ok, what) => { if (!ok) problems.push(what); };
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 1500, height: 900 } });
  page.on('console', m => { if (m.type() === 'error') problems.push('console: ' + m.text().slice(0, 300)); });
  page.on('pageerror', e => problems.push('page error: ' + String(e).slice(0, 300)));
  const asked = [];
  page.on('request', r => asked.push(`${r.method()} ${new URL(r.url()).pathname}`));
  await page.goto(address);
  await page.waitForTimeout(1200);
  const whole = () => page.evaluate(() => document.body.innerText);
  const box = () => page.$eval('#predict-box', el => el.classList.contains('visible'));
  const open = async (nth) => { await page.click(`#case-list .case-item >> nth=${nth}`); await page.waitForTimeout(1500); };

  // Off by default: the result is shown as ever.
  await open(0);
  check((await whole()).includes('ALPHA'), 'with prediction off the result is not shown');
  check(!(await box()), 'the prediction box shows with prediction off');

  // On: the case already on the screen is not asked about; the next is.
  await page.keyboard.press('e');
  check((await page.textContent('#do-predict')).includes('on'), 'the button does not say prediction is on');
  check(!(await box()), 'a case already seen is asked about');
  asked.length = 0;
  await open(1);
  check(await box(), 'the prediction box does not show for a new case');
  check((await page.textContent('#pane-input')).includes('bravo'), 'the input is not shown while the result is withheld');
  check(!(await whole()).includes('BRAVO'), 'the result is on the page before a prediction');
  check(!asked.some(a => a.includes('/body/') || a.includes('/diff/')), `the result was fetched while withheld: ${asked}`);
  if (shot) await page.screenshot({ path: `${shot}-asking.png` });

  // Nothing is promoted or compared meanwhile.
  await page.keyboard.press('c');
  await page.keyboard.press('d');
  await page.waitForTimeout(500);
  check(!asked.some(a => a.startsWith('PUT') || a.includes('/diff/')), `a decision or diff went out while withheld: ${asked}`);
  check(!(await whole()).includes('BRAVO'), 'the diff key showed the result');

  // An empty prediction reveals nothing.
  await page.click('#do-reveal');
  await page.waitForTimeout(500);
  check(!(await whole()).includes('BRAVO'), 'an empty prediction revealed the result');

  // Typing in the box is typing: `c` and `v` there decide nothing.
  await page.fill('#predict-text', '');
  await page.type('#predict-text', 'the same word, in capitals <b>cv</b>');
  check(!asked.some(a => a.startsWith('PUT')), 'typing in the prediction box sent a decision');
  await page.keyboard.press('Control+Enter');
  await page.waitForTimeout(1500);
  check((await page.textContent('#pane-output')).includes('BRAVO'), 'the result is not shown after the prediction');
  check((await page.textContent('#predict-said')) === 'the same word, in capitals <b>cv</b>', 'the prediction is not shown beside the result as written');
  check((await page.$$eval('#predict-said b', els => els.length)) === 0, 'markup in a prediction became an element');
  await page.click('#do-surprised');
  check((await page.textContent('#predict-outcome')).includes('surprised'), 'the mark is not shown');
  await page.click('#do-matched');
  check((await page.textContent('#predict-outcome')).includes('changed 1 time'), 'a changed mark is not said to have been changed');
  check((await page.textContent('#predict-tally')).includes('predicted 1: matched 1, surprised 0, unmarked 0; shown without predicting 1'), `tally: ${await page.textContent('#predict-tally')}`);
  if (shot) await page.screenshot({ path: `${shot}-after.png` });

  // The third: shown without predicting, and counted as that.
  await open(2);
  check(!(await whole()).includes('CHARLIE'), 'the third result is on the page before a prediction');
  await page.click('#do-skip-predict');
  await page.waitForTimeout(1500);
  check((await page.textContent('#pane-output')).includes('CHARLIE'), 'the result is not shown after choosing to see it');
  check((await page.textContent('#predict-tally')).includes('shown without predicting 2'), `tally: ${await page.textContent('#predict-tally')}`);

  // Back to the second: not asked twice, and the prediction is still there.
  await open(1);
  check((await page.textContent('#pane-output')).includes('BRAVO'), 'a case predicted once is withheld again');
  check((await page.textContent('#predict-said')).includes('the same word'), 'the prediction is gone on coming back');

  // Off again: no box for a case never predicted.
  await page.keyboard.press('e');
  await open(2);
  check(!(await box()), 'the box shows for a case shown without predicting');

  // With a fourth case: turning prediction off over a withheld case
  // shows its result (it is not left hidden and promotable), and it is
  // counted as shown without predicting, not as predicted.
  const count = await page.$$eval('#case-list .case-item', els => els.length);
  if (count >= 4) {
    await page.keyboard.press('e');
    await open(3);
    check(await box(), 'the fourth case is not asked about');
    check(!(await whole()).includes('DELTA'), 'the fourth result is on the page before a prediction');
    await page.keyboard.press('e');
    await page.waitForTimeout(1500);
    check((await page.textContent('#pane-output')).includes('DELTA'), 'turning prediction off left the result hidden');
    await page.keyboard.press('e');
    await page.waitForTimeout(1500);
    check((await page.textContent('#predict-tally')).includes('predicted 1: matched 1, surprised 0, unmarked 0; shown without predicting 3'), `tally after off and on: ${await page.textContent('#predict-tally')}`);
    check(!(await box()), 'a case already shown is asked about after off and on');
  }

  await browser.close();
  if (problems.length) { console.log('PROBLEMS:\n- ' + problems.join('\n- ')); process.exit(1); }
  console.log('the prediction prompt works in a browser');
})();
