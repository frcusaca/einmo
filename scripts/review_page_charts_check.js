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
//   input/pic.svg  an SVG holding <script>document.title="pwned"</script>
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
  check((await page.$$eval(`${out} .chart`, els => els.length)) === 2, 'not one chart for each numeric column');
  // Seven bars: four for qty, three for change (a zero has no bar).
  check((await page.$$eval(`${out} .chart .bar`, els => els.length)) === 7, 'the bars drawn are not the seven expected');
  const captions = await page.$$eval(`${out} .chart .rendered-caption`, els => els.map(e => e.textContent));
  check(captions[0].includes('column 2 “qty”') && captions[0].includes('least 2.50, greatest 10'), `caption: ${captions[0]}`);
  check(captions[0].includes('Row 1 is taken as headings'), 'the chart does not say a row was taken as headings');
  const labels = await page.$$eval(`${out} .chart text`, els => els.map(e => e.textContent));
  check(labels.includes('2.50') && labels.includes('-2.5'), 'bars are not labelled with the cells as written');
  // Longer bar for the greater value.
  const widths = await page.$$eval(`${out} .chart >> nth=0 >> .bar`, els => els.map(e => e.getBoundingClientRect().width));
  check(widths[0] > widths[3] && widths[3] > widths[2] && widths[2] > widths[1], `bar lengths out of order: ${widths}`);
  // No label lies over another.
  const overlap = await page.$$eval(`${out} .chart svg`, svgs => svgs.some(svg => {
    const boxes = [...svg.querySelectorAll('text')].map(t => t.getBoundingClientRect());
    return boxes.some((a, i) => boxes.some((b, j) => i < j && a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom));
  }));
  check(!overlap, 'two labels of a chart lie over each other');

  await open('pic.svg');
  const sizes = await page.$$eval(`${out} .picture img`, els => els.map(e => e.naturalWidth));
  check(sizes.length === 1 && sizes[0] > 0, `the picture was not drawn: ${JSON.stringify(sizes)}`);
  check((await page.textContent(out)).includes('<svg'), 'the text of the picture is not shown');
  check((await page.title()) === 'einmo review', `a script in the picture ran: title is ${await page.title()}`);

  await open('a.txt');
  check((await page.$$eval(`${out} .chart, ${out} .picture`, els => els.length)) === 0, 'plain text was given a chart or a picture');

  await browser.close();
  if (problems.length) { console.log('PROBLEMS:\n- ' + problems.join('\n- ')); process.exit(1); }
  console.log('charts and pictures work in a browser');
})();
