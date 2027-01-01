import { courseName, sharedCourseName } from './screen_r1_course_names.mjs';
import { isSupportedShareProfile, readWorkShareLink } from './work_share_link.mjs';
import { installDisplayLocale, uiMessage, currentDisplayLocale } from './display_locale.js';
import { mountGuideLine } from './guide_line.mjs';
import { mountTemporaryEditorRun, readsPhysicalKeys } from './co_creation/temporary_run.mjs';

const status = document.querySelector('[data-share-status]');
const heading = document.querySelector('[data-share-title]');
const work = document.querySelector('[data-share-work]');
const run = document.querySelector('[data-share-run]');
const sourceBox = document.querySelector('[data-share-source]');
const refreshGuideLine = mountGuideLine({ layout: work.firstElementChild, readSource: () => sourceBox.value });
const copyLink = document.createElement('a');
copyLink.dataset.editCopy = '';
const copyLabels = {ko: '내 작품으로 열어 고치기', en: 'Open as my own work and edit', ja: '自分の作品として開いて編集'};
function updateCopyLink() {
  const locale = currentDisplayLocale();
  const destination = new URL('./index.html', location.href);
  destination.searchParams.set('ui', locale);
  destination.searchParams.set('copy', '1');
  destination.hash = location.hash;
  copyLink.textContent = copyLabels[locale] ?? copyLabels.ko;
  if (destination.href.length > 8192) {
    copyLink.removeAttribute('href');
    say(status, 'share.page.tooLarge');
    return;
  }
  copyLink.href = destination.href;
}
let player;
let runWatch;
let generation = 0;
let focusReturnPending = false;
let nameWindow = () => uiMessage('app.title');
let paintStopped = () => {};

// 글과 함께 열쇠를 남긴다. 표시 언어를 바꾸면 display_locale이 같은 자리를 다시 적는다.
function say(node, key) {
  node.dataset.displayKey = key;
  node.textContent = uiMessage(key);
}
installDisplayLocale();
document.title = nameWindow();
document.addEventListener('ddn-display-locale-change', () => {
  document.title = nameWindow();
  if (copyLink.isConnected) updateCopyLink();
  // 실행 칸이 제 상태 글을 새 말씨로 다시 적은 뒤에 옮겨 적는다.
  queueMicrotask(() => paintStopped());
});

async function openLink() {
  const id = ++generation;
  const hash = location.hash;
  const previousFocus = document.activeElement;
  // A second address can arrive after the first hid the focused source.
  if (work.contains(previousFocus)) focusReturnPending = true;
  else if (previousFocus !== document.body) focusReturnPending = false;
  const restoreLostFocus = () => {
    if (!focusReturnPending) return;
    focusReturnPending = false;
    const active = document.activeElement;
    // Hiding the source can leave it focused until the next style update.
    if (active !== document.body && !(work.hidden && work.contains(active))) return;
    heading.tabIndex = -1;
    heading.focus({preventScroll: true});
  };
  runWatch?.disconnect();
  player?.dispose();
  player = null;
  run.replaceChildren();
  run.hidden = true;
  work.hidden = true;
  sourceBox.value = '';
  refreshGuideLine();
  copyLink.remove();
  copyLink.removeAttribute('href');
  paintStopped = () => {};
  say(heading, 'share.page.title');
  nameWindow = () => uiMessage('app.title');
  document.title = nameWindow();
  say(status, 'share.page.loading');
  try {
    const { path, source, profile } = await readWorkShareLink(hash, { allowUnknownProfile: true });
    if (id !== generation) return;
    if (!isSupportedShareProfile(profile)) {
      sourceBox.value = source;
      work.hidden = false;
      say(status, 'share.page.unknownProfile');
      restoreLostFocus();
      return;
    }
    const course = await sharedCourseName(path, source);
    // 원문이 수업과 다르면 수업 이름만 쓰지 않는다. 작업대의 이름과 같은 꼴이다.
    const edited = course ? null : courseName(path);
    const readTitle = () => course?.title ?? (edited ? uiMessage('lesson.editedTitle', { title: edited.title }) : path);
    if (id !== generation) return;
    sourceBox.value = source;
    refreshGuideLine();
    run.hidden = false;
    player = mountTemporaryEditorRun(run, {
      readContext: () => ({ projectId: 'share-link', documentId: path, source, profile, revision: hash, bookKeys:readsPhysicalKeys(source) }),
    });
    say(run.querySelector('summary'), 'run');
    say(run.querySelector(':scope > p'), 'work.result.placeholder');
    // 실행 칸이 한국어로 적어 둔 이름표에 열쇠를 단다. 찾지 못하면 그 글을 그대로 둔다.
    for (const [name, key, hint] of [['count', 'share.page.count', 'share.page.countHint'], ['view', 'share.page.view', 'share.page.viewHint']]) {
      const input = run.querySelector(`[data-temp="${name}"]`);
      const words = input?.closest('label')?.firstChild;
      if (words?.nodeType !== Node.TEXT_NODE) continue;
      const caption = document.createElement('span');
      say(caption, key);
      words.replaceWith(caption, ' ');
      if (input.placeholder) {
        input.dataset.displayPlaceholderKey = hint;
        input.placeholder = uiMessage(hint);
      }
    }
    for (const [name, key] of [['편집판 무대 조작', 'share.page.controls'], ['출력', 'share.page.output']]) {
      for (const node of run.querySelectorAll(`[aria-label="${name}"]`)) {
        node.dataset.displayLabelKey = key;
        node.setAttribute('aria-label', uiMessage(key));
      }
    }
    // The original beginner lessons in chapters 1 and 2 use a single calculation.
    // Unknown or edited shares retain the existing step control.
    if (course?.chapter === 1 || course?.chapter === 2) {
      const count = run.querySelector('[data-temp="count"]');
      const label = count.closest('label');
      count.type = 'hidden';
      label.replaceWith(count);
    }
    const start=run.querySelector('[data-temp="start"]');
    say(start,'work.run.action');start.dataset.sgButton='primary';
    const stop=run.querySelector('[data-temp="cancel"]');
    say(stop,'work.run.stop');stop.dataset.sgButton='secondary';
    const evidence=run.querySelector('[data-temp="evidence"]').parentElement;
    say(evidence.querySelector('summary'),'work.save.details');
    const runStatus=run.querySelector('[data-temp="status"]');
    if(readsPhysicalKeys(source))run.querySelector('[data-temp="readout"]').before(runStatus);
    else evidence.append(runStatus);
    // 상태 글은 접힌 자세히 안에 있다. 돌다가 멈추면 받은 사람이 볼 수 있게 밖에도 적는다.
    const stopped=document.createElement('p');
    stopped.dataset.shareStopped='';stopped.setAttribute('role','alert');stopped.hidden=true;
    stopped.style.cssText='padding:0.5rem 0.65rem;border:1px solid currentColor;border-radius:0.35rem;overflow-wrap:anywhere';
    run.querySelector('[data-temp="readout"]').before(stopped);
    paintStopped=()=>{
      const failed=run.dataset.status==='failed';
      const text=failed?uiMessage('share.page.stopped',{text:runStatus.textContent})
        :run.dataset.status==='cancelled'?runStatus.textContent:'';
      if(stopped.textContent!==text)stopped.textContent=text;
      stopped.hidden=!text;
    };
    runWatch=new MutationObserver(()=>paintStopped());
    runWatch.observe(run,{attributes:true,attributeFilter:['data-status']});
    run.querySelector('[data-temp="observation"]').setAttribute('aria-label',uiMessage('share.page.result'));
    run.querySelector('[data-temp="observation"]').dataset.displayLabelKey='share.page.result';
    // 고치지 않은 이름은 작품의 것이라 옮기지 않는다. '고친 것'만 열쇠가 있는 글이다.
    delete heading.dataset.displayKey;
    nameWindow = () => {
      heading.textContent = readTitle();
      return `${heading.textContent} · ${uiMessage('app.title')}`;
    };
    document.title = nameWindow();
    work.hidden = false;
    say(status, 'share.page.opened');
    updateCopyLink();
    work.prepend(copyLink);
    restoreLostFocus();
  } catch (error) {
    if (id !== generation) return;
    say(status, error.message === '링크로 나누기에는 큼' ? 'share.page.tooLarge' : 'share.page.unreadable');
    restoreLostFocus();
  }
}

window.addEventListener('hashchange', openLink);
window.addEventListener('pagehide', () => {
  generation++;
  copyLink.remove();
  focusReturnPending = false;
  runWatch?.disconnect();
  player?.dispose();
  player = null;
});
window.addEventListener('pageshow', event => { if (event.persisted) openLink(); });
openLink();
