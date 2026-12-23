function bindExampleTabs(section, afterSelect = () => {}) {
  const panels = Array.from(section.querySelectorAll(':scope > [data-example-panel]'));
  if (panels.length < 2 || panels.some(panel => !panel.id || !panel.dataset.examplePanel)) return;

  const tabList = document.createElement('div');
  tabList.className = section.dataset.exampleTabs === 'languages'
    ? 'example-tab-list example-language-tab-list'
    : 'example-tab-list';
  tabList.setAttribute('role', 'tablist');
  const labelId = section.getAttribute('aria-labelledby');
  if (labelId) tabList.setAttribute('aria-labelledby', labelId);
  else tabList.setAttribute('aria-label', section.getAttribute('aria-label'));

  const tabs = panels.map(panel => {
    const tab = document.createElement('button');
    tab.type = 'button';
    tab.id = `${panel.id}-tab`;
    tab.textContent = panel.dataset.examplePanel;
    tab.setAttribute('role', 'tab');
    tab.setAttribute('aria-controls', panel.id);
    panel.setAttribute('role', 'tabpanel');
    panel.setAttribute('aria-labelledby', tab.id);
    panel.tabIndex = 0;
    tabList.append(tab);
    return tab;
  });

  function select(index, focus = false) {
    tabs.forEach((tab, current) => {
      const selected = current === index;
      tab.setAttribute('aria-selected', String(selected));
      tab.tabIndex = selected ? 0 : -1;
      panels[current].hidden = !selected;
    });
    if (focus) tabs[index].focus();
  }

  function activate(index, focus) {
    select(index, focus);
    afterSelect(index);
  }

  tabs.forEach((tab, index) => {
    tab.addEventListener('click', () => activate(index, false));
    tab.addEventListener('keydown', event => {
      const destinations = {
        ArrowLeft: (index + tabs.length - 1) % tabs.length,
        ArrowRight: (index + 1) % tabs.length,
        Home: 0,
        End: tabs.length - 1,
      };
      if (!Object.hasOwn(destinations, event.key)) return;
      event.preventDefault();
      activate(destinations[event.key], true);
    });
  });

  if (section.dataset.exampleTabs === 'languages') panels[0].before(tabList);
  else section.prepend(tabList);
  select(0);
  return select;
}

for (const group of document.querySelectorAll('[data-example-tabs="languages"]')) {
  bindExampleTabs(group);
  const subjectGroups = group.querySelectorAll(':scope > [data-example-panel] > [data-example-tabs="subjects"]');
  const selectSubject = [];
  for (const section of subjectGroups) {
    if (section.hasAttribute('data-independent-subjects')) {
      bindExampleTabs(section);
    } else {
      selectSubject.push(bindExampleTabs(section, index => {
        for (const select of selectSubject) select?.(index);
      }));
    }
  }
}

for (const group of document.querySelectorAll('[data-example-tabs="representative"]')) {
  bindExampleTabs(group);
}

const languageMenuLink = document.querySelector('.language-scope a[href="#landing-language-menu"]');
const languageMenu = document.getElementById('landing-language-menu');
if (languageMenuLink && languageMenu) {
  languageMenuLink.addEventListener('click', event => {
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    languageMenu.open = true;
    languageMenu.querySelector('summary').focus();
  });
}
