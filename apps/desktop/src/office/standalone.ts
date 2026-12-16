// Entry for the Android app: builds a single IIFE (assets/office/office.js) so the WebView can
// load it from file:// without module/CORS issues. Data is pushed in by Kotlin.
import { IsoOffice, Lang, OfficeSnapshot } from './isoOffice';

const params = new URLSearchParams(location.search);
const root = document.getElementById('office') as HTMLElement;
const office = new IsoOffice(root, {
  lang: (params.get('lang') as Lang) || 'es',
  compact: true,
  onSelectAgent: (id) => (window as any).OrivonBridge?.onSelect?.(id ?? ''),
});
office.start();

(window as any).orivonOffice = {
  update(snap: OfficeSnapshot | string) {
    office.setData(typeof snap === 'string' ? JSON.parse(snap) : snap);
  },
  setLang(l: Lang) {
    office.setLang(l);
  },
};
