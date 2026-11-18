const {parentPort, workerData} = require('node:worker_threads');
const {scan} = require('./scanner');
let stopped = false, suspended = false, engine = 'js';
parentPort.on('message', msg => {
  if (msg === 'cancel') stopped = true;
  else if (msg === 'pause') suspended = true;
  else if (msg === 'resume') suspended = false;
});
// Engine choice: 'auto' (default) uses the native helper when it is present and answers its
// handshake, otherwise the JavaScript scanner. 'js' and 'native' force one (tests and support).
async function run() {
  const requested = workerData.engine || process.env.DRIVESCOPE_ENGINE || 'auto';
  let sent = false;
  const options = {...workerData, cancelled: () => stopped, paused: () => suspended, onProgress: p => {sent = true; parentPort.postMessage(p);}};
  let engineNote = '';
  if (requested !== 'js') {
    const {scanNative, nativeAvailable} = require('./native-engine');
    if (await nativeAvailable(workerData.nativePath)) {
      engine = 'native';
      try {return await scanNative(options);}
      catch (error) {
        // Fall back only when the helper could not even start; a scan that already reported
        // progress is never silently restarted.
        if (sent || requested === 'native' || !error.engineUnavailable) throw error;
        engine = 'js';
        engineNote = 'Compatibility scanner: the fast scanner could not start.';
      }
    } else if (requested === 'native') throw new Error('The native scanner is not available.');
    else engineNote = 'Compatibility scanner: cloud-only files are not identified.';
  } else engineNote = 'Compatibility scanner (selected).';
  return scan({...options, engineNote});
}
run().then(() => parentPort.close()).catch(error => {parentPort.postMessage({error: error.message, done: true, engine}); parentPort.close();});
