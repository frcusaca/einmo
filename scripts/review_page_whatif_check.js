// Opens the review page in a real (headless) browser against a live
// einmo-review-server started with --what-if-command, and runs a what-if
// from the page (EIMP-22 §S.13, prototype): the pane opens on the chosen
// case's input, a run on the unedited input is the same as the suite's
// result, a run on an edited input differs and says where, and closing
// the pane leaves the review as it was.
//
// Needs playwright-core and a Chromium it can launch (not a dependency of
// this repository); see scripts/review_page_browser_check.js.
//
//   einmo-review-server serve --tcp 127.0.0.1:38472 --token <token> \
//       --what-if-command cat <suite> &
//   node scripts/review_page_whatif_check.js '<the address the server printed>' [screenshot.png]
//
// The suite should have at least one case at output/, made with
// `--command cat`, whose input has no line "what-if-edit"; a case named
// crlf.txt with \r\n line endings is checked too if there is one.
const { chromium } = require('playwright-core');

(async () => {
  const [,, address, shot] = process.argv;
  if (!address) { console.log('usage: review_page_whatif_check.js <address> [screenshot.png]'); process.exit(2); }
  const problems = [];
  const check = (ok, what) => { if (!ok) problems.push(what); };
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 1400, height: 1000 } });
  page.on('console', m => { if (m.type() === 'error') problems.push('console: ' + m.text().slice(0, 300)); });
  page.on('pageerror', e => problems.push('page error: ' + String(e).slice(0, 300)));
  const text = sel => page.textContent(sel);
  const open = () => page.$eval('#whatif-overlay', el => el.classList.contains('visible'));

  await page.goto(address);
  await page.waitForTimeout(1500);
  check(await page.isVisible('#do-whatif'), 'the what-if button is not shown though the server has a command');
  const before = await text('#case-list');

  // With no case chosen there is nothing to run.
  await page.keyboard.press('w');
  await page.waitForTimeout(300);
  check(!(await open()), 'the what-if pane opened with no case chosen');
  // Choose the first case and let its input load.
  await page.keyboard.press('j');
  await page.waitForTimeout(1500);
  await page.keyboard.press('w');
  await page.waitForTimeout(300);
  check(await open(), 'w does not open the what-if pane');
  if (!(await open())) {
    await browser.close();
    console.log('PROBLEMS:\n- ' + problems.join('\n- '));
    process.exit(1);
  }
  check((await text('#whatif-command')).includes('the server will run: cat'), 'the pane does not show the command the server will run');
  const original = await page.inputValue('#whatif-input');
  check(original.length > 0, 'the pane does not start from the case\'s input');

  // Keys typed in the pane are text, not review commands.
  await page.focus('#whatif-input');
  await page.keyboard.press('End');
  const decisionsBefore = await page.$$eval('#case-list .case-item', els => els.map(e => e.textContent).join('|'));

  // Unedited: the same as what the suite holds.
  await page.click('#do-whatif-run');
  await page.waitForFunction(() => document.querySelector('#whatif-result .verdict'), null, { timeout: 20000 });
  check((await text('#whatif-result .verdict')).includes('the same as output'), `an unedited run is not the same: ${await text('#whatif-result .verdict')}`);

  // Edited: differs, and says where.
  await page.fill('#whatif-input', original + 'what-if-edit\ncv\n');
  await page.click('#do-whatif-run');
  await page.waitForFunction(() => {
    const v = document.querySelector('#whatif-result .verdict');
    return v && v.textContent.includes('differs');
  }, null, { timeout: 20000 }).catch(() => {});
  const verdict = await text('#whatif-result .verdict');
  check(verdict.includes('differs from output in:') && verdict.includes('OUTPUT'), `an edited run does not say it differs: ${verdict}`);
  check((await text('#whatif-result')).includes('+what-if-edit'), 'the difference does not show the added line');
  check((await text('#whatif-state')).includes('edited input'), 'the pane does not say it ran on the edited input');
  if (shot) await page.screenshot({ path: shot });

  // The letters typed (c, v) recorded no decision.
  const decisionsAfter = await page.$$eval('#case-list .case-item', els => els.map(e => e.textContent).join('|'));
  check(decisionsAfter === decisionsBefore, 'typing in the what-if pane changed the worklist');

  // A result that arrives after the pane was closed and opened again is
  // not shown in the new pane.
  await page.keyboard.press('Escape');
  await page.keyboard.press('w');
  await page.waitForTimeout(600);
  check(await open(), 'the pane does not open again');
  check((await text('#whatif-result')) === '', 'a reopened pane shows an earlier result');
  check(!(await page.isDisabled('#do-whatif-run')), 'run is disabled in a reopened pane');
  await page.fill('#whatif-input', original + 'x\n');

  // Reset, then close with Escape: the review is as it was.
  await page.click('#do-whatif-reset');
  check((await page.inputValue('#whatif-input')) === original, 'reset does not restore the suite\'s input');
  await page.keyboard.press('Escape');
  await page.waitForTimeout(200);
  check(!(await open()), 'Escape does not close the what-if pane');
  check((await text('#case-list')) === before, 'the worklist changed across a what-if');

  // An input with carriage returns, which a text box does not keep: run
  // untouched, it is the suite's own bytes and the same as the suite's
  // result. (Only if the suite has a case named crlf.txt.)
  const names = await page.$$eval('#case-list .case-item .id', els => els.map(e => e.textContent));
  if (names.includes('crlf.txt')) {
    await page.click(`#case-list .case-item >> nth=${names.indexOf('crlf.txt')}`);
    await page.waitForTimeout(1500);
    await page.keyboard.press('w');
    await page.waitForTimeout(600);
    check((await text('#whatif-command')).includes('carriage returns'), 'the pane does not say the input has carriage returns');
    await page.click('#do-whatif-run');
    await page.waitForFunction(() => document.querySelector('#whatif-result .verdict'), null, { timeout: 20000 });
    check((await text('#whatif-result .verdict')).includes('the same as output'), `an untouched CRLF input is not the same: ${await text('#whatif-result .verdict')}`);
    check((await text('#whatif-state')).includes('unedited'), 'an untouched CRLF input is called edited');
    await page.keyboard.press('Escape');
  }

  await browser.close();
  if (problems.length) { console.log('PROBLEMS:\n- ' + problems.join('\n- ')); process.exit(1); }
  console.log('the what-if pane works in a browser');
})();
