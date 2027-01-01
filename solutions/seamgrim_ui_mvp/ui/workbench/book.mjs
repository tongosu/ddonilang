import {offerUpgrade} from './legacy_upgrade.mjs';
import {beginnerBooks,beginnerNotice} from './beginner_books.mjs';
import {courseId} from './book_store.mjs';
import {warmBookEngine} from '../runtime_asset_urls.mjs';
import {bookText} from './book_text.mjs';
import {prepareArrows} from './drop_play.mjs';
import {openSubject,openCourse,addBook,openFirstBook,newBook,bookMode,readBook,movePage,savePage,validateImage} from './book_store.mjs';
import {readShelfWork} from './web_shelf_store.mjs';
import {bookLocale,bookWords} from './book_words.mjs';
const params=new URLSearchParams(location.search);
const lang=bookLocale(params.get('ui'));
document.documentElement.lang=lang;
const word=bookWords(lang);
if(lang==='en')document.title='Ddonilang notebook';
if(lang==='ja')document.title='トニランのノート';
const back=document.querySelector('#back');
back.textContent=word.shelf;
back.href='./web_shelf.html?ui='+lang;
const heading=document.querySelector('h1');
heading.textContent=word.order;
const list=document.querySelector('#pages');
try{
 if(params.has('subject')){
   const item=await openSubject(params.get('subject'));
   location.replace('./book.html?'+new URLSearchParams({notebook:item.id,ui:lang}));
 }else if(params.get('first-course')==='1'){
   const item=await openFirstBook(lang);
   location.replace('./book.html?'+new URLSearchParams({notebook:item.id,ui:lang}));
 }else if(params.has('course')){
   const course=await openCourse(params.get('course'));
   location.replace('./book.html?'+new URLSearchParams({notebook:course.id,ui:lang}));
 }else if(params.has('new')){
   const item=await (bookMode()?newBook(word.newBook):addBook({꼴:'셈그림 공책',이름:word.newBook,쪽들:[]}));
   location.replace('./book.html?'+new URLSearchParams({notebook:item.id,ui:lang}));
 }else if(params.has('notebook')){
   const item=await readBook(params.get('notebook'));
   if(!item)throw Error('missing');
   heading.textContent=item.book.이름;
   if(!params.has('page')&&!params.has('read')){
     const initial=JSON.stringify(item.book);
     await offerUpgrade({anchor:heading,lang,pages:item.book.쪽들,
       still:()=>heading.isConnected&&JSON.stringify(item.book)===initial,
       open:async (pages,status)=>{
         const current=await readBook(item.id);
         if(!current||JSON.stringify(current.book)!==initial)throw Error('changed');
         const copy=await addBook({...item.book,이름:status+' · '+item.book.이름,쪽들:pages});
         location.assign('./book.html?'+new URLSearchParams({notebook:copy.id,ui:lang}));
       }
     });
   }
   const trial=beginnerBooks(lang).find(entry=>courseId(entry.name)===item.id);
   if(trial){
     const note=document.createElement('p');
     note.textContent=beginnerNotice(lang);note.style.cssText='flex-basis:100%;min-width:0;overflow-wrap:anywhere';
     heading.after(note);
   }
   const readingText=item.book.쪽들.flatMap(page=>[page.이름,page.설명,page.글쪽?page.글:'']).join(' ').replace(/`[^`\n]+`/gu,' ');
   if(item.id==='course:v18:초급01장' && lang!=='ko' && /[가-힣]/u.test(readingText)){
     const note=document.createElement('p');
     note.textContent=word.firstBookLanguage;note.style.minWidth='0';note.style.maxWidth='100%';note.style.overflowWrap='anywhere';note.style.flexBasis='100%';
     heading.after(note);
   }
   if(params.has('page')){
     const index=Number(params.get('page')),page=item.book.쪽들[index];
     if(!Number.isInteger(index)||!page||Object.hasOwn(page,'구분'))throw Error('page');
     document.body.classList.toggle('japanese-source', /^#!日本語(?:\r?\n|$)/u.test(page.글));
     const {displayBook}=await import('./book_read.mjs');
     back.textContent=word.order;
     back.href='./book.html?'+new URLSearchParams({notebook:item.id,ui:lang});
     const nav=document.createElement('nav');
     const links=item.book.쪽들.map((p,i)=>Object.hasOwn(p,'구분')?null:i).filter(i=>i!==null);
     const pos=links.indexOf(index);
     const go=(n,label)=>{
       const link=document.createElement('a');
       link.textContent=n<index?'‹ '+label:label+' ›';link.style.fontSize='16px';
       link.setAttribute('aria-label',label);link.title=label;
       link.href='./book.html?'+new URLSearchParams({ui:lang,notebook:item.id,page:n});
       nav.append(link);
     };
     if(pos>0)go(links[pos-1],word.previous);
     nav.append(document.createTextNode((pos+1)+' / '+links.length));
     if(pos+1<links.length)go(links[pos+1],word.next);
     heading.textContent=page.이름||word.newPage;
     back.textContent='‹ '+word.order+' · '+item.book.이름;
     back.title=word.order;back.href+='#page-'+index;
     document.querySelector('header').append(nav);
     list.classList.add('book-single');
     const editor=document.createElement('textarea'),status=document.createElement('span');
     const fields=document.createElement('div');
     if(page.설명){
       const description=bookText(page.설명, page.이름);
       const details=document.createElement('details');
       const summary=document.createElement('summary');
       summary.textContent=word.description;
       details.append(summary,description);fields.append(details);
     }
     editor.value=page.글;
     editor.setAttribute('aria-label',page.이름||word.newPage);
     editor.rows=page.글쪽?8:Math.min(18,Math.max(5,page.글.split('\n').length+1));
     const save=document.createElement('button');
     save.textContent=word.pageSave;save.disabled=true;save.hidden=true;
     status.setAttribute('role','status');status.id='st';
     document.querySelector('header').append(save,status);
     status.textContent=word.pageSaved;
     const copy=document.createElement('button');
     copy.textContent=word.copyText;copy.hidden=true;
     copy.onclick=async()=>{
       const value=editor.value;
       try{
         await navigator.clipboard.writeText(value);
         if(editor.value===value)status.textContent=word.copied;
       }catch{
         editor.focus();editor.select();status.textContent=word.selectedText;
       }
     };
     document.querySelector('header').append(copy);
     let saved=page.글,revision=item.revision??0;
     const dirty=()=>editor.value!==saved;
     const leave=event=>{if(dirty()){event.preventDefault();event.returnValue=true}};
     window.addEventListener('beforeunload',leave);
     save.onclick=async()=>{
       const held=document.activeElement===save;
       save.disabled=true;
       copy.hidden=true;
       const value=editor.value;
       try{
         revision=await savePage(item.id,revision,index,{...page,글:value});
         saved=value;keepTabPage();
         status.textContent=dirty()?word.unsaved:word.pageSaved;
       status.classList.toggle("no",dirty());
       }catch(error){
         status.textContent=error.message==='changed'?word.otherSaved:
           error.message==='size'?word.tooLarge:
           error.name==='QuotaExceededError'?word.noSpace:word.failed;
         copy.hidden=false;
       }
       finally{
         save.disabled=!dirty();save.hidden=!dirty();status.classList.toggle("no",dirty());
         // 저장한 단추는 숨는다. 글 칸으로 보내면 손전화에서 글쇠판이 올라온다.
         if(held&&(document.activeElement===save||document.activeElement===document.body))(save.hidden?more:save).focus({preventScroll:true});
       }
     };
     const output=document.createElement('section');
     output.setAttribute('aria-live','polite');
     const run=document.createElement('button');
     run.textContent=word.run;run.id="go";
     let downloading=null,received=null,lastUpdate=-Infinity;
     const totalMB=20911935/1000000;
     const progress=bytes=>{
       const now=performance.now();
       if(now-lastUpdate<1000)return;
       lastUpdate=now;
       const n=(Math.floor(bytes/100000)/10).toFixed(1),total=totalMB.toFixed(1);
       const message={
         ko:'실행기를 처음 한 번만 받아요. '+total+'MB 가운데 '+n+'MB 받았어요.',
         en:'One-time engine download: '+n+' MB of '+total+' MB received.',
         ja:'実行エンジンは初回のみダウンロードします。'+total+'MB中'+n+'MB受信しました。'
       }[lang];
       if(!output.firstChild||output.dataset.loading==='1'){
         output.dataset.loading='1';output.textContent=message;
       }
     };
     const loading=()=>{
       if(!downloading)downloading=warmBookEngine(bytes=>{
         received=bytes;progress(bytes);
       }).finally(()=>{downloading=null;received=null});
       return downloading;
     };
     const warmAfterPaint=()=>requestAnimationFrame(()=>requestAnimationFrame(()=>{
       if(!run.disabled&&!navigator.connection?.saveData)loading().then(()=>{
         if(!run.disabled&&output.dataset.loading==='1'){delete output.dataset.loading;output.replaceChildren()}
       },()=>{if(!run.disabled)output.textContent=word.error});
     }));
     let token=0;
     const tabKey='sg-tab-book:'+item.id+':'+index;
     const keepTabPage=()=>{
       try{if(dirty())sessionStorage.setItem(tabKey,JSON.stringify({revision,saved,text:editor.value}));
       else sessionStorage.removeItem(tabKey);}catch{}
     };
     let composingText=null;
     const interruptedKey=tabKey+':interrupted';
     const leaveComposition=()=>{
       if(composingText===null)return;
       const confirmed=composingText;
       composingText=null;
       if(editor.value!==confirmed)editor.value=confirmed;
       if(confirmed===saved)return;
       // sessionStorage disappears with a closed tab. Offer the confirmed text on reopening only.
       try{
         const draft=JSON.stringify({revision,saved,text:confirmed});
         const prior=localStorage.getItem(interruptedKey);
         if(!prior||prior===draft)localStorage.setItem(interruptedKey,draft);
       }catch{}
     };
     window.addEventListener('beforeunload',leaveComposition,{capture:true});
     window.addEventListener('pagehide',leaveComposition,{capture:true});
     document.addEventListener('pointerdown',event=>{
       if(event.target.closest?.('#pages a,#back,[href*="page="]'))leaveComposition();
     },true);
     editor.addEventListener('compositionstart',()=>{composingText=editor.value});
     editor.addEventListener('beforeinput',event=>{
       if(composingText!==null&&event.inputType==='insertLineBreak'&&event.cancelable)event.preventDefault();
     });
     editor.addEventListener('compositionend',()=>{
       const original=composingText;
       composingText=null;
       if(original!==null&&editor.value!==original)keepTabPage();
     });
     editor.addEventListener('input',()=>{if(composingText===null)keepTabPage()});
     editor.oninput=()=>{
       save.disabled=!dirty();save.hidden=!dirty();
       copy.hidden=true;
       status.textContent=dirty()?word.unsaved:word.pageSaved;
       status.classList.toggle("no",dirty());
       token++;
       output.querySelector("[data-book-play]")?.stopPlay();
       delete output.dataset.loading;output.replaceChildren();
       run.disabled=false;
     };
     if(!page.글쪽){
       try{
         const reload=performance.getEntriesByType('navigation')[0]?.type==='reload';
         const pending=localStorage.getItem(interruptedKey);
         const draft=JSON.parse((reload&&sessionStorage.getItem(tabKey))||pending);
         if(draft&&draft.revision===revision&&draft.saved===saved&&typeof draft.text==='string'&&!page.글쪽){
           const apply=()=>{
             if(dirty())return;
             editor.value=draft.text;
             editor.oninput();
             keepTabPage();
             if(pending&&pending===JSON.stringify(draft)&&localStorage.getItem(interruptedKey)===pending)
               localStorage.removeItem(interruptedKey);
           };
           if('B'==='A')apply();
           else{
             status.textContent=({ko:'쓰던 글이 있어요 · 이어서 하기',en:'Unfinished edit · Continue',ja:'編集中の原文があります · 続ける'})[lang];
             status.tabIndex=0;status.setAttribute('role','link');
             const resume=()=>{status.removeAttribute('tabindex');status.setAttribute('role','status');status.onclick=status.onkeydown=null;apply();};
             status.onclick=resume;status.onkeydown=e=>{if(e.key==='Enter'){e.preventDefault();resume();}};
           }
         }
       }catch{}
     }
     let editText;
     if(page.글쪽){
       editor.style.fieldSizing='content';
       editor.style.minHeight='8lh';
       fields.append(editor);
       if(page.글.trim()){
         const reading=document.createElement('article');
         reading.append(bookText(page.글,page.이름));
         editor.hidden=true;
         fields.append(reading);
         const edit=document.createElement('button');
         edit.type='button';
         edit.textContent=({ko:'글 고치기',en:'Edit text',ja:'文章を編集'})[lang];
         edit.onclick=()=>{
           menu.open=false;
           edit.hidden=true;
           reading.hidden=true;
           editor.hidden=false;
           editor.focus();
         };
         editText=edit;
         edit.style.minHeight='44px';
         edit.style.marginTop='44px';
         edit.style.whiteSpace='nowrap';
         edit.style.cursor='pointer';
       }
     }
     else{
       const outer=document.createElement('div'),inner=document.createElement('div');
       const numbers=document.createElement('pre'),paint=document.createElement('pre');
       outer.id='f';inner.id='in';numbers.className='lines';paint.id='o';
       numbers.setAttribute('aria-hidden','true');paint.setAttribute('aria-hidden','true');
       const narrow=matchMedia('(max-width:600px)');
       editor.spellcheck=false;
       const alignNumbers=()=>{
         if(!narrow.matches)return;
         const heights=Array.from(paint.children,line=>line.getBoundingClientRect().height);
         heights.forEach((height,i)=>{numbers.children[i].style.height=height+'px'});
       };
       const color=()=>{
         const lines=editor.value.split('\n');
         editor.wrap=narrow.matches?'soft':'off';
         numbers.replaceChildren();
         paint.replaceChildren();
         lines.forEach((line,i)=>{
           const number=document.createElement('span');
           number.textContent=String(i+1);
           numbers.append(number);
           const row=document.createElement('span');
           const tokens=line.matchAll(/\/\/[^\n]*|"(?:\\.|[^"\\])*"|[\p{L}_][\p{L}\p{N}_]*|\d+(?:\.\d+)?/gu);
           let at=0;
           for(const m of tokens){
             row.append(line.slice(at,m.index));
             const span=document.createElement('span');
             span.className=m[0].startsWith('//')?'c':m[0].startsWith('"')?'quote':/^\d/.test(m[0])?'num':'word';
             span.textContent=m[0];row.append(span);at=m.index+m[0].length;
           }
           row.append(line.slice(at));
           paint.append(row);
         });
         inner.style.setProperty('--gutter',numbers.offsetWidth+'px');
         alignNumbers();
       };
       inner.append(numbers,paint,editor);outer.append(inner);fields.append(outer);
       editor.addEventListener('input',color);color();

       narrow.addEventListener('change',color);
       new ResizeObserver(alignNumbers).observe(paint);
       requestAnimationFrame(color);
     }
     list.append(fields);
     const menu=document.createElement('details'),more=document.createElement('summary');
     menu.id='mo';more.textContent='⋯';more.setAttribute('aria-label',word.more);
     menu.append(more);
     const toRead=document.createElement('a');
     toRead.href='./book.html?'+new URLSearchParams({notebook:item.id,read:'1',ui:lang});
     toRead.textContent=word.read;
     if(editText)menu.append(editText);
     menu.append(toRead);
     if(!page.글쪽){
       const desk=document.createElement('button');
       desk.type='button';
       desk.textContent=({ko:'작업대에서 열기',ja:'作業台で開く',en:'Open in workbench'})[lang];
       desk.onclick=()=>{
         try{
           const id=crypto.randomUUID();
           sessionStorage.setItem('sg-book-draft:'+id,JSON.stringify({source:editor.value,title:page.이름}));
           location.assign('./index.html?'+new URLSearchParams({browse:'1',ui:lang,bookDraft:id}));
         }catch{status.textContent=word.error;}
       };
       // Keep the existing read link and the new action in the same tab order.
       toRead.style.position='static';
       menu.append(desk);
       if(matchMedia('(pointer:coarse)').matches){
         for(const symbol of [':=','<-']){
           const insert=document.createElement('button');
           insert.type='button';insert.textContent=symbol;
           insert.setAttribute('aria-label',({ko:'입력 ',ja:'入力 ',en:'Insert '})[lang]+symbol);
           insert.addEventListener('click',()=>{
             if(editor.disabled||editor.readOnly)return;
             const from=editor.selectionStart,to=editor.selectionEnd;
             editor.setRangeText(symbol,from,to,'end');
             editor.dispatchEvent(new Event('input',{bubbles:true}));
             menu.open=false;editor.focus({preventScroll:true});
             editor.scrollIntoView({block:'nearest'});
           });
           menu.append(insert);
         }
       }
     }
     document.querySelector('header').append(menu);
     if(!page.글쪽){
       run.onclick=async()=>{
         const current=++token,held=document.activeElement===run;
         const pending=prepareArrows(editor.value,run);
         run.disabled=true;
         const view=document.createElement('div');
         output.querySelector("[data-book-play]")?.stopPlay();
         output.dataset.loading='1';
         try{
           if(received!==null)progress(received);
           await loading();
           if(current!==token)return;
           delete output.dataset.loading;
           output.replaceChildren(view);
           await displayBook({쪽들:[{...page,글:editor.value}]},view,word);
           const duplicate=view.querySelector('article>h2');
           if(duplicate)duplicate.hidden=true;
           // The page's explicit Run also starts its input play, not merely the controls.
           if(current===token){
             const play=view.querySelector('[data-book-play]');
             if(play){run.textContent=word.again;await play.startPlay(pending)}
             else run.textContent=word.run;
             if(!play&&matchMedia('(pointer:coarse)').matches){
               const viewport=window.visualViewport;
               const bottom=(viewport?.offsetTop??0)+(viewport?.height??innerHeight);
               if(view.getBoundingClientRect().bottom>bottom)run.scrollIntoView({block:'start',behavior:'instant'});
             }
           }
         }
         catch{if(current===token){delete output.dataset.loading;output.textContent=word.error}}
         finally{pending?.stop();if(current===token){
           run.disabled=false;
           if(held&&document.activeElement===document.body)run.focus({preventScroll:true});
         }}
       };
       fields.append(run);
     }else{
       for(const [name,url] of Object.entries(page.그림들??{})){
         const image=document.createElement('img');image.alt=name;image.src=url;fields.append(image);
       }
     }
     if(!page.글쪽){list.append(output);warmAfterPaint()}
   }else if(params.has('read')){
     document.body.classList.add('책이다');
     back.textContent=word.order;
     back.href='./book.html?'+new URLSearchParams({notebook:item.id,ui:lang});
     const {displayBook}=await import('./book_read.mjs');
     await displayBook(item.book,list,word);
   }else{
   const read=document.createElement('a');
   read.textContent=word.read;
   read.href='./book.html?'+new URLSearchParams({notebook:item.id,ui:lang,read:'1'});
   let moving=false;
   const change=async(index,to)=>{
     if(moving||to<0||to>=item.book.쪽들.length||index===to)return;
     moving=true;
     try{
       await movePage(item.id,item.revision??0,index,to);
       location.replace(location.href.split('#')[0]+'#page-'+to);
       location.reload();
     }catch{moving=false;heading.textContent=word.failed}
   };
   let number=0;
   for(const [index,page] of item.book.쪽들.entries()){
     const row=document.createElement('p');
     row.textContent=Object.hasOwn(page,'구분')?page.구분:page.이름||word.newPage;
     row.dataset.kind=Object.hasOwn(page,'구분')?'section':page.글쪽?'text':'source';
     const open=document.createElement('a');
     open.textContent=row.textContent;
     if(row.dataset.kind!=='section'){
       open.href='./book.html?'+new URLSearchParams({ui:lang,notebook:item.id,page:index});
       const order=document.createElement('span');
       order.className='page-number';order.textContent=String(++number);
       row.replaceChildren(order,open);
       const short=page.설명?.trim()||page.글.split('\n').find(line=>line.trim()&&!line.startsWith('#'))?.trim()||'';
       if(short){
         const desc=document.createElement('small');
         const plain=short.replace(/`([^`\n]+)`|\*\*([^*\n]+)\*\*/gu,(_,code,bold)=>code??bold);
         desc.textContent=plain.length>62?plain.slice(0,61)+'…':plain;
         row.append(desc);
       }
     }
     row.id='page-'+index;
     const handle=document.createElement('button');
     handle.textContent='⠿';
     handle.className='handle';
     handle.setAttribute('aria-label',open.textContent+' · '+word.move);
     handle.onkeydown=e=>{
       if(e.key!=='ArrowUp'&&e.key!=='ArrowDown')return;
       e.preventDefault();
       change(index,index+(e.key==='ArrowUp'?-1:1));
     };
     handle.onpointerdown=e=>{if(e.button===0)handle.setPointerCapture(e.pointerId)};
     handle.onpointerup=e=>{
       if(!handle.hasPointerCapture(e.pointerId))return;
       const target=document.elementFromPoint(e.clientX,e.clientY)?.closest('[data-kind]');
       if(target)change(index,Number(target.id.slice(5)));
     };
     row.prepend(handle);
     list.append(row);
     if(location.hash==='#'+row.id)handle.focus();
   }
   const add=document.createElement('button');
   add.textContent=word.newPage;
   add.style.minHeight='44px';
   add.onclick=()=>{
     const source=document.createElement('a');
     source.textContent=word.code;
     source.href='./index.html?'+new URLSearchParams({ui:lang,newPage:item.id});
     const text=document.createElement('button');
     text.textContent=word.text;
     text.onclick=()=>{
       const editor=document.createElement('textarea');
       editor.setAttribute('aria-label',word.text);
       const save=document.createElement('button');
       save.textContent=word.save;
       const file=document.createElement('input');
       file.type='file';file.accept='image/png,image/jpeg';
       file.setAttribute('aria-label',word.picture);
       const picture=document.createElement('img');
       picture.hidden=true;
       let image=null;
       file.onchange=async()=>{
         image=null;picture.hidden=true;save.disabled=true;
         try{
           const selected=file.files[0];
           if(!selected||selected.size>750000)throw Error('image');
           const src=await new Promise((resolve,reject)=>{
             const reader=new FileReader();
             reader.onload=()=>resolve(reader.result);reader.onerror=reject;
             reader.readAsDataURL(selected);
           });
           image=await validateImage(src);
           picture.src=image;picture.alt=word.picture;picture.hidden=false;
           save.disabled=false;
         }catch{heading.textContent=word.failed}
       };
       save.onclick=async()=>{
         if(save.disabled)return;
         save.disabled=true;
         editor.disabled=true;
         file.disabled=true;
         try{
           await savePage(item.id,item.revision??0,item.book.쪽들.length,{이름:word.text,글:editor.value,글쪽:true,...(image?{그림들:{그림1:image}}:{})});
           location.reload();
         }catch{
           heading.textContent=word.failed;
           editor.disabled=false;
           file.disabled=false;
           save.disabled=false;
           editor.focus();
         }
       };
       text.replaceWith(editor,file,picture,save);
       source.remove();
       editor.focus();
     };
     add.replaceWith(text,source);
     source.focus();
   };
   list.append(read);
   list.append(add);
   const file=document.createElement('a');
   file.textContent=word.download;
   file.download=item.book.이름+'.공책';
   file.href=URL.createObjectURL(new Blob([JSON.stringify(item.book)],{type:'application/json'}));
   window.addEventListener('pagehide',()=>URL.revokeObjectURL(file.href),{once:true});
   list.append(document.createElement('br'),file);
   }
 }else{

 const row=await readShelfWork(params.get('work'));
 if(!row)throw Error();
 const open=document.createElement('a');
 open.textContent=row.name;
 open.href='./index.html?'+new URLSearchParams({shelf:row.id,book:row.id,ui:lang});
 list.append(open);
 open.focus();
 }
}catch{list.textContent=word.missing}
