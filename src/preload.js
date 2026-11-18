const {contextBridge, ipcRenderer} = require('electron');
contextBridge.exposeInMainWorld('driveScope', {
  drives: () => ipcRenderer.invoke('drives'),
  applications: root => ipcRenderer.invoke('applications', root),
  manageApps: () => ipcRenderer.invoke('manage-apps'),
  settings: root => ipcRenderer.invoke('settings', root),
  pickFolder: root => ipcRenderer.invoke('pick-folder', root),
  saveExclusions: config => ipcRenderer.invoke('save-exclusions', config),
  browse: p => ipcRenderer.invoke('browse', p),
  export: config => ipcRenderer.invoke('export', config),
  browseProgress: fn => {const handler = (_,data) => fn(data); ipcRenderer.on('browse-progress',handler); return () => ipcRenderer.removeListener('browse-progress',handler);},
  start: config => ipcRenderer.invoke('start', config),
  cancel: () => ipcRenderer.invoke('cancel'),
  pause: paused => ipcRenderer.invoke('pause', Boolean(paused)),
  reveal: p => ipcRenderer.invoke('reveal', p),
  trash: paths => ipcRenderer.invoke('trash', paths),
  progress: fn => {const handler = (_, data) => fn(data); ipcRenderer.on('progress', handler); return () => ipcRenderer.removeListener('progress', handler);}
});
