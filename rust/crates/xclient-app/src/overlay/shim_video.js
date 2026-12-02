// Stands in for electron/videoOverlayPreload.cjs: window.xvideo over WebView2's postMessage.
(function () {
  var origin = null, lis = {};
  function send(channel, payload) {
    window.ipc.postMessage(JSON.stringify({ rid: 0, channel: channel, payload: payload === undefined ? null : payload }));
  }
  window.__xcDispatch = function (channel, payload) {
    if (channel === 'video-ov-origin') {
      origin = payload && isFinite(payload.x) && isFinite(payload.y) ? { x: payload.x, y: payload.y } : null;
      return;
    }
    (lis[channel] || []).slice().forEach(function (f) { try { f(payload); } catch (e) {} });
  };
  function on(channel, cb) {
    (lis[channel] = lis[channel] || []).push(cb);
    return function () { lis[channel] = (lis[channel] || []).filter(function (f) { return f !== cb; }); };
  }
  window.xvideo = {
    origin: function () { return origin || { x: window.screenX, y: window.screenY }; },
    setInteractive: function (on_) { send('video-ov-interactive', Boolean(on_)); },
    setBounds: function (b) { send('video-ov-bounds', b); },
    setTyping: function (on_) { send('video-ov-typing', Boolean(on_)); },
    dismiss: function () { send('video-ov-dismiss'); },
    onLoad: function (cb) { return on('video-ov-load', cb); },
    onLeave: function (cb) { return on('video-ov-leave', function () { cb(); }); },
    onSliding: function (cb) { return on('video-ov-sliding', function () { cb(); }); }
  };
})();
// Electron's webContents.sendInputEvent, rebuilt from DOM events (the off-screen player has no real input).
(function () {
  var pressed = null;
  function at(e) { return document.elementFromPoint(e.x, e.y) || document.body; }
  function mouse(type, el, e, extra) {
    var o = { bubbles: true, cancelable: true, view: window, clientX: e.x, clientY: e.y, screenX: e.globalX != null ? e.globalX : e.x, screenY: e.globalY != null ? e.globalY : e.y, button: e.button === 'right' ? 2 : e.button === 'middle' ? 1 : 0, buttons: pressed ? 1 : 0 };
    for (var k in extra) o[k] = extra[k];
    el.dispatchEvent(new MouseEvent(type, o));
  }
  function ptr(type, el, e) {
    try { el.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, view: window, clientX: e.x, clientY: e.y, screenX: e.globalX != null ? e.globalX : e.x, screenY: e.globalY != null ? e.globalY : e.y, pointerId: 1, pointerType: 'mouse', isPrimary: true, buttons: pressed ? 1 : 0 })); } catch (x) {}
  }
  var KEYS = { Backspace: 'Backspace', Delete: 'Delete', Enter: 'Enter', Return: 'Enter', Escape: 'Escape', Left: 'ArrowLeft', Right: 'ArrowRight', Up: 'ArrowUp', Down: 'ArrowDown', Home: 'Home', End: 'End', Tab: 'Tab', Space: ' ' };
  window.__xcInput = function (e) {
    if (!e) return;
    var el;
    switch (e.type) {
      case 'mouseMove':
        el = pressed && pressed.isConnected ? pressed : at(e);
        ptr('pointermove', el, e); mouse('mousemove', el, e, {});
        if (!pressed) { var t = at(e); if (t !== window.__xcOver) { window.__xcOver = t; ptr('pointerover', t, e); mouse('mouseover', t, e, {}); mouse('mouseenter', t, e, { bubbles: false }); } }
        break;
      case 'mouseDown':
        el = at(e); pressed = el;
        ptr('pointerdown', el, e); mouse('mousedown', el, e, {});
        if (el.focus && /^(INPUT|TEXTAREA)$/.test(el.tagName)) el.focus();
        break;
      case 'mouseUp':
        el = at(e);
        ptr('pointerup', el, e); mouse('mouseup', el, e, {});
        if (pressed && (pressed === el || pressed.contains(el) || el.contains(pressed))) mouse('click', el, e, { detail: 1 });
        pressed = null;
        break;
      case 'mouseLeave':
        pressed = null; window.__xcOver = null;
        document.dispatchEvent(new MouseEvent('mouseleave', { bubbles: false }));
        document.documentElement.dispatchEvent(new MouseEvent('mouseleave', { bubbles: false }));
        document.body.dispatchEvent(new MouseEvent('mouseleave', { bubbles: false }));
        break;
      case 'mouseWheel':
        el = at(e);
        el.dispatchEvent(new WheelEvent('wheel', { bubbles: true, cancelable: true, clientX: e.x, clientY: e.y, deltaY: -(e.deltaY || 0), deltaMode: 0 }));
        break;
      case 'keyDown': case 'keyUp': {
        el = document.activeElement || document.body;
        var key = KEYS[e.keyCode] || e.keyCode;
        var ok = el.dispatchEvent(new KeyboardEvent(e.type === 'keyDown' ? 'keydown' : 'keyup', { key: key, bubbles: true, cancelable: true }));
        if (e.type === 'keyDown' && ok && /^(INPUT|TEXTAREA)$/.test(el.tagName)) {
          var s = el.selectionStart, n = el.selectionEnd;
          if (key === 'Backspace') document.execCommand('delete');
          else if (key === 'Delete') document.execCommand('forwardDelete');
          else if (key === 'ArrowLeft') el.setSelectionRange(Math.max(0, s - 1), Math.max(0, s - 1));
          else if (key === 'ArrowRight') el.setSelectionRange(n + 1, n + 1);
          else if (key === 'Home') el.setSelectionRange(0, 0);
          else if (key === 'End') el.setSelectionRange(el.value.length, el.value.length);
          else if (key === 'Enter' && el.form) el.form.dispatchEvent(new Event('submit', { cancelable: true }));
        }
        break;
      }
      case 'char':
        el = document.activeElement;
        if (el && /^(INPUT|TEXTAREA)$/.test(el.tagName)) document.execCommand('insertText', false, e.keyCode);
        break;
    }
  };
})();
