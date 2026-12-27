import './display_locale_entry.js';
import { startRuntimePrefetch } from './runtime_prefetch.mjs';

requestAnimationFrame(() => { void startRuntimePrefetch(); });
performance.mark('seamgrim:module-request');
await import('./workbench.js');
