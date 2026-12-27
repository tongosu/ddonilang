import { courseName, sharedCourseName } from './screen_r1_course_names.mjs';
import { readWorkShareLink } from './work_share_link.mjs';
import { mountTemporaryEditorRun } from './co_creation/temporary_run.mjs';

const status = document.querySelector('[data-share-status]');
const heading = document.querySelector('[data-share-title]');
const work = document.querySelector('[data-share-work]');
const run = document.querySelector('[data-share-run]');
let player;
let generation = 0;
let focusReturnPending = false;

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
  player?.dispose();
  player = null;
  run.replaceChildren();
  work.hidden = true;
  heading.textContent = '공유 작품';
  document.title = '셈그림';
  status.textContent = '작품 원문을 불러오는 중…';
  try {
    const { path, source, profile } = await readWorkShareLink(hash);
    const course = await sharedCourseName(path, source);
    // 원문이 수업과 다르면 수업 이름만 쓰지 않는다. 작업대의 이름과 같은 꼴이다.
    const edited = course ? null : courseName(path);
    const title = course?.title ?? (edited ? edited.title + ' · 고친 것' : path);
    if (id !== generation) return;
    document.querySelector('[data-share-source]').value = source;
    player = mountTemporaryEditorRun(run, {
      readContext: () => ({ projectId: 'share-link', documentId: path, source, profile, revision: hash }),
    });
    run.querySelector('summary').textContent = '실행';
    run.querySelector(':scope > p').textContent = '▶ 실행을 누르면 결과가 여기 나와요.';
    // The original beginner lessons in chapters 1 and 2 use a single calculation.
    // Unknown or edited shares retain the existing step control.
    if (course?.chapter === 1 || course?.chapter === 2) {
      const count = run.querySelector('[data-temp="count"]');
      const label = count.closest('label');
      count.type = 'hidden';
      label.replaceWith(count);
    }
    const start=run.querySelector('[data-temp="start"]');
    start.textContent='▶ 실행';start.dataset.sgButton='primary';
    const stop=run.querySelector('[data-temp="cancel"]');
    stop.textContent='멈추기';stop.dataset.sgButton='secondary';
    const evidence=run.querySelector('[data-temp="evidence"]').parentElement;
    evidence.querySelector('summary').textContent='자세히';
    evidence.append(run.querySelector('[data-temp="status"]'));
    run.querySelector('[data-temp="observation"]').setAttribute('aria-label','모형 결과표');
    heading.textContent = title;
    document.title = `${title} · 셈그림`;
    work.hidden = false;
    status.textContent = '공유 원문을 읽기 전용으로 열었습니다.';
    restoreLostFocus();
  } catch (error) {
    if (id !== generation) return;
    status.textContent = error.message === '링크로 나누기에는 큼'
      ? error.message : '작품 링크를 읽을 수 없습니다. 보낸 주소 전체를 확인하세요.';
    restoreLostFocus();
  }
}

window.addEventListener('hashchange', openLink);
window.addEventListener('pagehide', () => {
  generation++;
  focusReturnPending = false;
  player?.dispose();
  player = null;
});
window.addEventListener('pageshow', event => { if (event.persisted) openLink(); });
openLink();
