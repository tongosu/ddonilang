import { rememberShelfRow } from './shelf_memory.mjs';
import {savePage} from './book_store.mjs';
import { keepShelfWork } from './web_shelf_store.mjs';
import { bookLocale, bookWords } from './book_words.mjs';
export function mountBookPage({id,editor,read,isCurrent,saved,bookId,index,revision}){
 const query=new URLSearchParams(location.search);
 const lang=bookLocale(query.get('ui'));
 const word=bookWords(lang);
 const panel=document.querySelector('[data-testid="bogae-panel"]');
 panel.style.minWidth='0';
 const result=panel.querySelector('[data-testid="bogae-text-output"]');
 if(result){result.style.maxWidth='100%';result.style.overflowX='auto'}
 const bar=document.createElement('div');
 const back=document.createElement('a'),save=document.createElement('button'),status=document.createElement('span');
 back.textContent=word.order;
 back.href='./book.html?'+new URLSearchParams(bookId?{notebook:bookId,ui:lang}:{work:query.get('book'),ui:lang});
 save.textContent=word.save;
 save.type='button';
 status.setAttribute('role','status');
 bar.style.cssText='display:flex;flex-wrap:wrap;align-items:center;gap:12px';
 save.style.minHeight='44px';
 bar.append(back,save,status);
 editor.closest('.source-editor-shell').before(bar);
 let pageStatus;
 if(bookId){
   const menu=document.querySelector('[data-testid="save-menu"]');
   const summary=document.querySelector('.sg-save-summary');
   const more=document.querySelector('[data-testid="project-more-menu"] .project-more-actions');
   const history=document.querySelector('[data-testid="cleanup-history-group"]');
   const picture=document.querySelector('[data-testid="png-product-host"]');
   const exportPage=menu?.querySelector('[data-testid="portable-project-export"]');
   if(more&&exportPage){
     const parent=exportPage.parentNode, next=exportPage.nextSibling;
     more.append(exportPage);
     const restore=()=>{
       if(isCurrent(id))return;
       parent.insertBefore(exportPage,next?.parentNode===parent?next:null);
       document.removeEventListener('ddn-project-changed',restore);
     };
     document.addEventListener('ddn-project-changed',restore);
   }
   if(more&&history)more.append(history);
   if(more&&picture)more.append(picture);
   if(menu){
     menu.style.display='none';
     menu.before(save);
     save.textContent=word.pageSave;
     save.dataset.sgButton='secondary';
   }
   if(summary){
     pageStatus=document.createElement('span');
     pageStatus.setAttribute('role','status');
     pageStatus.style.cssText='white-space:nowrap;min-width:max-content;font-size:.875rem';
     pageStatus.textContent=word.pageDirty;
     summary.style.display='none';
     summary.after(pageStatus);
   }
 }
 editor.addEventListener('input',()=>{
   status.replaceChildren();
   if(pageStatus)pageStatus.textContent=word.pageDirty;
 });
 save.onclick=async()=>{
   save.disabled=true;
   let reason=word.pageSaveFailed;
   try{
     const work=await read('book');
     if(!isCurrent(work.projectId)||(!bookId&&work.projectId!==id)){reason=word.pageChanged;throw Error()}
     if(work.missing.length||(work.lock.present&&!work.lock.matched)){reason=word.pageFiles;throw Error()}
     const row=bookId?null:(await keepShelfWork(work.title,work)).row;
     if(row)rememberShelfRow(id,row);
     if(bookId){
       if(work.files.length!==1){reason=word.pageFiles;throw Error()}
       revision=await savePage(bookId,revision,index,{이름:work.title,글:work.files[0].source,글쪽:false});saved?.();
     }
     if(!isCurrent(work.projectId)||(await read('book')).stamp!==work.stamp){reason=word.pageChanged;throw Error()}
     const link=document.createElement('a');
     link.textContent=word.saved;
     link.href='./book.html?'+new URLSearchParams(bookId?{notebook:bookId,ui:lang}:{work:row.id,ui:lang});
     status.replaceChildren(link);
     if(pageStatus)pageStatus.textContent=word.pageSaved;
   }catch(error){
     if(error?.message==='changed')reason=word.pageRevision;
     status.textContent=reason;
     if(pageStatus){pageStatus.style.whiteSpace='normal';pageStatus.style.minWidth='0';pageStatus.textContent=reason}
   }
   finally{save.disabled=false}
 };
}
