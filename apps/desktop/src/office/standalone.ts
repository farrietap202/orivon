// Entry for the Android app: builds a single IIFE (assets/office/office.js) so the WebView can
// load it from file:// without module/CORS issues. Data is pushed in by Kotlin.
import { IsoOffice, Lang, OfficeSnapshot } from './isoOffice';

// Report errors to the host (Android shows them) and draw them on screen instead of a blank page.
function showError(msg: string) {
  (window as any).OrivonBridge?.onError?.(msg);
  let el = document.getElementById('office-error');
  if (!el) {
    el = document.createElement('div');
    el.id = 'office-error';
    el.style.cssText = 'position:fixed;left:8px;right:8px;bottom:8px;padding:10px;background:#7f1d1d;color:#fff;font:13px sans-serif;border-radius:8px;z-index:9';
    document.body.appendChild(el);
  }
  el.textContent = 'Oficina: ' + msg;
}
window.addEventListener('error', (e) => showError(e.message));
window.addEventListener('unhandledrejection', (e: any) => showError(String(e.reason?.message || e.reason)));

// Older Android WebViews lack CanvasRenderingContext2D.roundRect.
const proto = CanvasRenderingContext2D.prototype as any;
if (!proto.roundRect) {
  proto.roundRect = function (x: number, y: number, w: number, h: number, r: number) {
    const rr = Math.min(Number(r) || 0, w / 2, h / 2);
    this.moveTo(x + rr, y);
    this.arcTo(x + w, y, x + w, y + h, rr);
    this.arcTo(x + w, y + h, x, y + h, rr);
    this.arcTo(x, y + h, x, y, rr);
    this.arcTo(x, y, x + w, y, rr);
    this.closePath();
  };
}

const params = new URLSearchParams(location.search);
const root = document.getElementById('office') as HTMLElement;
let office: IsoOffice;
try {
  office = new IsoOffice(root, {
    lang: (params.get('lang') as Lang) || 'es',
    compact: true,
    onDrawn: (info) => (window as any).OrivonBridge?.onDrawn?.(info),
    onSelectAgent: (id) => (window as any).OrivonBridge?.onSelect?.(id ?? ''),
  });
  office.start();
} catch (e: any) {
  showError(String(e?.message || e));
  throw e;
}

window.addEventListener('resize', () => office.refit());

(window as any).orivonOffice = {
  update(snap: OfficeSnapshot | string) {
    try {
      office.setData(typeof snap === 'string' ? JSON.parse(snap) : snap);
    } catch (e: any) {
      showError(String(e?.message || e));
    }
  },
  setLang(l: Lang) {
    office.setLang(l);
  },
};
