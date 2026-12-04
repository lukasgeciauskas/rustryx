#!/usr/bin/env node
// Web Push for device tests, with Node's built-ins only (docs/LAM_ASM.md, "What needs a real
// machine"): a VAPID key pair, and a push sent to one browser's subscription, its payload
// encrypted as RFC 8291 says (aes128gcm) and signed as RFC 8292 says (VAPID). The app's
// side is the example's Web Push test (?vapid=<public key>, Settings, Display); the template's
// service worker shows a push's JSON {title, body, url, urgent}.
//
//   node tools/push-test.mjs keys [--out FILE]        a key pair (target/push-test/vapid.json)
//   node tools/push-test.mjs send --sub SUB [options] one push to a subscription
//     --sub      the subscription the app shows: a file, the JSON itself, or "clipboard"
//     --keys     the key pair (target/push-test/vapid.json)
//     --title, --body, --url (./#/mt-stats), --urgent, --ttl SECONDS (60)
//     --subject  the VAPID contact, mailto: or https: (mailto:device-test@example.com)
//   node tools/push-test.mjs selftest                 RFC 8291's example, and a signature check
//
// A push service answers 201 when it has taken the push; 404 or 410 when the subscription
// has ended (unsubscribed, or the site's data cleared).

import {createCipheriv, createECDH, createHmac, createPrivateKey, createPublicKey, randomBytes, sign, verify} from 'node:crypto';
import {execFileSync} from 'node:child_process';
import {existsSync, mkdirSync, readFileSync, writeFileSync} from 'node:fs';
import {dirname, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const DEFAULT_KEYS = 'target/push-test/vapid.json';
const b64u = (bytes) => Buffer.from(bytes).toString('base64url');
// Base64url or standard base64, padded or not.
const unb64u = (text) => Buffer.from(text.trim().replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, ''), 'base64url');
const hmac = (key, data) => createHmac('sha256', key).update(data).digest();

/** A new VAPID key pair: the public key as the uncompressed P-256 point, base64url. */
export function generateKeys() {
  const ecdh = createECDH('prime256v1');
  ecdh.generateKeys();
  return {publicKey: b64u(ecdh.getPublicKey()), privateKey: b64u(ecdh.getPrivateKey())};
}

function jwk(publicKey, privateKey) {
  const point = unb64u(publicKey);
  if (point.length !== 65 || point[0] !== 4) throw new Error('the VAPID public key is not an uncompressed P-256 point (65 bytes)');
  const key = {kty: 'EC', crv: 'P-256', x: b64u(point.subarray(1, 33)), y: b64u(point.subarray(33))};
  return privateKey ? {...key, d: b64u(unb64u(privateKey))} : key;
}

/** RFC 8292's Authorization header for a push to endpoint, valid for 12 hours. */
export function vapidAuthorization(endpoint, keys, subject, now = Date.now()) {
  const header = b64u(JSON.stringify({typ: 'JWT', alg: 'ES256'}));
  const claims = b64u(JSON.stringify({aud: new URL(endpoint).origin, exp: Math.floor(now / 1000) + 12 * 3600, sub: subject}));
  const signed = header + '.' + claims;
  const key = createPrivateKey({key: jwk(keys.publicKey, keys.privateKey), format: 'jwk'});
  const signature = sign('sha256', Buffer.from(signed), {key, dsaEncoding: 'ieee-p1363'});
  return 'vapid t=' + signed + '.' + b64u(signature) + ', k=' + keys.publicKey;
}

/** RFC 8291: payload encrypted for the browser's key (p256dh) and secret (auth), one record. */
export function encrypt(payload, p256dh, auth, {salt = randomBytes(16), senderPrivateKey} = {}) {
  const browserKey = unb64u(p256dh);
  const secret = unb64u(auth);
  const sender = createECDH('prime256v1');
  if (senderPrivateKey) sender.setPrivateKey(unb64u(senderPrivateKey));
  else sender.generateKeys();
  const senderKey = sender.getPublicKey();
  const prkKey = hmac(secret, sender.computeSecret(browserKey));
  const ikm = hmac(prkKey, Buffer.concat([Buffer.from('WebPush: info\0'), browserKey, senderKey, Buffer.from([1])]));
  const prk = hmac(salt, ikm);
  const cek = hmac(prk, Buffer.from('Content-Encoding: aes128gcm\0\x01')).subarray(0, 16);
  const nonce = hmac(prk, Buffer.from('Content-Encoding: nonce\0\x01')).subarray(0, 12);
  const plain = Buffer.concat([Buffer.from(payload), Buffer.from([2])]);
  if (plain.length + 16 + 86 > 4096) throw new Error('the payload is over what a push carries (about 3990 bytes)');
  const cipher = createCipheriv('aes-128-gcm', cek, nonce);
  const sealed = Buffer.concat([cipher.update(plain), cipher.final(), cipher.getAuthTag()]);
  const recordSize = Buffer.alloc(4);
  recordSize.writeUInt32BE(4096);
  return Buffer.concat([salt, recordSize, Buffer.from([senderKey.length]), senderKey, sealed]);
}

function option(args, name, fallback) {
  const at = args.indexOf(name);
  return at >= 0 && at + 1 < args.length ? args[at + 1] : fallback;
}

function readSubscription(text) {
  let source = text;
  if (text === 'clipboard') {
    source = process.platform === 'win32'
      ? execFileSync('powershell', ['-NoProfile', '-Command', 'Get-Clipboard -Raw'], {encoding: 'utf8'})
      : execFileSync(process.platform === 'darwin' ? 'pbpaste' : 'xclip', process.platform === 'darwin' ? [] : ['-o', '-selection', 'clipboard'], {encoding: 'utf8'});
  } else if (!text.trim().startsWith('{') && existsSync(text)) {
    source = readFileSync(text, 'utf8');
  }
  const sub = JSON.parse(source);
  if (!sub.endpoint || !sub.keys || !sub.keys.p256dh || !sub.keys.auth) throw new Error('that is not a subscription: it needs endpoint, keys.p256dh and keys.auth');
  return sub;
}

async function send(args) {
  const keysFile = option(args, '--keys', DEFAULT_KEYS);
  if (!existsSync(keysFile)) throw new Error('no key pair at ' + keysFile + ': run node tools/push-test.mjs keys first');
  const keys = JSON.parse(readFileSync(keysFile, 'utf8'));
  const subText = option(args, '--sub');
  if (!subText) throw new Error('--sub takes the subscription: a file, its JSON, or "clipboard"');
  const sub = readSubscription(subText);
  const urgent = args.includes('--urgent');
  const payload = JSON.stringify({
    title: option(args, '--title', 'LAM ASM test'),
    body: option(args, '--body', 'A push from tools/push-test.mjs, sent at ' + new Date().toLocaleTimeString() + '.'),
    url: option(args, '--url', './#/mt-stats'),
    urgent,
  });
  const response = await fetch(sub.endpoint, {
    method: 'POST',
    headers: {
      'Content-Encoding': 'aes128gcm',
      'Content-Type': 'application/octet-stream',
      TTL: option(args, '--ttl', '60'),
      Urgency: urgent ? 'high' : 'normal',
      Authorization: vapidAuthorization(sub.endpoint, keys, option(args, '--subject', 'mailto:device-test@example.com')),
    },
    body: encrypt(payload, sub.keys.p256dh, sub.keys.auth),
  });
  const text = await response.text();
  const host = new URL(sub.endpoint).host;
  if (response.status === 201 || response.status === 200) {
    console.log('sent: ' + host + ' took the push (' + response.status + ')');
  } else if (response.status === 404 || response.status === 410) {
    throw new Error('the subscription has ended (' + response.status + ' from ' + host + (text ? ': ' + text.trim().slice(0, 300) : '') + '): subscribe again in the app');
  } else {
    throw new Error(host + ' answered ' + response.status + ' ' + response.statusText + (text ? ': ' + text.slice(0, 400) : ''));
  }
}

function selftest() {
  // RFC 8291, section 5: the worked example's inputs give exactly its message.
  const sealed = encrypt('When I grow up, I want to be a watermelon',
    'BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4',
    'BTBZMqHH6r4Tts7J_aSIgg',
    {salt: unb64u('DGv6ra1nlYgDCS1FRnbzlw'), senderPrivateKey: 'yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw'});
  const expected = 'DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN';
  if (b64u(sealed) !== expected) throw new Error('RFC 8291 example: got ' + b64u(sealed));
  // A VAPID header verifies with its public key and names the endpoint's origin.
  const keys = generateKeys();
  const header = vapidAuthorization('https://push.example.net/send/abc', keys, 'mailto:a@example.com', 0);
  const [, token, key] = header.match(/^vapid t=([^,]+), k=(.+)$/);
  const [h, c, s] = token.split('.');
  const ok = verify('sha256', Buffer.from(h + '.' + c), {key: createPublicKey({key: jwk(key), format: 'jwk'}), dsaEncoding: 'ieee-p1363'}, unb64u(s));
  const claims = JSON.parse(unb64u(c).toString());
  if (!ok || claims.aud !== 'https://push.example.net' || claims.exp !== 43200) throw new Error('VAPID header: ' + JSON.stringify({ok, claims}));
  console.log('push-test selftest: ok (RFC 8291 example, VAPID signature)');
}

const [command, ...args] = process.argv.slice(2);
const main = process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (main) try {
  if (command === 'keys') {
    const out = option(args, '--out', DEFAULT_KEYS);
    mkdirSync(dirname(out), {recursive: true});
    const keys = generateKeys();
    writeFileSync(out, JSON.stringify(keys, null, 2) + '\n');
    console.log('wrote ' + out + ' (keep it to yourself: it holds the private key)');
    console.log('public key, for ?vapid=:\n' + keys.publicKey);
  } else if (command === 'send') {
    await send(args);
  } else if (command === 'selftest') {
    selftest();
  } else {
    console.log('usage: node tools/push-test.mjs keys [--out FILE] | send --sub SUB [--keys FILE] [--title T] [--body B] [--url U] [--urgent] [--ttl S] [--subject S] | selftest');
    process.exitCode = command ? 2 : 0;
  }
} catch (error) {
  console.error('push-test: ' + error.message);
  process.exitCode = 1;
}
