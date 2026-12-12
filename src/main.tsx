import { useEffect, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { convertFileSrc, invoke, isTauri } from '@tauri-apps/api/core';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { open } from '@tauri-apps/plugin-dialog';
import appIcon from './app-icon.svg?no-inline';
import './style.css';

const strings = {
  zh: {
    title: '批量压缩转换工具',
    settings: '设置',
    drop: '拖入文件或文件夹',
    addFiles: '添加文件',
    addFolder: '添加文件夹',
    files: '文件',
    clear: '清空',
    outputSettings: '输出设置',
    compression: '压缩程度',
    none: '不压缩',
    light: '轻微压缩',
    medium: '适中压缩',
    strong: '大幅压缩',
    imageFormat: '图片格式',
    videoFormat: '视频格式',
    keepFormat: '保留原格式',
    saveTo: '保存到',
    chooseFolder: '选择文件夹',
    start: '开始处理',
    cancel: '取消',
    complete: '处理完成',
    kept: '保留原件',
    failed: '失败',
    limit: '最多导入 500 个文件',
    noFiles: '没有找到新的受支持文件',
    language: '语言',
    source: '源代码',
    author: '关于作者',
    notConfigured: '信息待补充',
    processing: '处理中',
    remove: '移除',
    previewUnavailable: '预览不可用',
    formatLimits: '格式限制',
    limitsText: '更改格式可能需要重新编码。JPEG 不保留透明度，ICO 可能缩小图片。部分视频音轨或字幕不兼容时会报错。',
    close: '关闭',
    cancelling: '取消中',
    cancelled: '已取消',
    videoAlpha: '视频重新编码可能丢失透明度。',
    skipped: '跳过了不支持或无法读取的项目',
    theme: '外观', themes: ['浅色','深色','跟随系统'], shortcuts: '快捷键', paste: '粘贴文件或文件夹', removeSelected: '移除选中项',
    tips: ['优先保留原始质量','画质优先','平衡画质与体积','体积优先，画质可能明显下降'],
    safe: '本地处理，原文件不会被覆盖', needFiles: '请先添加文件', needPath: '请先选择保存位置', invalid: '保存位置不可用，请重新选择',
    keptHint: '无需重新编码或压缩收益有限，已原样复制', saved: '节省', grew: '增加', same: '大小不变', reveal: '打开输出文件夹',
    before: '原图', after: '导出图', compare: '拖动对比', success: '成功', scanning: '正在导入',
  },
  tw: {
    title: '批次壓縮轉換工具',
    settings: '設定',
    drop: '拖入檔案或資料夾',
    addFiles: '新增檔案',
    addFolder: '新增資料夾',
    files: '檔案',
    clear: '清空',
    outputSettings: '輸出設定',
    compression: '壓縮程度',
    none: '不壓縮',
    light: '輕微壓縮',
    medium: '適中壓縮',
    strong: '大幅壓縮',
    imageFormat: '圖片格式',
    videoFormat: '影片格式',
    keepFormat: '保留原格式',
    saveTo: '儲存至',
    chooseFolder: '選擇資料夾',
    start: '開始處理',
    cancel: '取消',
    complete: '處理完成',
    kept: '保留原件',
    failed: '失敗',
    limit: '最多匯入 500 個檔案',
    noFiles: '找不到新的支援檔案',
    language: '語言',
    source: '原始碼',
    author: '關於作者',
    notConfigured: '資訊待補充',
    processing: '處理中',
    remove: '移除',
    previewUnavailable: '無法預覽',
    formatLimits: '格式限制',
    limitsText: '變更格式可能需要重新編碼。JPEG 不保留透明度，ICO 可能縮小圖片。部分影片音軌或字幕不相容時會報錯。',
    close: '關閉',
    cancelling: '取消中',
    cancelled: '已取消',
    videoAlpha: '影片重新編碼可能失去透明度。',
    skipped: '已略過不支援或無法讀取的項目',
    theme: '外觀', themes: ['淺色','深色','跟隨系統'], shortcuts: '快速鍵', paste: '貼上檔案或資料夾', removeSelected: '移除選取項目',
    tips: ['優先保留原始品質','畫質優先','平衡畫質與大小','體積優先，畫質可能明顯下降'],
    safe: '本機處理，不會覆蓋原始檔案', needFiles: '請先新增檔案', needPath: '請先選擇儲存位置', invalid: '儲存位置無法使用，請重新選擇',
    keptHint: '無需重新編碼或壓縮效果有限，已原樣複製', saved: '節省', grew: '增加', same: '大小不變', reveal: '開啟輸出資料夾',
    before: '原圖', after: '匯出圖', compare: '拖曳比較', success: '成功', scanning: '正在匯入',
  },
  en: {
    title: 'Batch Media Tool',
    settings: 'Settings',
    drop: 'Drop files or a folder',
    addFiles: 'Add files',
    addFolder: 'Add folder',
    files: 'Files',
    clear: 'Clear',
    outputSettings: 'Output settings',
    compression: 'Compression',
    none: 'None',
    light: 'Light',
    medium: 'Medium',
    strong: 'Strong',
    imageFormat: 'Image format',
    videoFormat: 'Video format',
    keepFormat: 'Keep original',
    saveTo: 'Save to',
    chooseFolder: 'Choose folder',
    start: 'Start batch',
    cancel: 'Cancel',
    complete: 'Complete',
    kept: 'Original kept',
    failed: 'Failed',
    limit: 'Up to 500 files can be imported',
    noFiles: 'No new supported files found',
    language: 'Language',
    source: 'Source code',
    author: 'About the author',
    notConfigured: 'Not configured',
    processing: 'Processing',
    remove: 'Remove',
    previewUnavailable: 'Preview unavailable',
    formatLimits: 'Format limits',
    limitsText: 'Changing formats may require re-encoding. JPEG drops transparency and ICO may resize images. Incompatible video audio tracks or subtitles may cause an error.',
    close: 'Close',
    cancelling: 'Cancelling',
    cancelled: 'Cancelled',
    videoAlpha: 'Re-encoding video may remove transparency.',
    skipped: 'Unsupported or unreadable items skipped',
    theme: 'Appearance', themes: ['Light','Dark','System'], shortcuts: 'Shortcuts', paste: 'Paste files or folders', removeSelected: 'Remove selection',
    tips: ['Prioritize original quality','Favor quality','Balance quality and size','Smallest size, possible visible quality loss'],
    safe: 'Processed locally. Originals stay untouched.', needFiles: 'Add files first', needPath: 'Select a destination first', invalid: 'Destination unavailable. Choose another folder.',
    keptHint: 'Copied unchanged. Encoding was unnecessary or saved too little space.', saved: 'Saved', grew: 'Increased by', same: 'Size unchanged', reveal: 'Open output folder',
    before: 'Original', after: 'Export', compare: 'Slide to compare', success: 'Succeeded', scanning: 'Importing',
  },
} as const;
type Language = keyof typeof strings;
type Item = { path: string; relative: string; format: string; size: number; kind: 'image'|'video' };
type Outcome = { path: string; size: number; kept: boolean } | { error: string };
const formats = { image: ['jpg','png','webp','bmp','ico'], video: ['mp4','mov','mkv','webm','avi'] };
const icons = {
  settings:'M4 7h16M4 17h16M8 4v6m8 4v6',
  upload:'M12 15V3m-5 5 5-5 5 5M4 14v5a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-5',
  folder:'M3 7V5h6l2 2h10v12H3z',
  file:'M6 3h8l4 4v14H6zm8 0v5h4',
  image:'M4 4h16v16H4zM4 16l5-5 4 4 2-2 5 5M15.5 8.5h.01',
  play:'M9 5v14l11-7z',
  close:'m6 6 12 12M18 6 6 18',
  arrow:'M5 12h14m-6-6 6 6-6 6',
};
function Icon({ name, size = 20 }: { name: keyof typeof icons; size?: number }) {
  return <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={icons[name]}/></svg>;
}
function bytes(n: number) {
  return n >= 1048576 ? (n / 1048576).toFixed(1) + ' MB' : n >= 1024 ? (n / 1024).toFixed(n < 10240 ? 1 : 0) + ' KB' : n + ' B';
}

let pendingPreview = Promise.resolve();

function FilePreview({ item, unavailable }: { item: Item; unavailable: string }) {
  const target = useRef<HTMLDivElement>(null);
  const [frame, setFrame] = useState('');
  const [failed, setFailed] = useState(false);
  const video = item.kind === 'video';
  const src = video ? frame : convertFileSrc(item.path);

  useEffect(() => {
    if (!video || !target.current) return;
    let disposed = false;
    let url = '';
    const observer = new IntersectionObserver(entries => {
      if (!entries.some(entry => entry.isIntersecting)) return;
      observer.disconnect();
      pendingPreview = pendingPreview.then(async () => {
        if (disposed) return;
        try {
          const data = await invoke<ArrayBuffer>('video_preview', { path: item.path });
          if (disposed) return;
          url = URL.createObjectURL(new Blob([data], { type: 'image/jpeg' }));
          setFrame(url);
        } catch {
          if (!disposed) setFailed(true);
        }
      });
    });
    observer.observe(target.current);
    return () => {
      disposed = true;
      observer.disconnect();
      if (url) URL.revokeObjectURL(url);
    };
  }, [item.path, video]);

  return <div ref={target} className="thumb" data-kind={item.kind}>
    {src && !failed ? <img src={src} alt="" loading="lazy" decoding="async" onError={() => setFailed(true)}/> :
      <span className="thumb-placeholder" title={failed ? unavailable : undefined}>
        {failed ? <span className="sr-only">{unavailable}</span> : null}
        <Icon name={video ? 'play' : 'image'} size={25}/>
      </span>}
    <span className="file-type">{video && <Icon name="play" size={10}/>} {item.format.toUpperCase()}</span>
  </div>;
}

const themes = ['light','dark','system'];
function preference(key: string, choices: string[], fallback = '') {
  const value = localStorage.getItem(key);
  return value && choices.includes(value) ? value : fallback;
}

function Comparison({item, path, t}: {item: Item; path: string; t: typeof strings[Language]}) {
  const [split, setSplit] = useState(50);
  const [failed, setFailed] = useState(false);
  if (failed) return <FilePreview item={item} unavailable={t.previewUnavailable}/>;
  return <div className="thumb comparison">
    <img src={convertFileSrc(item.path)} alt={t.before} onError={() => setFailed(true)}/>
    <div className="after" style={{ clipPath: 'inset(0 0 0 ' + split + '%)' }}>
      <img src={convertFileSrc(path)} alt={t.after} onError={() => setFailed(true)}/>
    </div>
    <span className="file-type">{t.before}</span><span className="file-type right">{t.after}</span>
    <span className="divider" style={{ left: split + '%' }}/>
    <input type="range" aria-label={t.compare} title={t.compare} value={split} onChange={e => setSplit(e.target.valueAsNumber)}/>
  </div>;
}

function App() {
  const [language, setLanguage] = useState<Language>(() => {
    const saved = localStorage.getItem('language');
    return saved === 'en' || saved === 'tw' ? saved : 'zh';
  });
  const t = strings[language];
  const [items, setItems] = useState<Item[]>([]);
  const [results, setResults] = useState<Record<string, Outcome>>({});
  const [theme, setTheme] = useState(() => preference('theme', themes, 'light'));
  const [level, setLevel] = useState(() => Number(preference('level', ['0','1','2','3'], '1')));
  const [image, setImage] = useState(() => preference('image', formats.image));
  const [video, setVideo] = useState(() => preference('video', formats.video));
  const [lastFolder, setLastFolder] = useState('');
  const [showSafety, setShowSafety] = useState(() => !localStorage.getItem('started'));
  const [output, setOutput] = useState('');
  const [busy, setBusy] = useState(false);
  const [importing, setImporting] = useState(false);
  const [drag, setDrag] = useState(false);
  const [settings, setSettings] = useState(false);
  const [notice, setNotice] = useState('');
  const locked = useRef(false);
  const stop = useRef(false);
  const queue = useRef<Item[]>([]);
  const options = useRef<HTMLDialogElement>(null);
  const active = Object.keys(results).length;
  const count = { image: items.filter(i => i.kind === 'image').length, video: items.filter(i => i.kind === 'video').length };
  const warnVideo = count.video > 0 && (video !== '' || level > 0);
  const batchStatus = notice || (busy ? `${t.processing} ${active} / ${items.length}` : active === items.length && active > 0 ? t.complete : '');

  useEffect(() => {
    localStorage.setItem('language', language);
    document.documentElement.lang = { zh: 'zh-CN', tw: 'zh-TW', en: 'en' }[language];
    document.title = t.title;
  }, [language, t]);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    for (const [key, value] of Object.entries({theme, image, video, level})) localStorage.setItem(key, String(value));
  }, [theme, image, video, level]);

  useEffect(() => {
    const path = localStorage.getItem('output');
    if (path && isTauri()) void invoke<boolean>('output_folder', {path, reveal: false})
      .then(ok => { if (ok) setOutput(current => current || path); })
      .catch(() => {});
  }, []);

  function replace(next: Item[]) {
    setNotice('');
    queue.current = next;
    setItems(next);
    setResults({});
  }

  async function add(paths: string[]) {
    if (locked.current || !paths.length) return;
    locked.current = true;
    setImporting(true);
    try {
      const data = await invoke<{items: Item[]; limited: boolean; skipped: number}>('scan', {
        paths, existing: queue.current.map(item => item.path),
      });
      if (data.items.length) replace([...queue.current, ...data.items]);
      setNotice(data.limited ? t.limit : !data.items.length ? t.noFiles : data.skipped ? t.skipped : '');
    } catch (error) { setNotice(String(error)); }
    finally { locked.current = false; setImporting(false); }
  }

  useEffect(() => {
    if (!isTauri()) return;
    const listener = getCurrentWebview().onDragDropEvent(event => {
      setDrag(event.payload.type === 'over' || event.payload.type === 'enter');
      if (event.payload.type === 'drop') void add(event.payload.paths);
    });
    return () => { void listener.then(unlisten => unlisten()); };
  }, [t]);

  async function pick(directory: boolean, destination = false) {
    try {
      const paths = await open({
        directory, multiple: !directory,
        filters: directory ? undefined : [{ name: 'Media', extensions: [...formats.image, 'jpeg', ...formats.video] }],
      });
      if (typeof paths === 'string' && destination) {
        setOutput(paths);
        localStorage.setItem('output', paths);
        setNotice('');
      }
      else if (paths) await add(Array.isArray(paths) ? paths : [paths]);
    } catch (error) { setNotice(String(error)); }
  }

  async function run() {
    if (locked.current || !output || !items.length) return;
    locked.current = true;
    setBusy(true);
    stop.current = false;
    setResults({});
    setNotice('');
    try {
      if (!await invoke<boolean>('output_folder', {path: output, reveal: false})) {
        setOutput('');
        localStorage.removeItem('output');
        setNotice(t.invalid);
        return;
      }
      setLastFolder(output);
      setShowSafety(false);
      localStorage.setItem('started', '1');
      await invoke('begin');
      if (stop.current) await invoke('cancel');
      const pending = [...items];
      while (pending.length && !stop.current) {
        const load = await invoke<number>('cpu_load');
        const jobs = [pending.shift()!];
        if (jobs[0].kind === 'image' && pending[0]?.kind === 'image' && load < 60 && navigator.hardwareConcurrency >= 4) {
          jobs.push(pending.shift()!);
        }
        await Promise.all(jobs.map(async item => {
          if (stop.current) return;
          try {
            const outcome = await invoke<Outcome>('export', { job: {
              path: item.path, relative: item.relative, output, level, target: item.kind === 'image' ? image : video,
            } });
            setResults(value => ({...value, [item.path]: outcome}));
          } catch (error) {
            if (String(error) !== 'cancelled') setResults(value => ({...value, [item.path]: {error: String(error)}}));
          }
        }));
      }
    } catch (error) { setNotice(String(error)); }
    finally {
      if (stop.current) setNotice(t.cancelled);
      locked.current = false;
      setBusy(false);
    }
  }

  useEffect(() => {
    if (settings && !options.current?.open) options.current?.showModal();
    if (!settings && options.current?.open) options.current.close();
  }, [settings]);

  function remove(path: string) {
    if (locked.current) return;
    queue.current = queue.current.filter(entry => entry.path !== path);
    setItems(queue.current);
    if (!queue.current.length) setNotice('');
    setResults(value => Object.fromEntries(Object.entries(value).filter(([key]) => key !== path)));
  }

  useEffect(() => {
    function shortcut(event: KeyboardEvent) {
      if (settings || event.altKey || event.metaKey || event.repeat || locked.current) return;
      if (event.ctrlKey && event.code === 'KeyV' && !event.shiftKey) {
        event.preventDefault();
        void invoke<string[]>('clipboard_paths').then(paths => {
          if (paths.length) void add(paths);
          else setNotice(t.noFiles);
        }).catch(error => setNotice(String(error)));
      } else if (event.ctrlKey && event.code === 'KeyO') {
        event.preventDefault();
        void pick(event.shiftKey);
      } else if (event.key === 'Delete' && event.target instanceof HTMLLIElement) {
        const path = event.target.dataset.path;
        if (path) remove(path);
      }
    }
    window.addEventListener('keydown', shortcut);
    return () => window.removeEventListener('keydown', shortcut);
  }, [settings, t]);

  const hint = importing ? t.scanning : !items.length ? t.needFiles : !output ? t.needPath : '';
  let before = 0, after = 0, passed = 0;
  for (const item of items) {
    const result = results[item.path];
    if (result && !('error' in result)) {
      passed++;
      before += item.size;
      after += result.size;
    }
  }
  const delta = before - after;
  async function reveal() {
    try {
      if (!await invoke('output_folder', {path: lastFolder, reveal: true})) setNotice(t.invalid);
    } catch (error) { setNotice(String(error)); }
  }

  return <div className="shell">
    <main>
      <section className={'files' + (drag ? ' dragging' : '')} aria-label={t.files} aria-busy={importing}>
        <header><img className="mark" src={appIcon} alt={t.title} width={36} height={36}/>
          <button className="icon" aria-label={t.settings} title={t.settings} onClick={() => setSettings(true)}><Icon name="settings"/></button></header>
        {items.length === 0 ? <div className="drop">
          <img className="drop-icon" src={appIcon} alt="" width={82} height={82}/>
          <h2>{t.drop}</h2><p>JPG · PNG · WebP · BMP · ICO<br/>MP4 · MOV · MKV · WebM · AVI</p>
          <div className="buttons"><button className="primary" disabled={busy || importing} onClick={() => void pick(false)}><Icon name="file" size={16}/>{t.addFiles}</button>
          <button className="quiet" disabled={busy || importing} onClick={() => void pick(true)}><Icon name="folder" size={16}/>{t.addFolder}</button></div>
        </div> : <>
          <div className="section-head"><h2>{t.files} <span>{items.length} / 500</span></h2>
            <div className="buttons toolbar">
              <button disabled={busy || importing} onClick={() => void pick(false)}><Icon name="file" size={16}/>{t.addFiles}</button>
              <button disabled={busy || importing} onClick={() => void pick(true)}><Icon name="folder" size={16}/>{t.addFolder}</button>
              <button className="quiet" disabled={busy || importing} onClick={() => replace([])}>{t.clear}</button>
            </div>
          </div>
          <ul className="list">{items.map(item => {
            const result = results[item.path];
            return <li key={item.path} tabIndex={0} data-path={item.path} onClick={e => {
              if (!(e.target as HTMLElement).closest('button,input,summary')) e.currentTarget.focus();
            }}>
              {items.length === 1 && item.kind === 'image' && result && !('error' in result) && !result.kept
                ? <Comparison item={item} path={result.path} t={t}/>
                : <FilePreview item={item} unavailable={t.previewUnavailable}/>}
              <div className="file-name" title={item.relative}>{item.relative}</div>
              <div className={'status' + (result && 'error' in result ? ' fail' : '')}>
                <span>{bytes(item.size)}</span>
                {result && ('error' in result ? <details><summary>{t.failed}</summary><small>{result.error}</small></details>
                  : <small title={result.kept ? t.keptHint + '\n' + result.path : result.path}>{result.kept ? t.kept : '→ ' + bytes(result.size)}</small>)}
              </div>
              {!busy && <button disabled={importing} className="icon remove" title={t.remove} aria-label={t.remove + ' ' + item.relative} onClick={() => remove(item.path)}><Icon name="close" size={16}/></button>}
            </li>;
          })}</ul>
          {drag && <div className="drop drop-overlay"><Icon name="upload" size={30}/><h2>{t.drop}</h2></div>}
        </>}
      </section>
      <aside>
        <h2>{t.outputSettings}</h2>
        <fieldset disabled={busy}><legend>{t.compression}</legend>
          <div className="levels">{[0,1,2,3].map(n => <label key={n} title={t.tips[n]}><input aria-description={t.tips[n]} type="radio" name="level" checked={n === level} onChange={() => setLevel(n)}/>{[t.none, t.light, t.medium, t.strong][n]}</label>)}</div>
        </fieldset>
        <div className="formats">{(['image','video'] as const).map(kind =>
          <label key={kind}>{kind === 'image' ? t.imageFormat : t.videoFormat}<select disabled={busy || !count[kind]} value={kind === 'image' ? image : video}
            onChange={event => (kind === 'image' ? setImage : setVideo)(event.target.value)}>
            <option value="">{t.keepFormat}</option>{formats[kind].map(value => <option key={value} value={value}>{value.toUpperCase()}</option>)}
          </select></label>
        )}</div>
        {(warnVideo || (count.image > 0 && image)) && <div className="limits">
          {warnVideo && <p>{t.videoAlpha}</p>}
          <details><summary>{t.formatLimits}</summary><p>{t.limitsText}</p></details>
        </div>}
        <div className="destination">
          <div className="batch-status" role="status">{batchStatus}</div>
          {!busy && active > 0 && <div className="results">
            <span>{t.success} {passed} · {t.failed} {active - passed}</span>
            {passed > 0 && <>
              <span>{bytes(before)} → {bytes(after)}</span>
              <strong>{delta === 0 ? t.same : (delta > 0 ? t.saved : t.grew) + ' ' + bytes(Math.abs(delta))}
                {delta !== 0 && before > 0 && ' (' + (100 * Math.abs(delta) / before).toFixed(1) + '%)'}</strong>
              <button className="quiet" title={lastFolder} onClick={() => void reveal()}><Icon name="folder" size={16}/>{t.reveal}</button>
            </>}
          </div>}
          {showSafety && !busy && !notice && <small>{t.safe}</small>}
          {busy && <progress aria-label={t.processing} max={items.length} value={active}/>}
          <span id="destination-label">{t.saveTo}</span><button disabled={busy} className="path" aria-labelledby="destination-label destination-path" title={output || t.chooseFolder} onClick={() => void pick(true, true)}>
            <Icon name="folder" size={17}/><span id="destination-path">{output || t.chooseFolder}</span></button>
          {busy ? <button className="primary" onClick={() => { stop.current = true; setNotice(t.cancelling); void invoke('cancel'); }}>{t.cancel}</button>
          : <div className="start" title={hint}><button className="primary" aria-description={hint} disabled={!!hint} onClick={() => void run()}>{t.start}<Icon name="arrow" size={18}/></button></div>}
        </div>
      </aside>
    </main>
    <dialog ref={options} onClose={() => setSettings(false)}><div className="dialog-head"><h2>{t.settings}</h2><button className="icon" aria-label={t.close} onClick={() => setSettings(false)}><Icon name="close"/></button></div>
      <label>{t.language}<select value={language} onChange={event => setLanguage(event.target.value as Language)}>
        <option value="zh">简体中文</option><option value="tw">繁體中文</option><option value="en">English</option>
      </select></label>
      <label>{t.theme}<select value={theme} onChange={event => setTheme(event.target.value)}>
        {themes.map((value, i) => <option key={value} value={value}>{t.themes[i]}</option>)}
      </select></label>
      <dl className="shortcuts" aria-label={t.shortcuts}>
        <div><dt>{t.addFiles}</dt><dd>Ctrl + O</dd></div>
        <div><dt>{t.addFolder}</dt><dd>Ctrl + Shift + O</dd></div>
        <div><dt>{t.paste}</dt><dd>Ctrl + V</dd></div>
        <div><dt>{t.removeSelected}</dt><dd>Delete</dd></div>
      </dl>
      <dl><div><dt>GitHub · {t.source}</dt><dd>{t.notConfigured}</dd></div><div><dt>{t.author}</dt><dd>{t.notConfigured}</dd></div></dl>
    </dialog>
  </div>;
}
document.addEventListener('contextmenu', event => event.preventDefault());
createRoot(document.getElementById('root')!).render(<App/>);
