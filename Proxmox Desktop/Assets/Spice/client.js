import { SpiceMainConn } from './src/main.js';
import { Constants } from './src/enums.js';
import { SpiceMiniData, SpiceMsgcKeyDown, SpiceMsgcKeyUp } from './src/spicemsg.js';

const status = document.getElementById('status');
const screen = document.getElementById('spice-screen');
let connection;
let failed = false;
let ready = false;
function notify(type) { window.chrome?.webview?.postMessage({ type }); }
function error() {
    if (failed) return;
    failed = true;
    status.textContent = 'SPICE disconnected. Check the proxy connection and reconnect.';
    notify('spice-error');
    connection?.stop();
}
const observer = new MutationObserver(() => {
    const canvas = screen.querySelector('canvas');
    if (canvas?.width > 0 && canvas?.height > 0 && !ready) {
        ready = true;
        status.textContent = 'SPICE connected';
        canvas.focus();
        notify('spice-ready');
    }
});
observer.observe(screen, { childList: true, subtree: true, attributes: true });
try {
    const response = await fetch('session.json', { cache: 'no-store' });
    if (!response.ok) throw new Error('Session unavailable');
    const session = await response.json();
    const socket = new URL(session.socket, location.href);
    socket.protocol = 'ws:';
    connection = new SpiceMainConn({
        uri: socket.href, password: session.password, screen_id: 'spice-screen',
        onerror: error,
        onsuccess() { status.textContent = 'SPICE authenticated · waiting for display'; },
    });
    session.password = '';
    document.getElementById('ctrl-alt-del').addEventListener('click', () => {
        if (connection?.inputs?.state !== 'ready') return;
        // Use both press and release scan codes; upstream's helper can leave
        // modifiers pressed when no keyboard event has initialized its state.
        for (const keyCode of [17, 18, 46]) {
            const message = new SpiceMiniData();
            message.build_msg(Constants.SPICE_MSGC_INPUTS_KEY_DOWN, new SpiceMsgcKeyDown({ keyCode }));
            connection.inputs.send_msg(message);
        }
        for (const keyCode of [46, 18, 17]) {
            const message = new SpiceMiniData();
            message.build_msg(Constants.SPICE_MSGC_INPUTS_KEY_UP, new SpiceMsgcKeyUp({ keyCode }));
            connection.inputs.send_msg(message);
        }
        screen.querySelector('canvas')?.focus();
    });
} catch { error(); }
const deadline = setTimeout(() => { if (!ready) error(); }, 30000);
window.addEventListener('beforeunload', () => { clearTimeout(deadline); observer.disconnect(); connection?.stop(); });
