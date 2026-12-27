import {uiMessage} from './display_locale.js';

const terminology = Object.freeze({source:'work.term.source',view:'work.term.view',setup:'work.term.setup'});
const executionStatus = Object.freeze({running:'runRunning',completed:'work.run.done',failed:'work.run.stopped',cancelled:'work.run.stopped'});
export function explainScreenTerms(root) {
  for(const term of root.querySelectorAll('[data-sg-term]')){
    const key=terminology[term.dataset.sgTerm];term.textContent=key?uiMessage(key):'';
  }
}
export function screenExecutionStatus(status){
  return uiMessage(executionStatus[status]??'work.run.ready');
}

export function nextScreenWorkName() {
  const key = 'seamgrim.screen-r1.new-work-sequence';
  try {
    const value = Number(localStorage.getItem(key));
    const next = Number.isSafeInteger(value) && value >= 0 ? value + 1 : 1;
    localStorage.setItem(key, String(next));
    return uiMessage('work.newName', { number: next });
  } catch {
    return uiMessage('work.newName', { number: 1 });
  }
}

export function screenFileName(original, visibleTitle) {
  const suffix = original.match(/\.(?:ddn|또니)$/iu)?.[0];
  const title = visibleTitle?.replace(/\.(?:ddn|또니)$/iu,'').replace(/[<>:"/\\|?*\u0000-\u001f]/gu,'_').trim();
  return suffix && title ? title + suffix : original;
}
