import { noteEnd } from './source_notes.mjs';

// 앞뒤 실행의 출력 줄을 맞춘다. 엔진은 출력이 원문의 어느 줄에서 나왔는지 알려 주지 않는다.
// 그래서 원문만 보고 확실히 아는 때에만 원문의 줄로 맞추고, 못 맞춘 줄은 짝을 지어내지 않는다.
const outputWord = /(?:보여주기|表示)\s*\.?\s*$/u, cellLimit = 4e6;

/** 원문에서 보여 주는 문장의 자리와 글. { line, inside, words } */
export function outputStatements(source) {
  const text = String(source ?? ''), found = [];
  let at = 0, line = 0, depth = 0, word = '', from = 0, help = 0; // help: 지나는 도움말 블록의 깊이. 그 안의 예는 실행되지 않는다
  const close = () => { if (!help && outputWord.test(word)) found.push({ line, inside: depth > 0, words: text.slice(from, at).trim() }); word = ''; from = at + 1; };
  while (at < text.length) {
    const here = text[at];
    let end = at;
    if (here === '"') { end = at + 1; while (end < text.length && text[end] !== '"') end += text[end] === '\\' ? 2 : 1; end = Math.min(end + 1, text.length); }
    else if (here === '/' || here === '?' || here === '!') end = noteEnd(text, at);
    if (end > at) { for (; at < end; at++) if (text[at] === '\n') line++; continue; }
    if (here === '\n') { close(); line++; }
    else if (here === '{') { if (!help && text[from - 1] === '}' && word.trim() === '도움말') help = depth + 1; word = ''; from = at + 1; depth++; }
    else if (here === '}') { close(); depth = Math.max(0, depth - 1); if (depth < help) help = 0; }
    else if (here === '.') close();
    else word += here;
    at++;
  }
  close();
  return found;
}

/** 두 목록에서 같은 것끼리의 짝(차례를 지킨다)과 그 사이의 덩이. 너무 길면 앞뒤의 같은 것만 맞춘다. */
function align(before, after) {
  const pairs = [];
  let head = 0, tail = 0;
  const least = Math.min(before.length, after.length);
  while (head < least && before[head] === after[head]) { pairs.push([head, head]); head++; }
  while (tail < least - head && before.at(-1 - tail) === after.at(-1 - tail)) tail++;
  const n = before.length - head - tail, m = after.length - head - tail;
  if (n && m && n * m <= cellLimit) {
    const wide = m + 1, most = new Uint32Array((n + 1) * wide);
    for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--)
      most[i * wide + j] = before[head + i] === after[head + j] ? most[(i + 1) * wide + j + 1] + 1 : Math.max(most[(i + 1) * wide + j], most[i * wide + j + 1]);
    for (let i = 0, j = 0; i < n && j < m;) {
      if (before[head + i] === after[head + j]) pairs.push([head + i++, head + j++]);
      else if (most[(i + 1) * wide + j] >= most[i * wide + j + 1]) i++;
      else j++;
    }
  }
  for (let i = tail; i > 0; i--) pairs.push([before.length - i, after.length - i]);
  const gaps = [];
  let x = 0, y = 0;
  for (const [i, j] of [...pairs, [before.length, after.length]]) {
    if (i > x || j > y) gaps.push([[x, i], [y, j]]);
    x = i + 1; y = j + 1;
  }
  return { pairs, gaps };
}

/** 앞 원문의 줄 → 뒤 원문의 줄. 옮긴 줄은 글이 하나뿐일 때만, 고친 줄은 덩이의 줄 수가 같을 때만 맞춘다. */
function sourceLines(before, after) {
  const x = before.split('\n').map(line => line.trim()), y = after.split('\n').map(line => line.trim());
  const { pairs, gaps } = align(x, y), to = new Map(pairs), taken = new Set(pairs.map(pair => pair[1]));
  const only = (list, text) => list.indexOf(text) === list.lastIndexOf(text);
  for (const [[from, end]] of gaps) for (let i = from; i < end; i++) {
    const j = x[i] && only(x, x[i]) ? y.indexOf(x[i]) : -1;
    if (j >= 0 && !taken.has(j) && only(y, x[i])) { to.set(i, j); taken.add(j); }
  }
  for (const [[from, end], [start, stop]] of gaps) {
    const old = [], now = [];
    for (let i = from; i < end; i++) if (!to.has(i) && x[i]) old.push(i);
    for (let j = start; j < stop; j++) if (!taken.has(j) && y[j]) now.push(j);
    if (old.length === now.length) old.forEach((i, k) => { to.set(i, now[k]); taken.add(now[k]); });
  }
  return to;
}

/** 앞의 문장마다 뒤의 몇째 문장인지. 모르면 -1. 줄이 맞으면 그 줄 안에서 글로 맞추고, 남은 것은 글이 하나뿐일 때만 맞춘다. */
function sameStatements(old, now, to) {
  const at = old.map(() => -1), taken = new Set(), put = (i, j) => { at[i] = j; taken.add(j); };
  const byLine = list => { const lines = new Map(); list.forEach((item, i) => lines.set(item.line, [...(lines.get(item.line) ?? []), i])); return lines; };
  const later = byLine(now);
  for (const [line, mine] of byLine(old)) {
    const theirs = later.get(to.get(line)) ?? [];
    const { pairs, gaps } = align(mine.map(i => old[i].words), theirs.map(j => now[j].words));
    for (const [i, j] of pairs) put(mine[i], theirs[j]);
    for (const [[from, end], [start, stop]] of gaps) if (end - from === stop - start) for (let k = 0; k < end - from; k++) put(mine[from + k], theirs[start + k]);
  }
  const alone = (list, free) => { const seen = new Map(); list.forEach((item, i) => { if (free(i)) seen.set(item.words, seen.has(item.words) ? -1 : i); }); return seen; };
  const mine = alone(old, i => at[i] < 0), theirs = alone(now, j => !taken.has(j));
  for (const [words, i] of mine) if (i >= 0 && (theirs.get(words) ?? -1) >= 0) put(i, theirs.get(words));
  return at;
}

const filesOf = copy => new Map((copy?.files ?? []).filter(file => file.path !== 'ddn.lock').map(file => [file.path, file.source]));

/**
 * 출력 줄의 짝 [앞 줄 번호|null, 뒤 줄 번호|null] (0부터, 뒤 실행의 차례).
 * before, after: { lines, copy, cut }
 */
export function matchOutputLines(before, after) {
  const a = before.lines, b = after.lines, x = filesOf(before.copy), y = filesOf(after.copy);
  const partner = new Map(), pair = (i, j) => partner.set(j, i);
  // 보여 주는 문장끼리 모두 짝이 맞나. 맞으면 늘거나 준 줄은 원문이 아니라 되풀이의 수 때문이다.
  let whole = x.size > 0 && x.size === y.size, placed = false;
  for (const [path, source] of x) {
    if (!y.has(path)) { whole = false; break; }
    const old = outputStatements(source), now = outputStatements(y.get(path)), to = sourceLines(source, y.get(path));
    const at = sameStatements(old, now, to);
    // 모두 맨 바깥에 있고 수가 출력 줄과 같으면, 몇째 출력이 몇째 문장인지 안다.
    if (x.size === 1 && y.size === 1 && !before.cut && !after.cut && old.length === a.length && now.length === b.length && ![...old, ...now].some(item => item.inside)) {
      at.forEach((j, i) => { if (j >= 0) pair(i, j); });
      placed = true;
    }
    if (old.length !== now.length || at.some((j, i) => j !== i)) whole = false;
    if (!old.length && source !== y.get(path)) whole = false; // 보여 주는 문장을 못 알아본 원문은 짐작하지 않는다
  }
  if (!placed) {
    if (whole && a.length === b.length) a.forEach((_, i) => pair(i, i));
    else {
      const { pairs, gaps } = align(a, b);
      for (const [i, j] of pairs) pair(i, j);
      if (whole) for (const [[from, end], [start, stop]] of gaps) for (let k = 0; k < Math.min(end - from, stop - start); k++) pair(from + k, start + k);
    }
  }
  const used = new Set(partner.values()), found = b.map((_, j) => [partner.has(j) ? partner.get(j) : null, j]);
  // 사라진 줄은 앞 실행에서 그 바로 앞에 있던 줄 뒤에 둔다.
  a.forEach((_, i) => {
    if (used.has(i)) return;
    let spot = found.length;
    for (let k = 0; k < found.length; k++) if (found[k][0] !== null && found[k][0] > i) { spot = k; break; }
    found.splice(spot, 0, [i, null]);
  });
  return found;
}
