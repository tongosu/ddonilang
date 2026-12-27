/** at에서 메모가 시작하면 메모가 끝난 자리를, 아니면 at을 돌려준다. 끝나는 자리는 엔진(lexer.rs)과 같다. */
export function noteEnd(text, at) {
  const two = text.slice(at, at + 2), next = text[at + 2];
  const toLineEnd = two === '//' || (two === '??' || two === '!!') && (next === ' ' || next === '\t');
  if (toLineEnd) {
    let end = at;
    while (end < text.length && text[end] !== '\n' && text[end] !== '\r') end += 1;
    return end;
  }
  if ((two !== '??' && two !== '!!') || next !== '{') return at;
  let open = 0;
  for (let end = at + 2; end < text.length; end += 1) {
    if (text[end] === '{') open += 1;
    else if (text[end] === '}' && --open === 0) return end + 1;
  }
  return text.length;
}

/** 메모를 떼고 따옴표 속을 비운 글. 줄의 수는 메모 속 줄바꿈만큼 줄 수 있다. */
export function sourceWithoutNotes(source) {
  const text = String(source ?? ''), kept = [];
  let from = 0, at = 0;
  while (at < text.length) {
    const here = text[at];
    if (here === '"') {
      let end = at + 1;
      while (end < text.length && text[end] !== '"') end += text[end] === '\\' ? 2 : 1;
      kept.push(text.slice(from, at), '""');
      from = at = Math.min(end + 1, text.length);
      continue;
    }
    const end = here === '/' || here === '?' || here === '!' ? noteEnd(text, at) : at;
    if (end > at) { kept.push(text.slice(from, at), ' '); from = at = end; }
    else at += 1;
  }
  kept.push(text.slice(from));
  return kept.join('');
}
