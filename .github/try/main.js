const { app, BrowserWindow, session } = require('electron');
const cover = process.argv.includes('cover'), how = process.env.HOW;
if (!cover && !app.requestSingleInstanceLock()) app.exit();
app.commandLine.appendSwitch('autoplay-policy', 'no-user-gesture-required');
const say = (...a) => console.log('MAIN', new Date().toISOString(), ...a);
app.whenReady().then(() => {
  session.defaultSession.setPermissionRequestHandler((w, p, cb) => cb(true));
  session.defaultSession.setPermissionCheckHandler(() => true);
  const w = new BrowserWindow({ width: 900, height: 600, title: cover ? 'Cover' : 'Call - Discord' });
  if (cover) { w.maximize(); return w.loadURL('data:text/html,<body style="background:teal">'); }
  w.webContents.on('console-message', (e, l, m) => console.log('PAGE', new Date().toISOString(), (e && e.message) || m));
  w.loadFile('page.html');
  app.on('second-instance', () => { say('started again'); w.show(); w.focus(); });
  for (const e of ['minimize', 'restore', 'show', 'hide', 'focus', 'blur']) w.on(e, () => say(e));
  setTimeout(() => {
    say('now', how);
    if (how == 'minimized') w.minimize();
    if (how == 'tray') w.hide();
    if (how == 'covered') require('child_process').spawn('C:\\Cover\\Cover.exe', [__dirname, 'cover', '--user-data-dir=C:\\try\\cover'], { stdio: 'ignore' });
  }, 7000);
});
