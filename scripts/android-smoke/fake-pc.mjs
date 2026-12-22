// Pretends to be the Orivon PC for the Android smoke test: serves recorded API answers.
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const dir = path.join(path.dirname(fileURLToPath(import.meta.url)), 'fixtures');
http
  .createServer((req, res) => {
    const name = req.url.split('?')[0].replace('/api/v1/', '').replaceAll('/', '_');
    if (req.method !== 'GET') {
      console.log(req.method, req.url, 200);
      res.writeHead(200, { 'Content-Type': 'application/json' });
      return res.end('{"ok":true}');
    }
    const file = path.join(dir, path.basename(name) + '.json');
    const ok = fs.existsSync(file);
    console.log(req.method, req.url, ok ? 200 : 404);
    res.writeHead(ok ? 200 : 404, { 'Content-Type': 'application/json' });
    res.end(ok ? fs.readFileSync(file) : '{"error":"not recorded"}');
  })
  .listen(47821, '127.0.0.1', () => console.log('fake PC on 47821'));
