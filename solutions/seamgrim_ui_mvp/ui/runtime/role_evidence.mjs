// Evidence is kept outside the result, its JSON, and saved receipts.
const attached = new WeakMap();
const labels = {
  ko: {left:'왼쪽 값',right:'오른쪽 값',value:'보인 값'},
  ja: {left:'左の値',right:'右の値',value:'表示した値'},
  en: {left:'Left value',right:'Right value',value:'Shown value'},
};
const validInt = s => typeof s === 'string' && /^-?(0|[1-9][0-9]{0,77})$/.test(s);
function valid(group) {
  const {definition:d,pins} = group ?? {};
  if (!d || !Array.isArray(pins) || !pins.length || pins.length>16 ||
      pins.some(p=>!p || !validInt(p.value))) return false;
  if (d.kind==='operator') return d.id==='+' && pins.length===2 &&
    pins[0].id==='left' && pins[1].id==='right';
  if (d.kind==='statement') return d.id==='show' && pins.length===1 && pins[0].id==='value';
  if (d.kind!=='source' || typeof d.name!=='string' || !d.name.trim() || typeof d.id!=='string' || !d.id.trim()) return false;
  return pins.every(p=>typeof p.id==='string' && p.id.trim() && typeof p.name==='string' && p.name.trim()) &&
    new Set(pins.map(p=>p.id)).size===pins.length;
}
export function roleResult(envelope) {
  const result=envelope?.summary, evidence=envelope?.roles;
  if (!result || typeof result!=='object') throw new Error('E_MULTILANG_RESULT_OUTPUT_REQUIRED');
  const groups=evidence?.calls;
  if (evidence?.schema==='ddn.execution_roles.candidate.v1' && result.state_hash &&
      evidence.state_hash===result.state_hash && Array.isArray(groups) && groups.length===2 && groups.every(valid) &&
      groups[1].definition.operand_kind===groups[0].definition.kind &&
      groups[0].definition.kind!=="statement" &&
      groups.at(-1).definition.kind==='statement' &&
      groups.filter(g=>g.definition.kind==='statement').length===1 &&
      result.output_log_texts?.length===1 && result.output_log_texts[0]===groups.at(-1).pins[0].value) {
    attached.set(result,structuredClone(evidence));
  }
  return result;
}
export function copyRoles(from,to) {
  const evidence=attached.get(from);
  if (evidence && to && to.state_hash===evidence.state_hash) attached.set(to,evidence);
  return to;
}
export function commonRolesFor(result, language, locale) {
  const evidence=attached.get(result), words=labels[locale];
  if (!evidence || !words || !Object.hasOwn(labels,locale) || result.state_hash!==evidence.state_hash ||
      result.output_log_texts?.length!==1 ||
      result.output_log_texts[0]!==evidence.calls.at(-1).pins[0].value) return null;
  const rows=evidence.calls.flatMap(({definition:d,pins})=>pins.map(p=>({
    label:d.kind==='source' ? d.name+' · '+p.name : words[p.id],value:p.value,
  })));
  return {result,rows};
}
