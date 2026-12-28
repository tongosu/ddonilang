function inline(parent, text) {
  const tokens = /`([^`\n]+)`|\*\*([^*\n]+)\*\*/gu;
  let start = 0;
  for (const match of text.matchAll(tokens)) {
    parent.append(text.slice(start, match.index));
    const span = document.createElement(match[1] ? 'code' : 'strong');
    span.textContent = match[1] ?? match[2];
    parent.append(span);
    start = match.index + match[0].length;
  }
  parent.append(text.slice(start));
}

export function bookText(text, title = '') {
  const result = document.createDocumentFragment();
  const lines = text.replace(/\r\n?/gu, '\n').split('\n');
  let list = null;
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (line.startsWith('- ')) {
      if (!list) {
        list = document.createElement('ul');
        result.append(list);
      }
      const item = document.createElement('li');
      inline(item, line.slice(2));
      list.append(item);
      continue;
    }
    list = null;
    if (!line.trim()) continue;
    if (line === '```') {
      const end = lines.indexOf('```', i + 1);
      if (end !== -1) {
        const block = document.createElement('pre');
        block.textContent = lines.slice(i + 1, end).join('\n');
        result.append(block);
        i = end;
        continue;
      }
    }
    const heading = /^(#{2,3}) (.+)$/u.exec(line);
    if (heading) {
      if (i === 0 && heading[1] === '##' && heading[2] === title) continue;
      const section = document.createElement('h' + heading[1].length);
      inline(section, heading[2]);
      result.append(section);
      continue;
    }
    const quote = line.startsWith('> ');
    const paragraph = document.createElement(quote ? 'blockquote' : 'p');
    inline(paragraph, quote ? line.slice(2) : line);
    result.append(paragraph);
  }
  return result;
}
