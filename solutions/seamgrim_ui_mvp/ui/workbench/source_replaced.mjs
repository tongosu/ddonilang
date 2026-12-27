import { sourceWithoutNotes } from './source_notes.mjs';

// 수업 원문을 고친 것인지, 다른 원문을 통째로 넣은 것인지 가른다.
// 메모를 떼고 문장마다 견준다. 수, 따옴표 속 글, 띄어쓰기만 다른 문장은 원본이 남은 것이다.
// 남은 문장이 원본의 4분의 1보다 적으면 다른 원문이다.
// 만든 이름만 바꾼 것도 고친 것이다. 이름을 되돌려 놓고 다시 견주어, 이름 하나면 절반보다 많이,
// 둘부터는 4분의 3이 남아야 고친 것으로 본다. 짧은 원문은 "이름 <- 수"만 우연히 같을 수 있다.
const NAME = String.raw`[\p{L}_][\p{L}\p{N}_]*`;
const DEFINITION = new RegExp(String.raw`(?<![\p{L}\p{N}_])(${NAME})[ \t]*(?::[ \t]*${NAME}[ \t]*)*(?:<-|:=)`, 'gu');

function statements(text) {
  return text.replace(/\d+(?:\.\d+)?/g, '0').split(/[\r\n]+|\.(?=\s|$)/)
    .map(piece => piece.replace(/\s+/g, '')).filter(piece => /\p{L}/u.test(piece));
}

function keptCount(before, text) {
  const left = new Map();
  for (const piece of statements(text)) left.set(piece, (left.get(piece) ?? 0) + 1);
  let kept = 0;
  for (const piece of before) {
    const count = left.get(piece) ?? 0;
    if (count) { kept += 1; left.set(piece, count - 1); }
  }
  return kept;
}

const definedNames = text => [...new Set(Array.from(text.matchAll(DEFINITION), match => match[1]))];

export function sourceReplaced(original, current) {
  if (original === current) return false;
  const first = sourceWithoutNotes(original), now = sourceWithoutNotes(current);
  const before = statements(first);
  if (!before.length || keptCount(before, now) * 4 >= before.length) return false;

  const names = definedNames(first), newNames = definedNames(now);
  const known = new Set(names), present = new Set(newNames);
  const gone = names.filter(name => !present.has(name)), added = newNames.filter(name => !known.has(name));
  if (!gone.length || gone.length !== added.length) return true;
  const back = new Map(added.map((name, index) => [name, gone[index]]));
  const anyAdded = new RegExp([...added].sort((a, b) => b.length - a.length).join('|'), 'gu');
  const kept = keptCount(before, now.replace(anyAdded, name => back.get(name)));
  return gone.length === 1 ? kept * 2 <= before.length : kept * 4 < before.length * 3;
}
