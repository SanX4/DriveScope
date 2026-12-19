'use strict';
// A small Chrome DevTools Protocol client for the app's own WebView2 window (opened with a debugging port).
const fs = require('node:fs');
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
// `port` is a number, or the path of the DevToolsActivePort file the browser writes when it was given port 0 (it
// then picks a free port; a fixed one can fall inside a range Windows has reserved).
async function connect(port, {timeout = 60000} = {}) {
  const started = Date.now();
  const portFile = typeof port === 'string' ? port : null;
  let target;
  while (!target) {
    try {
      if (portFile) port = Number(fs.readFileSync(portFile, 'utf8').split('\n')[0]);
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      target = list.find(t => t.type === 'page' && /tauri\.localhost|^tauri:/.test(t.url));
    } catch {}
    if (!target) {if (Date.now() - started > timeout) throw new Error('The app window did not open.'); await delay(250);}
  }
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {ws.onopen = resolve; ws.onerror = () => reject(new Error('Could not attach to the window.'));});
  let id = 0;
  const pending = new Map();
  ws.onmessage = event => {
    const msg = JSON.parse(event.data);
    if (msg.id && pending.has(msg.id)) {const {resolve, reject} = pending.get(msg.id); pending.delete(msg.id); msg.error ? reject(new Error(msg.error.message)) : resolve(msg.result);}
  };
  const send = (method, params = {}) => new Promise((resolve, reject) => {pending.set(++id, {resolve, reject}); ws.send(JSON.stringify({id, method, params}));});
  await send('Runtime.enable'); await send('Page.enable');
  const evaluate = async expression => {
    const r = await send('Runtime.evaluate', {expression, awaitPromise: true, returnByValue: true, userGesture: true});
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
    return r.result.value;
  };
  // The window can be found before its page has run its scripts (on a slow machine, by seconds): wait for the load.
  for (let loaded = false; !loaded;) {
    try {loaded = await evaluate('document.readyState === "complete" && location.href !== "about:blank"');} catch {}
    if (!loaded) {if (Date.now() - started > timeout) throw new Error('The app window did not finish loading.'); await delay(250);}
  }
  const key = async (name, {ctrl = false} = {}) => {
    const modifiers = ctrl ? 2 : 0;
    const codes = {Down: 40, Up: 38, Enter: 13, Escape: 27, Tab: 9, Space: 32};
    const vk = codes[name] ?? name.toUpperCase().charCodeAt(0);
    const text = name.length === 1 ? name : undefined;
    await send('Input.dispatchKeyEvent', {type: 'keyDown', key: name === 'Down' ? 'ArrowDown' : name === 'Up' ? 'ArrowUp' : name, windowsVirtualKeyCode: vk, modifiers, text});
    await send('Input.dispatchKeyEvent', {type: 'keyUp', key: name === 'Down' ? 'ArrowDown' : name === 'Up' ? 'ArrowUp' : name, windowsVirtualKeyCode: vk, modifiers});
  };
  const screenshot = async () => Buffer.from((await send('Page.captureScreenshot', {format: 'png'})).data, 'base64');
  return {send, evaluate, key, screenshot, close: () => ws.close()};
}
module.exports = {connect, delay};
