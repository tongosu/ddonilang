// 머리의 접는 차림(제목, 보관, 더보기)은 한 번에 하나만 열리고, Esc로 닫으면 초점이 제자리로 온다.
export function mountSaveMenu({ readFile }) {
  const menus = ['cleanup-title-menu', 'save-menu', 'project-more-menu'].map(id => document.querySelector(`[data-testid="${id}"]`));
  const save = menus[1], summary = save.querySelector('summary');
  const saved = document.querySelector('[data-testid="source-file-save-status"]');
  menus[2].after(saved);
  document.addEventListener('ddn-project-changed', () => { saved.textContent = ''; });
  // 여러 파일 작품이면 어느 파일 하나를 받는지 누르기 전에 보인다.
  save.addEventListener('toggle', () => {
    const button = document.querySelector('[data-testid="source-file-save"]'), { name, count } = readFile();
    button.querySelector('[data-one-of]')?.remove();
    if (!save.open || count < 2) return;
    const mark = document.createElement('small');
    mark.dataset.oneOf = '';
    mark.textContent = ` (${name}, 1/${count})`;
    button.append(mark);
  });
  for (const menu of menus) menu.addEventListener('toggle', () => {
    if (menu.open) for (const other of menus) if (other !== menu) other.open = false;
  });
  for (const menu of menus) if (menu !== save) menu.addEventListener('click', event => {
    // 창을 여는 단추가 숨어도 창을 닫을 때 돌아올 자리가 남게 한다.
    if (event.target.closest('button') && menu.contains(document.activeElement)) menu.querySelector('summary').focus();
  }, true);
  // 누른 단추는 차림이 닫히면 사라진다. 다른 곳으로 초점을 보내는 단추는 뒤에 스스로 옮긴다.
  save.addEventListener('click', event => {
    if (!event.target.closest('button, a')) return;
    if (save.contains(document.activeElement)) summary.focus();
    save.open = false;
  }, true);
  save.addEventListener('keydown', event => {
    if (event.key !== 'Escape' || !save.open) return;
    save.open = false;
    summary.focus();
  });
}
