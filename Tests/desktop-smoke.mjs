import assert from 'node:assert/strict';
import { mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { resolve, join } from 'node:path';

const targets = await (await fetch('http://127.0.0.1:9227/json/list')).json();
const page = targets.find(target => target.type === 'page' && target.url.includes('tauri'));
assert.ok(page, JSON.stringify(targets));
const socket = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((done, fail) => {
  socket.addEventListener('open', done, { once: true });
  socket.addEventListener('error', fail, { once: true });
});
let nextId = 0;
function request(method, params) {
  const id = ++nextId;
  return new Promise((done, fail) => {
    const timer = setTimeout(() => fail(Error(method + ' timed out')), 30000);
    function receive(event) {
      const message = JSON.parse(event.data);
      if (message.id !== id) return;
      clearTimeout(timer);
      socket.removeEventListener('message', receive);
      if (message.error) fail(Error(JSON.stringify(message.error)));
      else done(message.result);
    }
    socket.addEventListener('message', receive);
    socket.send(JSON.stringify({ id, method, params }));
  });
}
async function evaluate(expression) {
  const { result, exceptionDetails } = await request('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (exceptionDetails) throw Error(JSON.stringify(exceptionDetails));
  return result.value;
}
const root = resolve('.tmp/smoke');
const source = join(root, '混合');
const output = await mkdtemp(join(root, '导出-'));
async function invoke(command, args) {
  return evaluate('window.__TAURI_INTERNALS__.invoke(' + JSON.stringify(command) + ',' + JSON.stringify(args ?? {}) + ')');
}
try {
  assert.match(await evaluate('document.body.innerText'), /拖入文件或文件夹/);
  assert.equal(await evaluate("document.querySelector('header').innerText.trim()"), '');
  assert.ok(await evaluate("document.querySelector('header img').naturalWidth"));
  assert.equal(await evaluate('getComputedStyle(document.documentElement).colorScheme'), 'light');
  assert.equal(await evaluate('getComputedStyle(document.body).color'), 'rgb(0, 0, 0)');
  assert.equal(await invoke('plugin:window|is_maximized', { label: 'main' }), true);
  assert.equal(await evaluate("document.querySelector('footer') === null"), true);
  const contextMenuBlocked = selector => evaluate(`!document.querySelector(${JSON.stringify(selector)}).dispatchEvent(
    new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2 }))`);
  assert.ok(await contextMenuBlocked('.drop'));
  assert.ok(await contextMenuBlocked('.levels'));
  assert.ok(await evaluate("['.files', 'aside'].every(selector => parseFloat(getComputedStyle(document.querySelector(selector)).borderRadius) > 0)"));
  assert.deepEqual(await evaluate("Array.from(document.querySelectorAll('.levels label'), node => node.textContent)"),
    ['不压缩', '轻微压缩', '适中压缩', '大幅压缩']);
  assert.equal(await evaluate("document.querySelector('legend').textContent"), '压缩程度');
  const shot = await request('Page.captureScreenshot', { format: 'png' });
  await writeFile(join(root, 'desktop.png'), Buffer.from(shot.data, 'base64'));
  await evaluate("document.querySelector('header button').click()");
  assert.equal(await evaluate("document.querySelector('dialog').open"), true);
  assert.ok(await contextMenuBlocked('dialog select'));
  await evaluate("(()=>{const s=document.querySelector('dialog select');s.value='tw';s.dispatchEvent(new Event('change',{bubbles:true}));})()");
  assert.equal(await evaluate('document.title'), '批次壓縮轉換工具');
  await evaluate("(()=>{const s=document.querySelector('dialog select');s.value='en';s.dispatchEvent(new Event('change',{bubbles:true}));})()");
  assert.equal(await evaluate('document.title'), 'Batch Media Tool');
  await evaluate("(()=>{const s=document.querySelector('dialog select');s.value='zh';s.dispatchEvent(new Event('change',{bubbles:true}));document.querySelector('dialog button').click();})()");
  assert.equal(await evaluate("document.querySelector('.start').title"), '请先添加文件');
  assert.equal(await invoke('output_folder', {path: output, reveal: false}), true);
  assert.equal(await invoke('output_folder', {path: join(output, 'missing'), reveal: false}), false);
  const report = await invoke('scan', {paths:[source],existing:[]});
  assert.equal(report.items.length, 2);
  const photo = report.items.find(item => item.kind === 'image');
  const video = report.items.find(item => item.kind === 'video');
  assert.match(photo.relative, /子目录/);
  assert.equal((await invoke('scan', { paths:[source], existing:[photo.path, video.path] })).items.length, 0);
  const sameWithOtherCase = photo.path.replace(/\.png$/, '.PNG');
  assert.equal((await invoke('scan', { paths:[sameWithOtherCase], existing:[photo.path] })).items.length, 0);
  // Exercise the same handler that receives native drag-and-drop events.
  const drop = paths => invoke('plugin:event|emit', {event:'tauri://drag-drop', payload:{paths,position:{x:0,y:0}}});
  const selects = () => evaluate("Array.from(document.querySelectorAll('.formats select'), node => node.disabled)");
  await drop([photo.path]);
  for (let i = 0; i < 40 && (await selects())[0]; i++) await new Promise(done => setTimeout(done, 50));
  assert.deepEqual(await selects(), [false, true]);
  const singleWidth = await evaluate("document.querySelector('.thumb').clientWidth");
  await drop([source]);
  for (let i = 0; i < 40 && (await selects())[1]; i++) await new Promise(done => setTimeout(done, 50));
  assert.deepEqual(await selects(), [false, false]);
  assert.equal(await evaluate("document.querySelector('.primary').disabled"), true);
  const widths = () => evaluate("Array.from(document.querySelectorAll('.thumb'), thumb => thumb.querySelector('img')?.naturalWidth || 0)");
  for (let i = 0; i < 120 && !(await widths()).every(Boolean); i++) {
    await new Promise(done => setTimeout(done, 50));
  }
  assert.deepEqual(await widths(), [32, 640]);
  assert.ok(singleWidth > await evaluate("document.querySelector('.thumb').clientWidth"));
  const imported = await request('Page.captureScreenshot', { format: 'png' });
  await writeFile(join(root, 'queue.png'), Buffer.from(imported.data, 'base64'));

  await request('Emulation.setDeviceMetricsOverride', { width: 640, height: 550, deviceScaleFactor: 1, mobile: false });
  assert.ok(await evaluate('document.documentElement.scrollWidth <= innerWidth'));
  const compact = await request('Page.captureScreenshot', { format: 'png' });
  await writeFile(join(root, 'compact.png'), Buffer.from(compact.data, 'base64'));
  await request('Emulation.clearDeviceMetricsOverride');

  const corruptVideo = join(root, '无画面.avi');
  await writeFile(corruptVideo, Buffer.alloc(0));
  await assert.rejects(invoke('video_preview', { path: corruptVideo }), /outside the imported files/);
  await drop([corruptVideo]);
  const fallback = () => evaluate("document.querySelector('.thumb [title=\"预览不可用\"]') !== null");
  for (let i = 0; i < 120 && !(await fallback()); i++) await new Promise(done => setTimeout(done, 50));
  assert.ok(await fallback());
  await evaluate("document.querySelector('.list li:last-child .remove').click()");
  assert.equal((await widths()).length, 2);
  await evaluate("document.querySelector('.list li:first-child .remove').click()");
  assert.deepEqual(await widths(), [640]);
  const single = await request('Page.captureScreenshot', { format: 'png' });
  await writeFile(join(root, 'single.png'), Buffer.from(single.data, 'base64'));

  function render(item, target, level) {
    return invoke('export', {job:{path:item.path,relative:item.relative,output,target,level}});
  }
  await invoke('begin');
  const empty = join(root, 'empty.png');
  await writeFile(empty, Buffer.alloc(0));
  await assert.rejects(render({ path: empty, relative: 'empty.png' }, '', 1), /empty/);
  const kept = await render(photo, '', 3);
  assert.equal(kept.kept, true);
  assert.deepEqual(await readFile(kept.path), await readFile(photo.path));
  const duplicate = await render(photo, '', 1);
  assert.notEqual(duplicate.path, kept.path);
  for (const format of ['jpg','webp','bmp','ico']) {
    const converted = await render(photo, format, 1);
    assert.ok(converted.path.endsWith('.' + format) && converted.size > 0);
  }
  const compressed = await render(video, '', 1);
  assert.ok(compressed.size < video.size);
  for (const format of ['mov','mkv','webm','avi']) {
    const converted = await render(video, format, 1);
    assert.ok(converted.path.endsWith('.' + format) && converted.size > 0);
    await invoke('scan', { paths: [converted.path], existing: [] });
    assert.ok(await evaluate(`window.__TAURI_INTERNALS__.invoke('video_preview', ${JSON.stringify({path: converted.path})})
      .then(data => new Uint8Array(data)[0] === 255 && new Uint8Array(data)[1] === 216)`));
  }
  await assert.rejects(render(video, 'jpg', 1));
  await invoke('cancel');
  await assert.rejects(render(photo, 'jpg', 1));
  await invoke('begin');
  await request('Emulation.setDeviceMetricsOverride', { width: 1080, height: 720, deviceScaleFactor: 1, mobile: false });
  await evaluate("document.querySelector('header button').click()");
  await evaluate("(()=>{const s=document.querySelectorAll('dialog select')[1];s.value='dark';s.dispatchEvent(new Event('change',{bubbles:true}));})()");
  assert.equal(await evaluate('getComputedStyle(document.documentElement).colorScheme'), 'dark');
  await evaluate("document.querySelector('dialog button').click()");
  await evaluate("document.querySelector('li').focus(); document.activeElement.dispatchEvent(new KeyboardEvent('keydown',{key:'Delete',bubbles:true}))");
  assert.equal(await evaluate("document.querySelectorAll('li').length"), 0);
  await evaluate(`localStorage.setItem('output', ${JSON.stringify(output)});localStorage.setItem('image','jpg')`);
  await request('Page.reload');
  async function waitFor(expression) {
    for (let n=0; n<100; n++) {
      await new Promise(done => setTimeout(done, 60));
      if (await evaluate(expression)) return;
    }
    throw Error(expression + ' timed out');
  }
  await waitFor(`document.querySelector('#destination-path')?.textContent === ${JSON.stringify(output)}`);
  assert.equal(await evaluate('getComputedStyle(document.documentElement).colorScheme'), 'dark');
  await drop([photo.path]);
  await waitFor("document.querySelector('.start button')?.disabled === false");
  await evaluate("document.querySelector('.start button').click()");
  await waitFor("document.querySelector('.comparison .after img')?.naturalWidth === 32");
  assert.match(await evaluate("document.querySelector('.results').innerText"), /成功 1 · 失败 0/);
  await evaluate("document.querySelector('.comparison input').focus()");
  await request('Input.dispatchKeyEvent', {type:'keyDown', key:'ArrowRight', windowsVirtualKeyCode:39});
  assert.equal(await evaluate("document.querySelector('.comparison input').value"), '51');
  assert.ok(await evaluate("document.querySelector('aside').scrollHeight <= document.querySelector('aside').clientHeight"));
  assert.ok(await evaluate("Array.from(document.querySelectorAll('.levels label')).every(node => node.scrollWidth <= node.clientWidth)"));
  await writeFile(join(root, 'comparison.png'), Buffer.from((await request('Page.captureScreenshot', {format:'png'})).data, 'base64'));
  console.log(JSON.stringify({scan:report.items.length, videoBefore:video.size,videoAfter:compressed.size, screenshots:join(root,'desktop.png')}));
} finally {
  socket.close();
}
