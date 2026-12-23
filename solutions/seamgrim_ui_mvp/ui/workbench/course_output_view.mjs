const bars = new Set(['물리_두구간.또니', '경제_두물건.또니', '수학_두수.또니', '게임_두번의보상.또니']);
const tables = new Set(['물리_센서눈금.또니', '경제_가격표시.또니', '수학_가운데수.또니', '게임_남은시간표시.또니']);
const element = (tag, text) => {
  const node = document.createElement(tag);
  node.textContent = text;
  return node;
};

export function mountCourseOutputView(runRoot) {
  const region = element('section', '');
  region.hidden = true;
  region.dataset.testid = 'course-output-view';
  runRoot.querySelector('[data-temp="output"]').after(region);
  return function show(run) {
    region.hidden = true;
    runRoot.querySelector('[data-temp="output"]').classList.remove('sg-scalar');
    region.replaceChildren();
    if (run?.status !== 'completed' || run.currentEditorDifferent) return;
    const path = run.context.documentId;
    const value = run.frames.at(-1)?.output_display?.texts;
    if (value?.length !== 1 || !/^[+-]?(?:\d+(?:\.\d+)?|\.\d+)$/.test(value[0])) return;
    const number = Number(value[0]);
    if (!Number.isFinite(number)) return;
    if (bars.has(path)) {
      runRoot.querySelector('[data-temp="output"]').classList.add('sg-scalar');
    } else if (tables.has(path)) {
      const table = element('table', '');
      const head = table.createTHead().insertRow();
      const column = element('th', '실행에서 표시한 값');
      column.scope = 'col';
      head.append(column);
      table.createTBody().insertRow().insertCell().textContent = value[0];
      region.append(element('h3', '반올림 결과표'), table);
    }
    region.hidden = !region.hasChildNodes();
  };
}
