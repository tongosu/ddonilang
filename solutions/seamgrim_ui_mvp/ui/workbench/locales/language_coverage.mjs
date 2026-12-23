// Presentation inventory for this release only. No execution/profile inputs.
// Absence of a coverage assertion means notVerified, not language support.
const languages=Object.freeze({
  ko:'한국어',en:'English',ja:'日本語',eu:'Euskara',fi:'Suomi',hu:'Magyar',
  kk:'Қазақша',kn:'ಕನ್ನಡ',ky:'Кыргызча',mn:'Монгол хэл',qu:'Runasimi (Chanka)',
  'qu-ancash':'Runasimi (Áncash)','qu-collao':'Runasimi (Collao)',
  ta:'தமிழ்',te:'తెలుగు',tr:'Türkçe',uz:"Oʻzbekcha"
});
export const LANGUAGE_COVERAGE_AREAS=Object.freeze(['execution','standard','diagnostics','screen','course','extensions']);
export const LANGUAGE_COVERAGE_STATES=Object.freeze(['providedScope','notProvided','inProgress','notVerified','originalOnly']);
// Source execution is only the verified scope of the frozen v1.2.1 runtime.
// Standard/extension entries require a compatible product supply. They must
// not be inferred from website language, name forms or the existence of a UI key.
const entries=Object.fromEntries(Object.keys(languages).map(lang=>[lang,Object.freeze({
  execution:lang==='ko'||lang==='ja'?'providedScope':'notProvided',
  standard:'notVerified',
  diagnostics:'originalOnly',
  screen:lang==='ko'?'providedScope':lang==='en'||lang==='ja'?'inProgress':'notProvided',
  course:lang==='ko'?'providedScope':'notProvided',
  extensions:'notVerified'
})]));
export const LANGUAGE_COVERAGE=Object.freeze(entries);

export function installLanguageCoverage(root,text){
  const panel=root.querySelector('.display-language-panel');
  if(!panel)return null;
  const details=root.createElement('details');details.dataset.testid='display-language-coverage';
  const title=root.createElement('summary');
  const label=root.createElement('label'),caption=root.createElement('span'),select=root.createElement('select');
  select.dataset.testid='coverage-language';label.append(caption,select);
  const tags={qu:'quy','qu-collao':'quz','qu-ancash':'qu-x-ancash'};
  for(const [lang,name] of Object.entries(languages)){
    const option=root.createElement('option');option.value=lang;option.lang=tags[lang]??lang;option.textContent=name;select.append(option);
  }
  const description=root.createElement('p');
  const list=root.createElement('dl');list.dataset.testid='language-coverage-rows';
  details.append(title,label,description,list);panel.append(details);
  let displayLocale='ko',lastHome=null;
  const paintRows=()=>{
    const record=LANGUAGE_COVERAGE[select.value];if(!record)return;
    list.replaceChildren();
    for(const area of LANGUAGE_COVERAGE_AREAS){
      const dt=root.createElement('dt'),dd=root.createElement('dd');
      dt.textContent=text('coverage.'+area,{},displayLocale);
      dd.dataset.coverageArea=area;dd.dataset.coverageState=record[area];
      dd.textContent=text('coverage.'+record[area],{},displayLocale);
      list.append(dt,dd);
    }
  };
  select.addEventListener('change',paintRows);
  return {paint(locale,homeLocale){
    displayLocale=locale;
    if(lastHome!==homeLocale&&Object.hasOwn(languages,homeLocale)){select.value=homeLocale;lastHome=homeLocale;}
    title.textContent=text('coverage.title',{},locale);
    caption.textContent=text('coverage.language',{},locale);
    select.setAttribute('aria-label',text('coverage.language',{},locale));
    description.textContent=text('coverage.boundary',{},locale);
    paintRows();
  }};
}
