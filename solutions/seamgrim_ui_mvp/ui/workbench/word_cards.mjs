// 낱말 카드: 원문에 적은 셈씨와 움직씨의 도움말을 보인다. 원문을 고치거나 실행하지 않는다.
// 엔진이 모르는 것은 '없음'이 아니라 '알 수 없음'으로 적고, 답을 견주지 않은 예는 '맞음'으로 보이지 않는다.
const STATES = ['not_checked', 'confirmed', 'ran_only', 'failed', 'no_example'];

let styled;
const style = () => styled ??= new Promise(done => {
  const link = document.createElement('link');
  link.rel = 'stylesheet';
  link.href = new URL('./word_cards.css', import.meta.url).href;
  link.onload = link.onerror = done;
  document.head.append(link);
});

export function createWordCards({ say, readSource, goTo, explain }) {
  const root = document.createElement('dialog');
  root.className = 'word-cards';
  root.dataset.testid = 'word-cards';
  root.setAttribute('aria-labelledby', 'word-cards-title');
  let worker, serial = 0, waiting = new Map(), shown, chosen = '', checking = '';

  const make = (tag, text, name) => {
    const node = document.createElement(tag);
    if (text !== undefined) node.textContent = text;
    if (name) node.className = name;
    return node;
  };
  const button = (text, run, testid) => {
    const node = make('button', text);
    node.type = 'button';
    if (testid) node.dataset.testid = testid;
    node.addEventListener('click', run);
    return node;
  };
  const drop = () => {
    worker?.terminate();
    worker = undefined;
    checking = '';
    for (const done of waiting.values()) done({ stopped: true });
    waiting = new Map();
  };
  const ask = message => new Promise(done => {
    if (!worker) {
      worker = new Worker(new URL('./word_cards_worker.mjs', import.meta.url), { type: 'module' });
      worker.onmessage = ({ data }) => { waiting.get(data.id)?.(data); waiting.delete(data.id); };
      worker.onerror = event => { const text = event.message ?? ''; const all = [...waiting.values()]; waiting = new Map(); worker = undefined; for (const one of all) one({ error: text }); };
    }
    const id = ++serial;
    waiting.set(id, done);
    worker.postMessage({ id, ...message });
  });

  // 엔진은 '3번째 줄: 표현식', '4번째 줄: E_…: 글'처럼 적는다. 실행 화면과 같은 풀이로 바꾸고, 풀이가 없으면 받은 글을 그대로 둔다.
  const reason = text => {
    const [, line, body] = /^(\d+)번째 줄: ([\s\S]*)$/u.exec(text ?? '') ?? [undefined, '', text ?? ''];
    const [, code, rest] = /^(E_[A-Z0-9_]+):?\s*([\s\S]*)$/u.exec(body) ?? [undefined, 'E_PARSE', `파싱 실패: ${body}`];
    const told = explain(code, rest);
    const words = (!told || told === rest ? (code === 'E_PARSE' ? body : rest) : told).trim().replace(/([^.!?。])$/u, '$1.');
    return line ? say('card.at', { line, words }) : words;
  };

  const title = make('h2');
  title.id = 'word-cards-title';
  const close = button('', () => root.close(), 'word-cards-close');
  const head = make('div', undefined, 'word-cards-head');
  head.append(title, close);
  const notice = make('p', '', 'word-cards-notice');
  notice.setAttribute('role', 'status');
  const list = make('div', undefined, 'word-cards-list');
  const card = make('article', undefined, 'word-card');
  card.dataset.testid = 'word-card';
  root.append(head, notice, list, card);
  root.addEventListener('close', drop);

  const calling = word => {
    if (!word.inputs.length) return `() ${word.name}`;
    // 조사를 적지 않은 받는자리는 이름을 밝혀 부르는 꼴로 보인다.
    return word.inputs.every(one => one.particles.length)
      ? `${word.inputs.map(one => one.name + one.particles[0]).join(' ')} ${word.name}`
      : `(${word.inputs.map(one => `${one.name}=…`).join(', ')}) ${word.name}`;
  };
  const names = side => !side?.known ? (side?.status === '모름' || say('card.unknown') === '알 수 없음' ? '모름' : say('card.unknown'))
    : side.names.length ? side.names.map(one => one.through ? say('card.through', { name: one.name, word: one.through }) : one.name).join(', ') : say('card.none');
  const lineButton = line => {
    const node = button(say('card.line', { line }), () => { root.close(); goTo(line); });
    node.className = 'word-card-line';
    return node;
  };
  const rows = (heading, items, tell) => {
    const box = make('ul');
    for (const item of items) {
      const row = make('li');
      row.append(make('code', item.text));
      const [text, bad] = tell(item);
      if (text) row.append(make('span', text, bad ? 'word-card-bad' : ''));
      box.append(row);
    }
    return [make('h4', heading), box];
  };

  const draw = () => {
    title.textContent = say('card.title');
    close.textContent = say('card.close');
    list.replaceChildren();
    card.replaceChildren();
    card.hidden = !shown?.words.length;
    if (!shown?.words.length) return;
    const word = shown.words.find(one => one.name === chosen) ?? shown.words[0];
    chosen = word.name;
    for (const one of shown.words) {
      const node = button(one.name, () => { chosen = one.name; draw(); [...list.children].find(x => x.textContent === one.name)?.focus(); });
      node.setAttribute('aria-pressed', String(one === word));
      list.append(node);
    }
    // 예도 틀린예도 없으면 확인할 것이 없다. '아직 확인하지 않음'으로 두지 않는다.
    const known = word.check === 'not_checked' && !word.examples.length && !word.bad_examples.length ? 'no_example' : word.check;
    const state = STATES.includes(known) ? known : 'other';
    const top = make('div', undefined, 'word-card-top');
    const mark = make('span', say(checking === word.name ? 'card.state.checking' : `card.state.${state}`), 'word-card-state');
    mark.dataset.state = checking === word.name ? 'checking' : state;
    top.append(make('h3', word.name), make('span', say(word.kind === '움직씨' ? 'card.action' : 'card.function'), 'word-card-kind'), mark, lineButton(word.line));
    card.append(top, make('code', calling(word), 'word-card-call'), make('p', word.intro ?? say('card.noIntro'), word.intro ? '' : 'word-card-quiet'));
    if (word.examples.length || word.bad_examples.length) {
      const run = checking === word.name
        ? button(say('card.stop'), () => { drop(); draw(); }, 'word-card-stop')
        : button(say(word.check === 'not_checked' ? 'card.check' : 'card.again'), () => check(word), 'word-card-check');
      run.disabled = !!checking && checking !== word.name;
      card.append(run);
    }
    if (word.examples.length) card.append(...rows(say('card.examples'), word.examples, one => {
      const why = one.reason ? `: ${one.reason}` : '';
      if (one.role !== 'compare') return [one.result === 'false' || one.reason ? say('card.stopped') + why : '', true];
      return one.result === 'true' ? [say('card.true'), false] : one.result === 'false' ? [say('card.false') + why, true] : [one.reason ? say('card.stopped') + why : '', !!one.reason];
    }));
    if (word.bad_examples.length) card.append(...rows(say('card.badExamples'), word.bad_examples, one =>
      one.blocked === true ? [`${say(one.when === 'while_running' ? 'card.blocked.running' : 'card.blocked.before')}: ${one.message ?? ''}`, false]
        : one.blocked === false ? [say('card.notBlocked'), true] : ['', false]));
    const facts = make('dl');
    const fact = (name, value) => facts.append(make('dt', name), make('dd', value));
    fact(say('card.takes'), word.inputs.map(one => `${one.name} (${one.type})`).join(', ') || say('card.none'));
    if (word.output) fact(say('card.gives'), word.output);
    const access = make('div');
    access.style.cssText = 'grid-column:1/-1;display:flex;flex-wrap:wrap;gap:.35em .8em;overflow-wrap:anywhere';
    for (const [key,side] of [['card.reads',word.reads],['card.writes',word.writes]]) {
      const pair = make('div');
      pair.style.cssText = 'display:flex;gap:.35em;min-width:0';
      pair.append(make('dt',say(key)),make('dd',names(side)));
      access.append(pair);
    }
    facts.append(access);
    card.append(make('h4', say('card.found')), facts);
  };

  async function check(word) {
    const asked = shown, { source, path } = shown;
    checking = word.name;
    draw();
    card.querySelector('[data-testid="word-card-stop"]')?.focus();
    const answer = await ask({ source, path, word: word.name });
    if (shown !== asked) return;
    checking = '';
    // 다른 원문의 답이면 쓰지 않는다.
    const fresh = answer.value?.source_revision_identity === asked.identity ? answer.value.words.find(one => one.name === word.name && one.line === word.line) : undefined;
    if (fresh) shown.words[shown.words.indexOf(word)] = fresh;
    else if (!answer.stopped) notice.textContent = say('card.checkFailed') + (answer.error ? ` ${answer.error}` : '');
    if (!root.open) return;
    draw();
    card.querySelector('[data-testid="word-card-check"]')?.focus();
  }

  return {
    root,
    async open(word = '') {
      await style();
      drop();
      const { source, path } = readSource();
      const asked = shown = { source, path, words: [], identity: '' };
      chosen = word;
      draw();
      notice.textContent = say('card.reading');
      if (!root.isConnected) document.body.append(root);
      if (!root.open) root.showModal();
      const answer = await ask({ source, path });
      if (shown !== asked || answer.stopped) return;
      if (answer.value) {
        shown.words = answer.value.words;
        shown.identity = answer.value.source_revision_identity;
        notice.textContent = shown.words.length ? '' : say('card.empty');
      } else notice.textContent = answer.unsupported ? say('card.unsupported') : [say('card.readFailed'), answer.error && reason(answer.error), say('card.readHint')].filter(Boolean).join(' ');
      draw();
    },
  };
}
