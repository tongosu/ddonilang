import { uiMessage, currentDisplayLocale } from './display_locale.js';
import { gajiWords } from './gaji_words.mjs';
import { addGaji, gajiIn, projectFromOneFile, readArtifact, removeGaji, startNames } from './gaji_work.mjs';

// 이 사이트에 함께 둔 가지 목록을 보고 고른다. 넣거나 뺀 결과는 새 작품으로 열고, 보던 작품은 그대로 둔다.
const say = (key, values) => uiMessage('gaji.' + key, values);
const node = (tag, text = '', props = {}) => Object.assign(document.createElement(tag), { textContent: text }, props);
const korean = element => { element.lang = 'ko'; return element; };
const reason = error => error.gajiCode ? say('no.' + error.gajiCode, { where: error.detail }) : say('no.engine', { why: String(error?.message ?? error).slice(0, 300) });
let listOnce;
const readList = () => listOnce ??= fetch(new URL('./gaji/list.json', import.meta.url)).then(response => {
  if (!response.ok) throw new Error(say('no.list'));
  return response.json();
}).catch(error => { listOnce = null; throw error; });

export function createGajiPicker({ bridge, read, open }) {
  const dialog = node('dialog', '', { className: 'gaji-picker' });
  dialog.dataset.testid = 'gaji-picker';
  document.body.append(dialog);

  async function show() {
    const list = await readList(), work = read();
    const title = node('h2', say('title'), { id: 'gaji-picker-title' });
    const close = node('button', uiMessage('close'), { type: 'button' });
    close.addEventListener('click', () => dialog.close());
    const status = node('p'); status.setAttribute('role', 'status'); status.dataset.testid = 'gaji-picker-status';
    const inside = node('section'), have = gajiIn(work.source);
    inside.dataset.testid = 'gaji-picker-inside';
    inside.append(node('strong', work.title));
    if (!have.length) inside.append(' ', node('span', say('none')));
    const search = node('input', '', { type: 'search', autocomplete: 'off' });
    const label = node('label', say('search')); label.append(search);
    const rows = node('div'); rows.dataset.testid = 'gaji-picker-rows';
    let busy = false;
    const act = async (button, make) => {
      if (busy) return;
      busy = true; status.textContent = say('working'); button.setAttribute('aria-busy', 'true');
      try {
        const same = JSON.stringify([work.source, work.text]), result = await make();
        const now = read();
        if (JSON.stringify([now.source, now.text]) !== same) throw Object.assign(new Error('moved'), { gajiCode: 'moved' });
        if (await open(result.title, result.source)) dialog.close(); else status.textContent = say('stopped');
      } catch (error) { status.textContent = reason(error); status.scrollIntoView({ block: 'nearest' }); }
      finally { busy = false; button.removeAttribute('aria-busy'); }
    };
    const name = work.title.replace(/ [+−] \S+$/u, '');
    for (const item of have) {
      const out = node('button', say('remove', { name: item.name }), { type: 'button' });
      out.dataset.gajiRemove = item.name;
      out.addEventListener('click', () => act(out, async () => ({ title: `${name} − ${item.name}`, source: await removeGaji(bridge, work.source, item.name) })));
      inside.append(' ', out);
    }
    // 한 파일 작품은 시작할 일을 알아야 여러 파일 작품이 된다. 하나뿐이면 묻지 않는다.
    const starts = work.source ? [] : startNames(work.text ?? '');
    let start = null;
    if (starts.length > 1) {
      start = node('select');
      for (const value of starts) start.append(korean(node('option', value, { value })));
      const ask = node('label', say('start')); ask.append(start); inside.append(ask);
    }
    const target = () => work.source ?? projectFromOneFile(work.path, work.text, start?.value ?? starts[0]);
    const blocked = !work.korean ? 'no.language' : !work.source && !starts.length ? 'no.start' : '';
    const fetchArtifact = async item => {
      const response = await fetch(new URL('./gaji/' + item.file, import.meta.url));
      if (!response.ok) throw new Error(say('no.list'));
      return readArtifact(item, await response.text());
    };
    for (const original of list.gaji) {
      const item = gajiWords(original, currentDisplayLocale());
      const row = node('details'), head = node('summary'), body = node('div');
      row.dataset.gaji = item.name;
      row.dataset.words = [item.name, item.does, original.does, original.more, ...item.groups, ...original.words.map(word => word.means), ...item.words.flatMap(word => [word.name, word.means])].join(' ').toLowerCase();
      head.append(korean(node('strong', item.name)), ' ', node('span', item.does));
      if (item.more && item.more !== item.does) body.append(korean(node('p', item.more)));
      const words = node('dl');
      for (const word of item.words) {
        const means = node('dd', word.means);
        if (word.line) means.append(node('code', word.line), node('samp', '→ ' + word.answer.join(', ')));
        words.append(korean(node('dt', word.name)), means);
      }
      const put = node('button', say('add'), { type: 'button', className: 'primary' }), example = node('button', say('example'), { type: 'button' });
      put.dataset.testid = 'gaji-add'; example.dataset.testid = 'gaji-example';
      const why = have.some(one => one.name === item.name) ? 'no.already' : blocked;
      put.disabled = Boolean(why);
      put.addEventListener('click', () => act(put, async () => ({ title: `${name} + ${item.name}`, source: (await addGaji(bridge, target(), await fetchArtifact(item))).source })));
      example.addEventListener('click', () => act(example, async () => ({ title: item.name, source: (await addGaji(bridge,
        projectFromOneFile('앱.ddn', '앱일:움직씨 := { "빔" 보여주기. }.\n', '앱일'), await fetchArtifact(item), item.example)).source })));
      body.append(words);
      if (item.ran.length) body.append(node('small', say('ran', { list: item.ran.map(([version, ok]) => `${version} ${say(ok ? 'ok' : 'bad')}`).join(', ') })));
      if (item.license) {
        const terms = node('small', say('license', { name: item.license }) + ' '), full = node('a', say('license.full'), { href: new URL('./gaji/LICENSE.txt', import.meta.url).href, target: '_blank', rel: 'noopener' });
        terms.dataset.testid = 'gaji-license'; terms.append(full); body.append(terms, node('br'));
      }
      body.append(put, ' ', example);
      if (why) body.append(node('p', say(why)));
      row.append(head, body); rows.append(row);
    }
    const nothing = node('p', say('noMatch'), { hidden: true });
    search.addEventListener('input', () => {
      const wanted = search.value.trim().toLowerCase().split(/\s+/u);
      let shown = 0;
      for (const row of rows.children) { row.hidden = !wanted.every(word => row.dataset.words.includes(word)); shown += !row.hidden; }
      nothing.hidden = shown > 0;
    });
    const top = node('header'); top.append(title, close);
    dialog.setAttribute('aria-labelledby', title.id);
    dialog.replaceChildren(top, node('p', say('about')), inside, label, status, rows, nothing);
    dialog.showModal();
    search.focus();
  }
  return { show };
}
