import {warmBookEngine} from '../runtime_asset_urls.mjs';
if(navigator.locks&&globalThis.caches){
  void navigator.locks.request('seamgrim-engine-warm',()=>warmBookEngine(()=>{})).catch(()=>{});
}
import './display_locale_entry.js';
import { startRuntimePrefetch } from './runtime_prefetch.mjs';

requestAnimationFrame(() => { void startRuntimePrefetch(); });
performance.mark('seamgrim:module-request');
await import('./workbench.js');
