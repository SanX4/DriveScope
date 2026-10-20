const {parentPort, workerData} = require('node:worker_threads');
const {scan} = require('./scanner');
let stopped = false;
parentPort.on('message', msg => {if (msg === 'cancel') stopped = true;});
scan({...workerData, cancelled: () => stopped, onProgress: p => parentPort.postMessage(p)})
  .then(() => parentPort.close())
  .catch(error => {parentPort.postMessage({error: error.message, done: true}); parentPort.close();});
