const controls = [
  ['ArrowLeft', '왼쪽'],
  ['ArrowUp', '위'],
  ['ArrowDown', '아래'],
  ['ArrowRight', '오른쪽'],
  ['Enter', '확인'],
];
const allowedKeys = new Set([...controls.map(([key]) => key), ' ']);

export function mountCoursePlay({ anchor, canvas, active, reveal, actionLabel, step, replay, save, open }) {
  const region = document.createElement('section');
  region.dataset.testid = 'course-play';
  region.setAttribute('aria-label', '행동 판');
  region.style.cssText = 'box-sizing:border-box;max-width:100%;padding:var(--sg-space-2,8px);overflow-wrap:anywhere';
  region.hidden = true;
  const keyboard = document.createElement('div');
  keyboard.tabIndex = 0;
  keyboard.dataset.testid = 'course-play-keyboard';
  const confirmationHelp = document.createElement('span');
  keyboard.append('방향 버튼·방향키로 한 마디씩 움직여요.', document.createElement('br'), confirmationHelp);
  keyboard.setAttribute('aria-label', '행동 판 키보드 입력');
  const actions = document.createElement('div');
  actions.style.cssText = 'display:flex;flex-wrap:wrap;gap:var(--sg-space-1,4px)';
  const status = document.createElement('p');
  status.setAttribute('role', 'status');
  status.dataset.testid = 'course-play-status';
  const file = document.createElement('input');
  file.type = 'file';
  file.accept = '.bin,application/octet-stream';
  file.hidden = true;
  const details = document.createElement('details');
  const summary = document.createElement('summary');
  summary.textContent = '기록 파일';
  summary.dataset.sgButton = 'secondary';
  details.append(summary);

  let pending = false;
  async function act(action) {
    if (!active() || pending) return;
    pending = true;
    try {
      const message = await action();
      if (active() && message !== undefined) status.textContent = message;
    } catch (error) {
      if (active()) status.textContent = error?.message ?? String(error);
    } finally {
      pending = false;
    }
  }
  const button = (text, task) => {
    const node = document.createElement('button');
    node.type = 'button';
    node.dataset.sgButton = 'secondary';
    node.textContent = text;
    node.onclick = () => void act(task);
    return node;
  };
  let actionButton;
  for (const [key, name] of controls) {
    const control = button(name, () => step(key));
    actions.append(control);
    if (key === 'Enter') actionButton = control;
  }
  details.append(button('기록 내보내기', save), button('기록 가져오기', () => file.click()), file);
  file.onchange = () => {
    const selected = file.files[0];
    file.value = '';
    if (selected) void act(() => open(selected));
  };
  actions.append(button('다시 틀기', replay));
  region.append(keyboard, actions, details, status);
  anchor.after(region);
  region.addEventListener('pointerdown', event => {
    if (!active() || !event.isPrimary || event.button !== 0) return;
    const control = event.target.closest('button, summary');
    if (!control || !region.contains(control)) return;
    // WebKit can blur the keyboard input without focusing the clicked button.
    // Move focus within the input region before the browser's default action.
    event.preventDefault();
    control.focus({ preventScroll: true });
  });
  const keyAction = event => {
    if (!active() || !allowedKeys.has(event.key) || event.altKey || event.ctrlKey
        || event.metaKey || event.shiftKey || event.isComposing) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    if (event.type === 'keydown' && !event.repeat) void act(() => step(event.key));
  };
  for (const target of [keyboard, canvas]) {
    target.addEventListener('keydown', keyAction, true);
    target.addEventListener('keyup', keyAction, true);
  }
  const refresh = () => {
    const enabled = active();
    const entering = enabled && region.hidden;
    if (!enabled && !region.hidden) status.textContent = '';
    if (enabled) {
      const label = actionLabel?.() ?? '확인';
      const help = `스페이스·Enter → ${label}`;
      if (actionButton.textContent !== label) actionButton.textContent = label;
      if (confirmationHelp.textContent !== help) confirmationHelp.textContent = help;
    }
    region.hidden = !enabled;
    if (entering) reveal();
  };
  return { region, refresh };
}
