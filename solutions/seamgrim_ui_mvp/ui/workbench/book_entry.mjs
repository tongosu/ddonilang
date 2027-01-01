import {beginnerNotice} from './beginner_books.mjs';
import {bookLocale,bookWords} from './book_words.mjs';
const link=document.querySelector('#new-book');
const entry=document.querySelector('#first-course-entry');
entry.after(link);
const update=()=>{
 const lang=document.documentElement.dataset.displayLocale??document.documentElement.lang;
 const locale=bookLocale(lang);
 const word=bookWords(locale);
 const first=entry.querySelector('button');
 first.textContent=word.first;
 first.title=beginnerNotice(locale);
 first.onclick=()=>location.assign('./book.html?'+new URLSearchParams({'first-course':'1',ui:locale}));
 link.textContent=word.newBook;
 link.href='./book.html?new=1&ui='+locale;
};
update();
document.addEventListener('ddn-display-locale-change',update);
