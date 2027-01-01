const { app, BrowserWindow, session } = require('electron');
const t0 = Date.now();
app.commandLine.appendSwitch('autoplay-policy', 'no-user-gesture-required');
app.whenReady().then(() => {
  session.defaultSession.setPermissionRequestHandler((w, p, cb) => cb(true));
  session.defaultSession.setPermissionCheckHandler(() => true);
  const w = new BrowserWindow({ width: 900, height: 600 });
  w.webContents.on('console-message', (e, l, m) => console.log('PAGE', new Date().toISOString(), (e && e.message) || m));
  w.loadFile('page.html');
});
