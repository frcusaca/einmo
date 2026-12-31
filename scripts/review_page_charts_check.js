// Opens the review page in a real (headless) browser against a live
// einmo-review-server and checks the views EIMP-22 §S.5's prototype adds:
// a table's numeric columns drawn as bars, and a section that is a
// picture shown as one — without anything in the picture running.
//
// Needs playwright-core and a Chromium it can launch (not a dependency of
// this repository); see scripts/review_page_browser_check.js.
//
// The suite, made with `--command cat` and promoted to output:
//   input/t.csv    fruit,qty,change / apples,10,-2.5 / pears,2.50,4 / plums,5,0 / quinces,7.25,-1
//   input/pic.svg  an SVG of shapes and text only
//   input/bad.svg  an SVG holding <script>document.title="pwned"</script>
//   input/move.svg an SVG holding <set …/> (it would change after a second)
//   input/a.txt    hello
//
//   node scripts/review_page_charts_check.js '<the address the server printed>' [screenshot-prefix]
const { chromium } = require('playwright-core');

(async () => {
  const [,, address, shot] = process.argv;
  if (!address) { console.log('usage: review_page_charts_check.js <address> [screenshot-prefix]'); process.exit(2); }
  const problems = [];
  const check = (ok, what) => { if (!ok) problems.push(what); };
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 1700, height: 1000 } });
  page.on('console', m => { if (m.type() === 'error') problems.push('console: ' + m.text().slice(0, 300)); });
  page.on('pageerror', e => problems.push('page error: ' + String(e).slice(0, 300)));
  await page.goto(address);
  await page.waitForTimeout(1200);
  const names = await page.$$eval('#case-list .case-item .id', els => els.map(e => e.textContent));
  const open = async (name) => {
    check(names.includes(name), `the suite has no case ${name}`);
    await page.click(`#case-list .case-item >> nth=${names.indexOf(name)}`);
    await page.waitForTimeout(1500);
    if (shot) await page.screenshot({ path: `${shot}-${name}.png` });
  };

  await open('t.csv');
  const out = '#pane-output';
  check((await page.textContent(out)).includes('apples,10,-2.5'), 'the text of the table is not shown');
  check((await page.$$eval(`${out} .rendered table`, els => els.length)) === 1, 'the table is not drawn');
  // einmo does not guess that row 1 is headings: no bars until the
  // reviewer says so.
  check((await page.$$eval(`${out} .chart .bar`, els => els.length)) === 0, 'bars were drawn before row 1 was called headings');
  check((await page.textContent(`${out} .chart`)).includes('no bars with row 1 counted as data'), 'the page does not say why there are no bars');
  await page.click(`${out} .chart .heading-choice input`);
  await page.waitForTimeout(1500);
  check((await page.$$eval(`${out} .chart .bars`, els => els.length)) === 2, 'not one chart for each numeric column');
  // Seven bars: four for qty, three for change (a zero has no bar).
  check((await page.$$eval(`${out} .chart .bar`, els => els.length)) === 7, 'the bars drawn are not the seven expected');
  const captions = await page.$$eval(`${out} .chart .rendered-caption`, els => els.map(e => e.textContent));
  check(captions[0].includes('column 2 as bars') && captions[0].includes('least 2.50 greatest 10'), `caption: ${captions[0]}`);
  check(captions[0].includes('as you chose'), 'the chart does not say the headings were the reviewer\'s choice');
  // The heading cell is boxed apart from einmo's own words.
  check((await page.$$eval(`${out} .chart .from-result`, els => els.map(e => e.textContent))).includes('qty'), 'the heading cell is not set apart');
  const labels = await page.$$eval(`${out} .chart .value`, els => els.map(e => e.textContent));
  check(labels.includes('2.50') && labels.includes('-2.5'), 'bars are not labelled with the cells as written');
  // Longer bar for the greater value.
  const widths = await page.$$eval(`${out} .chart .bars >> nth=0 >> .bar`, els => els.map(e => e.getBoundingClientRect().width));
  check(widths[0] > widths[3] && widths[3] > widths[2] && widths[2] > widths[1], `bar lengths out of order: ${widths}`);
  // In a narrow window too, every bar and every value ends inside the
  // pane: a bar cut off by the pane's edge would look like its neighbour.
  const inside = async () => page.$eval(out, pane => {
    const edge = pane.getBoundingClientRect();
    return [...pane.querySelectorAll('.chart .bar, .chart .value, .chart .name')].every(el => {
      const box = el.getBoundingClientRect();
      return box.left >= edge.left - 0.5 && box.right <= edge.right + 0.5 && box.width > 0;
    });
  });
  check(await inside(), 'part of a chart lies outside its pane');
  await page.setViewportSize({ width: 900, height: 1000 });
  await page.waitForTimeout(300);
  check(await inside(), 'in a narrow window part of a chart lies outside its pane');
  const narrow = await page.$$eval(`${out} .chart .bars >> nth=0 >> .bar`, els => els.map(e => e.getBoundingClientRect().width));
  check(narrow[0] > narrow[3] && narrow[3] > narrow[2] && narrow[2] > narrow[1], `in a narrow window bar lengths are out of order: ${narrow}`);
  if (shot) await page.screenshot({ path: `${shot}-narrow.png` });
  await page.setViewportSize({ width: 1700, height: 1000 });

  if (names.includes('tiny.csv')) {
    // a,1000000 / b,1 / c,0 / d,-1: a value too small to see still has a
    // tick, on its own side of zero; zero has none.
    await open('tiny.csv');
    const ticks = await page.$$eval(`${out} .chart .track`, els => els.map(t => {
      const bar = t.querySelector('.bar'), zero = t.querySelector('.zero').getBoundingClientRect();
      if (!bar) return 'none';
      const box = bar.getBoundingClientRect();
      return box.width < 1.5 ? 'unseen' : (box.right <= zero.left + 1.5 ? 'left' : 'right');
    }));
    check(JSON.stringify(ticks) === JSON.stringify(['right', 'right', 'none', 'left']), `ticks: ${ticks}`);
  }

  await open('pic.svg');
  const sizes = await page.$$eval(`${out} .picture .frame img`, els => els.map(e => e.naturalWidth));
  check(sizes.length === 1 && sizes[0] > 0, `the picture was not drawn: ${JSON.stringify(sizes)}`);
  check((await page.textContent(out)).includes('<svg'), 'the text of the picture is not shown');
  check((await page.textContent(`${out} .picture`)).includes('PICTURE FROM THE RESULT'), 'the picture is not marked as the result\'s');

  for (const [name, why] of [['bad.svg', '<script>'], ['move.svg', '<set>']]) {
    await open(name);
    check((await page.$$eval(`${out} .picture`, els => els.length)) === 0, `${name} was shown as a picture`);
    const said = await page.$$eval(`${out} .picture-not-shown`, els => els.map(e => e.textContent).join(' '));
    check(said.includes('NOT SHOWN') && said.includes(why), `${name}: the page does not say why it is not shown: ${said}`);
    check((await page.textContent(out)).includes('<svg'), `${name}: its text is not shown`);
  }
  check((await page.title()) === 'einmo review', `a script in a picture ran: title is ${await page.title()}`);

  await open('a.txt');
  check((await page.$$eval(`${out} .chart, ${out} .picture`, els => els.length)) === 0, 'plain text was given a chart or a picture');

  await browser.close();
  if (problems.length) { console.log('PROBLEMS:\n- ' + problems.join('\n- ')); process.exit(1); }
  console.log('charts and pictures work in a browser');
})();
