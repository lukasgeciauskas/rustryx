
// Generates golden cases for Timestamp's JS Date parsing (run with TZ=UTC).
// node gen.js > js_date_golden.json
let seed = 42;
const rnd = n => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed % n; };
const pad = (n, w) => String(n).padStart(w, '0');
const months = ['January','February','March','April','May','June','July','August','September','October','November','December'];
const fixed = ["2026-04-21","2026-04","2026","+002026-04-21","-000001-01-01","2026-04-21T10:00","2026-04-21T10:00:30","2026-04-21T10:00:30.5","2026-04-21T10:00:30.123","2026-04-21T10:00:30.123456","2026-04-21T10:00Z","2026-04-21T10:00:30+02:00","2026-04-21T10:00:30-0530","2026-04-21T24:00","2026-04-21T24:00:01","2026-02-30","2026-02-29","2024-02-29","2026-13-01","2026-00-10","2026-04-31","2026-4-21","2026-04-21 10:00","2026-04-21 10:00:00Z","2026/04/21","04/21/2026","4/21/2026 10:30","April 21, 2026","21 April 2026","Apr 21 2026 10:30:00 GMT+0200","Tue Apr 21 2026 10:00:00 GMT+0200 (CEST)","April 21, 2026 3:45 PM","2026-04-21T10:00:00.000Z","2026-04-21t10:00z","  2026-04-21  ","2026-04-21T10","2026-04-21T1:00","garbage","","2026-04-21T10:00:00+24:00","2026-04-21T10:60","2026-04-21T23:59:60","Thu, 01 Jan 1970 00:00:00 GMT","1970-01-01T00:00:00Z","2026-04-21T10:00:00 Z","2026-04-21 UTC","2026-04-21T10:00:00.123+01:00"];
const out = [...fixed];
for (let i = 0; i < 400; i++) {
  const y = 1900 + rnd(200), m = rnd(14), d = rnd(33), h = rnd(26), mi = rnd(61), s = rnd(61), ms = rnd(1000);
  const kind = rnd(10);
  let t;
  switch (kind) {
    case 0: t = pad(y,4)+'-'+pad(m,2)+'-'+pad(d,2); break;
    case 1: t = pad(y,4)+'-'+pad(m,2)+'-'+pad(d,2)+'T'+pad(h,2)+':'+pad(mi,2); break;
    case 2: t = pad(y,4)+'-'+pad(m,2)+'-'+pad(d,2)+'T'+pad(h,2)+':'+pad(mi,2)+':'+pad(s,2)+'.'+pad(ms,3)+'Z'; break;
    case 3: t = pad(y,4)+'-'+pad(m,2)+'-'+pad(d,2)+'T'+pad(h,2)+':'+pad(mi,2)+':'+pad(s,2)+(rnd(2)?'+':'-')+pad(rnd(24),2)+':'+pad(rnd(60),2); break;
    case 4: t = pad(y,4)+'-'+pad(m,2); break;
    case 5: t = (m||1)+'/'+(d||1)+'/'+y; break;
    case 6: t = months[(m||1)-1 % 12] + ' ' + (d||1) + ', ' + y; break;
    case 7: t = months[(m||1)-1 % 12] + ' ' + (d||1) + ', ' + y + ' ' + ((h%12)||12) + ':' + pad(mi%60,2) + (rnd(2)?' PM':' AM'); break;
    case 8: t = pad(y,4)+'-'+pad(m||1,2)+'-'+pad(d||1,2)+' '+pad(h%24,2)+':'+pad(mi%60,2)+(rnd(2)?' UTC':''); break;
    default: t = pad(y,4)+'/'+pad(m||1,2)+'/'+pad(d||1,2)+' '+pad(h%24,2)+':'+pad(mi%60,2)+':'+pad(s%60,2)+' GMT'+(rnd(2)?'+':'-')+pad(rnd(13),2)+'00'; break;
  }
  out.push(t);
}
console.log(JSON.stringify(out.map(c => { const v = new Date(c).getTime(); return [c, Number.isNaN(v) ? null : v]; }), null, 0));
