import { uiMessage } from './display_locale.js';

// 결과만 전체 화면. 결과 칸을 옮기거나 다시 그리지 않고 그 자리에서 화면에 채운다.
// 보기 모드, 원문, 실행은 건드리지 않으므로 나오면 들어가기 전 그대로다.
// 전체 화면을 막는 브라우저(iPhone Safari 등)에서는 브라우저 창을 채우는 것으로 대신한다.
const STYLE = `
[data-testid="bogae-panel"][data-full-view="on"] { position:fixed !important; inset:0; z-index:2000; display:flex !important; flex-direction:column; gap:8px;
  box-sizing:border-box; width:auto !important; height:auto !important; max-width:none !important; max-height:none !important; min-height:0 !important;
  margin:0 !important; padding:12px 16px 0 !important; border:0 !important; border-radius:0 !important; overflow:auto !important; overscroll-behavior:contain; background:var(--panel, #fff); }
[data-testid="bogae-panel"][data-full-view="on"]:fullscreen { width:100% !important; height:100% !important; }
[data-testid="bogae-panel"][data-full-view="on"] > .panel-header,
[data-testid="bogae-panel"][data-full-view="on"] [data-testid="bogae-meta"],
[data-testid="bogae-panel"][data-full-view="on"] [data-testid="view-role-summary"],
[data-testid="bogae-panel"][data-full-view="on"] [data-testid="layout-policy"] { display:none !important; }
[data-testid="bogae-panel"][data-full-view="on"]:is([data-full-view-kind="picture"], [data-full-view-kind="text"]) > :not([data-testid="bogae-stage"], [data-testid="logical-manipulation-controls"], [data-testid="control-grid"], [data-testid="setup-controls"], [data-full-view-text], [data-full-view-bar]),
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="picture"] .bogae-stage > :not(.canvas-wrap),
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="picture"] .cleanup-stage-controls,
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="text"] > [data-testid="bogae-stage"] { display:none !important; }
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="picture"] { overflow:hidden !important; }
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="picture"] > .bogae-stage { flex:1 1 0 !important; align-self:stretch; box-sizing:border-box; width:100% !important; min-height:0 !important; height:auto !important; display:grid !important; grid-template:minmax(0, 1fr) / minmax(0, 1fr) !important; place-items:center; container-type:size; }
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="picture"] .bogae-stage > .canvas-wrap { grid-area:1 / 1 !important; margin:0 !important; min-width:0 !important; max-width:none !important; min-height:0 !important; width:min(100cqw, calc(100cqh * var(--primary-aspect, 1.3333333333333333))) !important; }
[data-testid="bogae-panel"][data-full-view="on"] > [data-testid="setup-controls"] { flex:0 0 auto; max-height:40dvh; overflow:auto; margin:0; }
[data-testid="bogae-panel"][data-full-view="on"] :is([data-testid="setup-apply"], [data-testid="inquiry-run"], [data-testid="setup-status"]) { display:none !important; }
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="lesson"] > :not([data-testid="temporary-editor-run"], [data-testid="setup-controls"], [data-full-view-bar]),
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="lesson"] > [data-testid="temporary-editor-run"] > :is(summary, .authored-view-toolbar, [data-temp="observation"], [data-testid="temporary-developer-view"]),
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="lesson"][data-full-view-picture] > [data-testid="temporary-editor-run"] > :not(.bogae-stage, [data-temp="madi-bar"], [data-capped]) { display:none !important; }
[data-testid="bogae-panel"][data-full-view="on"] [data-capped] { margin:0 0 8px; }
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="lesson"] > [data-testid="temporary-editor-run"] { flex:0 0 auto; margin:0 !important; padding:0 !important; border:0 !important; }
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="lesson"] > [data-testid="temporary-editor-run"] [data-temp="output"] { font-size:clamp(26px, 4vmin, 44px) !important; line-height:1.5; }
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="lesson"] > [data-testid="temporary-editor-run"] .sg-scalar { font-size:clamp(44px, 9vmin, 84px) !important; }
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="lesson"] > [data-testid="temporary-editor-run"] > [data-temp="madi-bar"] { position:static !important; }
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="lesson"][data-full-view-picture] > [data-testid="temporary-editor-run"] > .bogae-stage { min-height:0 !important; height:var(--full-view-room) !important; display:grid !important; grid-template:minmax(0, 1fr) / minmax(0, 1fr) !important; place-items:center; }
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="lesson"][data-full-view-picture] > [data-testid="temporary-editor-run"] > .bogae-stage > .canvas-wrap { grid-area:1 / 1 !important; margin:0 !important; max-width:none !important; aspect-ratio:auto !important; width:min(100%, calc(var(--full-view-room) * var(--full-view-ratio))) !important; height:auto !important; }
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="lesson"][data-full-view-picture] > [data-testid="temporary-editor-run"] > .bogae-stage > .canvas-wrap > canvas { display:block !important; width:100% !important; height:auto !important; aspect-ratio:var(--full-view-ratio); }
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="lesson"][data-full-view-picture] > [data-testid="temporary-editor-run"] > .bogae-stage > :not(.canvas-wrap) { display:none !important; }
[data-full-view-text] { display:none; }
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind="text"] > [data-full-view-text] { display:block; flex:1 1 0; min-height:0; overflow:auto; margin:0; padding:12px; white-space:pre-wrap; overflow-wrap:anywhere; font:clamp(22px, 3.4vmin, 40px)/1.6 system-ui, sans-serif; color:var(--ink, #132018); }
[data-full-view-bar] { display:none; }
[data-full-view="on"] > [data-full-view-bar] { display:flex; flex:0 0 auto; align-items:center; gap:8px; position:sticky; bottom:0; z-index:5; margin:auto -16px 0; padding:8px 16px;
  padding-bottom:max(8px, env(safe-area-inset-bottom)); background:var(--panel, #fff); border-top:1px solid var(--line, #d5ddd8); }
[data-full-view-bar] strong { flex:1 1 0; min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
[data-full-view-bar] span { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; max-width:40vw; }
[data-full-view-bar] button { min-height:44px; white-space:nowrap; flex:0 0 auto; }
@media (max-width:480px) { [data-full-view-bar] strong { display:none; } [data-full-view-bar] span { flex:1 1 0; max-width:none; } }
@media (max-height:500px) and (min-width:600px) { [data-testid="bogae-panel"][data-full-view="on"]:has(> .logical-manipulation-controls > :not([hidden])) .bogae-stage { padding-left:212px; }
  [data-testid="bogae-panel"][data-full-view="on"] > .logical-manipulation-controls { position:absolute; left:12px; top:12px; width:200px; z-index:4; } }
/* 넓은 화면에서도 "곁 N" 단추를 그림 위에 겹치지 않고 그림 앞줄에 둔다(좁은 화면은 workbench.css에 같은 규칙이 있다). */
@media (min-width:721px) {
  .sg-screen [data-ui-cleanup="r1"] .bogae-stage > .canvas-wrap:has(> .cleanup-stage-controls :is([data-testid="authored-side-chip"], [data-authored-relation-toggle]):not([hidden])) { margin-top:44px; overflow:visible; }
  .sg-screen [data-ui-cleanup="r1"] .bogae-stage > .canvas-wrap > .cleanup-stage-controls:has(:is([data-testid="authored-side-chip"], [data-authored-relation-toggle]):not([hidden])) { inset:auto 0 calc(100% + 4px); }
}
/* 그림의 너비는 창 높이에 맞춰 줄어든다(workbench.css). 창이 낮으면 거의 없어지므로 가장 작은 너비를 둔다. */
@media (max-height:600px) {
  .workbench-layout[data-mode] .bogae-stage > .canvas-wrap { max-width:max(280px, calc((100dvh - 360px) * var(--primary-aspect, 1.3333333333333333))); }
  .workbench-layout[data-mode="bogae-full"] .bogae-stage > .canvas-wrap { max-width:max(280px, calc((100dvh - 240px) * var(--primary-aspect, 1.3333333333333333))); }
}
html[data-full-view-open] { overflow:hidden; }
`;

// Keep the original canvas and world in the workbench; only copy its visible pixels.
export function pictureWindow(source, openWindow = () => window.open('', '_blank', 'popup,width=800,height=560')) {
  if (!source?.width || !source.height) return null;
  const view = openWindow();
  if (!view) return null;
  view.opener = null;
  const page = view.document;
  page.title = '셈그림 · 그림';
  page.body.style.cssText = 'margin:0;display:grid;place-items:center;height:100vh;background:#fff';
  const target = page.createElement('canvas');
  target.style.cssText = 'width:100%;height:100%;object-fit:contain;min-width:0;min-height:0';
  page.body.replaceChildren(target);
  const ctx = target.getContext('2d');
  let timer = null;
  const close = () => {
    if (timer !== null) clearInterval(timer);
    timer = null;
    if (!view.closed) view.close();
  };
  const copy = () => {
    if (view.closed || !source.isConnected || source.hidden || !source.width || !source.height) return close();
    if (target.width !== source.width) target.width = source.width;
    if (target.height !== source.height) target.height = source.height;
    ctx.clearRect(0,0,target.width,target.height);
    ctx.drawImage(source,0,0);
  };
  view.addEventListener('pagehide',close,{once:true});
  timer = setInterval(copy,100);
  copy();
  return {close, view};
}

export function mountFullView({ panel, canvas, readTitle }) {
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(STYLE);
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];

  const make = (tag, testid, key) => {
    const element = document.createElement(tag);
    element.dataset.testid = testid;
    if (tag === 'button') { element.type = 'button'; element.dataset.sgButton = 'secondary'; }
    if (key) { element.dataset.displayKey = key; element.textContent = uiMessage(key); }
    return element;
  };
  const open = make('button', 'full-view-open', 'work.fullView.open');
  open.title = uiMessage('work.fullView.help');
  open.dataset.displayTitleKey = 'work.fullView.help';
  panel.querySelector('.panel-header').append(open);

  const bar = document.createElement('div'), title = document.createElement('strong');
  bar.dataset.fullViewBar = '';
  const status = make('span', 'full-view-status'), run = make('button', 'full-view-run'), stop = make('button', 'full-view-stop');
  const close = make('button', 'full-view-close', 'work.fullView.close');
  status.setAttribute('role', 'status');
  run.dataset.sgButton = 'primary';
  const setupToggle = make('button', 'full-view-setup', 'work.setup');
  const text = make('pre', 'full-view-text');
  text.dataset.fullViewText = '';
  text.tabIndex = 0;
  const picture = make('button', 'picture-window');
  picture.textContent = '그림만 새 창';
  picture.hidden = true;
  let pictureOnly = null;
  bar.append(title, status, setupToggle, run, stop, picture, close);
  panel.append(text, bar);

  // 실행·멈추기는 원래 단추를 대신 눌러 준다. 글과 막힘도 원래 단추를 그대로 따른다.
  const find = id => document.querySelector(`[data-testid="${id}"]`);
  const sources = { run: find('lifecycle-run'), stop: find('lifecycle-stop'), status: find('run-status') };
  // 수업의 결과는 이 칸으로 옮겨 온 다른 상자에 나온다. 그 상자가 보이면 그것을 채운다.
  const lesson = find('temporary-editor-run');
  const lessonCanvas = () => lesson.querySelector('.bogae-stage > .canvas-wrap > canvas');
  // 그림 밑에 붙는 "문자 출력"이 숨어 있는데 글이 있으면 글뿐인 작품이다.
  // 그림이 있으면 그림만, 글만 나온 작품이면 글을 크게, 그 밖에는 결과 칸을 그대로 보인다.
  const readKind = () => {
    const words = canvas.dataset.consoleOutput ?? '';
    delete panel.dataset.fullViewKind;
    delete panel.dataset.fullViewPicture;
    const inLesson = lesson?.parentElement === panel && lesson.open && lesson.offsetHeight > 1;
    const kind = inLesson ? 'lesson' : words.trim() && find('bogae-text-output').matches('[hidden],[data-console-over]') ? 'text' : canvas.offsetHeight > 1 ? 'picture' : 'other';
    if (text.textContent !== words) text.textContent = words;
    const drawn = inLesson && lessonCanvas()?.offsetHeight > 1;
    panel.dataset.fullViewKind = kind;
    if (drawn) { panel.dataset.fullViewPicture = ''; fitLesson(); }
    picture.hidden = !drawn && kind !== 'picture';
    if (picture.hidden) { pictureOnly?.close(); pictureOnly = null; }
  };
  // 그림 밖의 것(시간 막대, 아래 줄)이 차지하고 남는 높이를 모두 그림에 준다.
  let ratio = 0;
  const fitLesson = () => {
    panel.style.setProperty('--full-view-ratio', ratio || 1.7);
    panel.style.setProperty('--full-view-room', '100px');
    const free = bar.getBoundingClientRect().top - lesson.getBoundingClientRect().bottom - 8;
    panel.style.setProperty('--full-view-room', `${Math.max(140, Math.floor(100 + free))}px`);
  };
  // 들어가기 전의 가로세로 비를 지킨다. 좁은 화면에서 찌그러져 있던 그림이면 보통 비를 쓴다.
  const measureRatio = () => { const picture = lesson && lessonCanvas(), now = picture?.offsetWidth / picture?.offsetHeight; ratio = now >= 0.8 && now <= 4 ? now : 1.7; };
  // 채비의 손잡이는 전체 화면 동안만 이 칸으로 옮겨 쓰고, 나갈 때 제자리에 돌려놓는다.
  const setup = find('setup-controls'), setupHome = document.createComment('setup-controls');
  let setupChanged = false;
  const placeSetup = shown => {
    if (shown && !setupHome.isConnected) { setup.replaceWith(setupHome); bar.before(setup); }
    else if (!shown && setupHome.isConnected) setupHome.replaceWith(setup);
    setupToggle.setAttribute('aria-expanded', String(setupHome.isConnected));
  };
  setup.addEventListener('input', () => { setupChanged = true; });
  setupToggle.addEventListener('click', () => placeSetup(!setupHome.isConnected));
  picture.addEventListener('click', () => {
    if (picture.hidden) return;
    pictureOnly?.close();
    pictureOnly = pictureWindow(panel.dataset.fullViewKind === 'lesson' ? lessonCanvas() : canvas);
    if (!pictureOnly) status.textContent = '그림창을 열 수 없습니다.';
  });
  const copy = () => {
    for (const [shown, source] of [[run, sources.run], [stop, sources.stop]]) {
      shown.textContent = source.textContent.trim();
      shown.disabled = source.disabled;
      shown.hidden = source.hidden || getComputedStyle(source).display === 'none';
    }
    setupToggle.hidden = setup.hidden;
    if (setup.hidden) placeSetup(false);
    readKind();
    status.textContent = sources.status.textContent.trim();
    title.textContent = readTitle();
    // 실행을 준비하는 동안 그림이 잠깐 숨으면 초점을 잃는다. 글쇠가 다시 작품으로 가게 한다.
    if (document.activeElement === document.body) canvas.focus({ preventScroll: true });
  };
  let waiting = 0;
  const later = () => { waiting ||= requestAnimationFrame(() => { waiting = 0; if (on()) copy(); }); };
  const watcher = new MutationObserver(later);
  addEventListener('resize', () => { if (on()) later(); });
  // 마우스로 누를 때 초점을 단추로 옮기지 않는다. 입력을 받는 작품은 초점이 그림을 떠나면 멈춘다.
  for (const button of [open, setupToggle, run, stop, close]) button.addEventListener('mousedown', event => event.preventDefault());
  run.addEventListener('click', () => {
    if (setupChanged && !setup.hidden) find('setup-apply').click();
    setupChanged = false;
    sources.run.click(); canvas.focus({ preventScroll: true }); });
  stop.addEventListener('click', () => { sources.stop.click(); canvas.focus({ preventScroll: true }); });

  let before = null;
  const on = () => panel.dataset.fullView === 'on';
  async function enter() {
    if (on()) return;
    measureRatio();
    before = { x: scrollX, y: scrollY, panel: panel.scrollTop };
    panel.dataset.fullView = 'on';
    document.documentElement.dataset.fullViewOpen = '';
    panel.scrollTop = 0;
    for (const source of Object.values(sources)) watcher.observe(source, { attributes: true, childList: true, characterData: true, subtree: true });
    watcher.observe(canvas, { attributes: true, attributeFilter: ['data-console-output', 'hidden'] });
    watcher.observe(setup, { attributes: true, attributeFilter: ['hidden'] });
    watcher.observe(panel, { childList: true });
    if (lesson) watcher.observe(lesson, { childList: true, subtree: true, attributes: true, attributeFilter: ['hidden', 'open'] });
    setupChanged = false;
    copy();
    canvas.focus({ preventScroll: true });
    try { await panel.requestFullscreen?.({ navigationUI: 'hide' }); } catch { /* 창을 채운 모습으로 쓴다 */ }
    if (!on() && document.fullscreenElement === panel) await document.exitFullscreen().catch(() => {});
  }
  function leave() {
    if (!on()) return;
    placeSetup(false);
    delete panel.dataset.fullView;
    delete panel.dataset.fullViewKind;
    delete panel.dataset.fullViewPicture;
    panel.style.removeProperty('--full-view-room');
    panel.style.removeProperty('--full-view-ratio');
    delete document.documentElement.dataset.fullViewOpen;
    watcher.disconnect();
    pictureOnly?.close(); pictureOnly = null;
    if (document.fullscreenElement === panel) document.exitFullscreen().catch(() => {});
    panel.scrollTop = before.panel;
    scrollTo(before.x, before.y);
    if (!panel.contains(document.activeElement)) open.focus({ preventScroll: true });
  }
  open.addEventListener('click', () => { void enter(); });
  close.addEventListener('click', leave);
  document.addEventListener('fullscreenchange', () => { if (document.fullscreenElement !== panel) leave(); });
  // Esc는 늘 나가기다. 작품에 넘기지 않는다.
  window.addEventListener('keydown', event => {
    if (event.key !== 'Escape' || !on() || event.isComposing || document.querySelector('dialog[open]')) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    leave();
  }, true);
  document.addEventListener('ddn-display-locale-change', () => { if (on()) copy(); });
  return Object.freeze({ enter, leave, get open() { return on(); } });
}
