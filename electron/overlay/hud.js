const api = window.xclientHud;
      if (!api || typeof api.onHud !== 'function' || typeof api.requestHud !== 'function') {
        console.error('[xclient-hud] preload bridge missing');
      }
      const EMPTY_ICON = {
        helmet: '../assets/hud/empty_helmet.png',
        chestplate: '../assets/hud/empty_chest.png',
        leggings: '../assets/hud/empty_legs.png',
        boots: '../assets/hud/empty_boots.png',
      };
      const SLOT_KEYS = ['helmet', 'chestplate', 'leggings', 'boots'];
      const TIP_IDS = ['coords', 'ping', 'potions', 'direction', 'clock', 'session'];
      const SCALE_IDS = new Set(['fps', 'armor', 'keystrokes']);
      const DEFAULT_CROSSHAIR = {
        style: 'cross',
        color: 'accent',
        size: 16,
        gap: 4,
        thickness: 2,
        outline: true,
      };

      let flags = {
        overlayMode: 'fabric',
        fps: false,
        armor: false,
        coords: false,
        ping: false,
        potions: false,
        crosshair: false,
        direction: false,
        compass: false,
        clock: false,
        session: false,
        keystrokes: false,
        adjusting: false,
        adjustTarget: null,
        armorX: -1,
        armorY: -1,
        keystrokesX: 24,
        keystrokesY: -1,
        fpsX: 16,
        fpsY: 16,
        coordsX: 16,
        coordsY: -1,
        pingX: 16,
        pingY: -1,
        potionsX: 16,
        potionsY: -1,
        directionX: -1,
        directionY: 16,
        compassX: -1,
        compassY: 8,
        clockX: -1,
        clockY: 16,
        sessionX: -1,
        sessionY: 52,
        hudScale: 1,
        armorScale: 1,
        keystrokesScale: 1,
        fpsScale: 1,
        armorOpacity: 0.92,
        keystrokesOpacity: 0.62,
        fpsOpacity: 0.9,
        fpsValue: null,
        pingValue: null,
        sessionStart: Date.now(),
        armorEquipment: null,
        crosshairPrefs: { ...DEFAULT_CROSSHAIR },
        keys: { w: false, a: false, s: false, d: false },
        lcps: 0,
        rcps: 0,
        gameRunning: false,
      };

      const armorEl = document.getElementById('armor');
      const ksEl = document.getElementById('keystrokes');
      const fpsEl = document.getElementById('fps');
      const crosshairEl = document.getElementById('crosshairMark');
      const crosshairTools = document.getElementById('crosshairTools');
      const tipEls = Object.fromEntries(
        TIP_IDS.map((id) => [id, document.getElementById(id)]).filter(([, el]) => el),
      );
      let drag = null;
      let tickTimer = null;
      let crosshairUiBound = false;

      function formatSession(ms) {
        const s = Math.max(0, Math.floor(ms / 1000));
        const h = Math.floor(s / 3600);
        const m = Math.floor((s % 3600) / 60);
        const sec = s % 60;
        if (h > 0) return h + 'h ' + m + 'm';
        if (m > 0) return m + 'm ' + sec + 's';
        return sec + 's';
      }

      function itemTexturePath(itemId) {
        if (!itemId || typeof itemId !== 'string') return null;
        const bare = itemId.includes(':') ? itemId.split(':')[1] : itemId;
        if (!bare) return null;
        return '../assets/hud/armor/' + bare + '.png';
      }

      function durabilityColor(pct) {
        const r = Math.round((1 - pct) * 255);
        const g = Math.round(pct * 255);
        return 'rgb(' + r + ',' + g + ',0)';
      }

      function applyArmorEquipment() {
        const eq = flags.armorEquipment || {};
        for (const slot of SLOT_KEYS) {
          const row = armorEl.querySelector('[data-slot="' + slot + '"]');
          if (!row) continue;
          const img = row.querySelector('.armor-icon');
          const num = row.querySelector('.armor-num');
          const bar = row.querySelector('.armor-bar > i');
          const piece = eq[slot];
          if (!piece || !piece.item) {
            row.classList.add('empty');
            img.src = EMPTY_ICON[slot];
            num.textContent = '';
            bar.style.width = '0%';
            continue;
          }
          row.classList.remove('empty');
          const tex = itemTexturePath(piece.item);
          img.src = tex || EMPTY_ICON[slot];
          img.onerror = () => {
            img.onerror = null;
            img.src = EMPTY_ICON[slot];
          };
          const max = Number(piece.maxDamage) || 0;
          const dmg = Number(piece.damage) || 0;
          if (max > 0) {
            const remaining = Math.max(0, max - dmg);
            const pct = Math.max(0, Math.min(1, remaining / max));
            num.textContent = String(remaining);
            num.style.color = durabilityColor(pct);
            bar.style.width = Math.round(pct * 100) + '%';
            bar.style.background = durabilityColor(pct);
          } else {
            num.textContent = '';
            bar.style.width = '0%';
          }
        }
      }

      function defaultArmorPos() {
        return {
          x: Math.round(window.innerWidth / 2 + 99),
          y: Math.round(window.innerHeight - 94),
        };
      }

      function defaultKeystrokesPos() {
        return {
          x: 24,
          y: Math.round(window.innerHeight - 170),
        };
      }

      function defaultFpsPos() {
        return { x: 16, y: 16 };
      }

      function defaultTipPos(id) {
        const stack = ['coords', 'ping', 'potions'];
        const right = ['clock', 'session', 'direction'];
        if (right.includes(id)) {
          const idx = right.indexOf(id);
          return { x: Math.max(8, window.innerWidth - 200), y: 16 + idx * 64 };
        }
        const idx = Math.max(0, stack.indexOf(id));
        return { x: 16, y: Math.max(8, window.innerHeight - 80 - idx * 72) };
      }

      function placePanel(el, x, y, fallback) {
        if (!el) return;
        const pos =
          typeof x === 'number' && x >= 0 && typeof y === 'number' && y >= 0
            ? { x, y }
            : fallback();
        el.style.left = Math.max(8, pos.x) + 'px';
        el.style.top = Math.max(8, pos.y) + 'px';
        el.style.right = 'auto';
        el.style.bottom = 'auto';
      }

      function placeArmor() {
        placePanel(armorEl, flags.armorX, flags.armorY, defaultArmorPos);
      }

      function placeKeystrokes() {
        placePanel(ksEl, flags.keystrokesX, flags.keystrokesY, defaultKeystrokesPos);
      }

      function placeFps() {
        placePanel(fpsEl, flags.fpsX, flags.fpsY, defaultFpsPos);
      }

      function placeTip(id) {
        const el = tipEls[id];
        if (!el) return;
        placePanel(el, flags[id + 'X'], flags[id + 'Y'], () => defaultTipPos(id));
      }

      function placeAllTips() {
        for (const id of TIP_IDS) placeTip(id);
      }

      function combinedScale(scale) {
        const global = Math.max(0.5, Math.min(2, Number(flags.hudScale) || 1));
        const local = Math.max(0.5, Math.min(2, Number(scale) || 1));
        return Math.max(0.5, Math.min(3, global * local));
      }

      function applyTransform(el, scale, opacity) {
        if (!el) return;
        const s = combinedScale(scale);
        const o = Math.max(0.2, Math.min(1, Number(opacity) || 1));
        el.style.transform = 'scale(' + s + ')';
        el.style.opacity = String(o);
      }

      function currentTarget() {
        return flags.adjustTarget || 'armor';
      }

      function currentScale() {
        const t = currentTarget();
        const key = t + 'Scale';
        if (typeof flags[key] === 'number') return flags[key];
        return 1;
      }

      function currentOpacity() {
        const t = currentTarget();
        const key = t + 'Opacity';
        if (typeof flags[key] === 'number') return flags[key];
        return 1;
      }

      function targetTitle(t) {
        if (t === 'keystrokes') return 'Keystrokes';
        if (t === 'fps') return 'FPS';
        if (t === 'armor') return 'Armor';
        if (t === 'coords') return 'Coords';
        if (t === 'ping') return 'Ping';
        if (t === 'potions') return 'Potions';
        if (t === 'crosshair') return 'Crosshair';
        if (t === 'direction') return 'Direction';
        if (t === 'compass') return 'Compass';
        if (t === 'clock') return 'Clock';
        if (t === 'session') return 'Session';
        return 'HUD';
      }

      function updateAdjustLabels() {
        const tools = document.getElementById('adjustTools');
        const scaleIds = ['scaleDown', 'scaleLabel', 'scaleUp', 'opacityDown', 'opacityLabel', 'opacityUp'];
        const tipMode = currentTarget() === 'crosshair';
        document.getElementById('targetLabel').textContent = targetTitle(currentTarget());
        document.getElementById('scaleLabel').textContent =
          Math.round(currentScale() * 100) + '%';
        document.getElementById('opacityLabel').textContent =
          Math.round(currentOpacity() * 100) + '%';
        for (const id of scaleIds) {
          const el = document.getElementById(id);
          if (el) el.style.display = tipMode ? 'none' : '';
        }
        if (tools) tools.classList.toggle('tip-mode', tipMode);
      }

      function isAdjustableKind(kind) {
        return (
          kind === 'armor' ||
          kind === 'keystrokes' ||
          kind === 'fps' ||
          kind === 'compass' ||
          kind === 'crosshair' ||
          TIP_IDS.includes(kind)
        );
      }

      function selectTarget(kind) {
        if (!flags.adjusting) return;
        if (!isAdjustableKind(kind)) return;
        if (flags.adjustTarget === kind) {
          updateAdjustLabels();
          applyCrosshairToolsVisibility();
          return;
        }
        flags.adjustTarget = kind;
        syncAdjustTargetClasses();
        updateAdjustLabels();
        applyCrosshairToolsVisibility();
        if (api && api.selectAdjustTarget) api.selectAdjustTarget(kind);
      }

      function syncAdjustTargetClasses() {
        const target = flags.adjustTarget || 'armor';
        armorEl.classList.toggle('adjust-target', target === 'armor');
        ksEl.classList.toggle('adjust-target', target === 'keystrokes');
        fpsEl.classList.toggle('adjust-target', target === 'fps');
        for (const id of TIP_IDS) {
          const el = tipEls[id];
          if (el) el.classList.toggle('adjust-target', target === id);
        }
        if (crosshairEl) crosshairEl.classList.toggle('adjust-target', target === 'crosshair');
      }

      function readPos(kind) {
        if (kind === 'keystrokes') {
          return {
            x: typeof flags.keystrokesX === 'number' && flags.keystrokesX >= 0
              ? flags.keystrokesX
              : defaultKeystrokesPos().x,
            y: typeof flags.keystrokesY === 'number' && flags.keystrokesY >= 0
              ? flags.keystrokesY
              : defaultKeystrokesPos().y,
          };
        }
        if (kind === 'fps') {
          return {
            x: typeof flags.fpsX === 'number' && flags.fpsX >= 0 ? flags.fpsX : defaultFpsPos().x,
            y: typeof flags.fpsY === 'number' && flags.fpsY >= 0 ? flags.fpsY : defaultFpsPos().y,
          };
        }
        if (TIP_IDS.includes(kind)) {
          const fallback = defaultTipPos(kind);
          const x = flags[kind + 'X'];
          const y = flags[kind + 'Y'];
          return {
            x: typeof x === 'number' && x >= 0 ? x : fallback.x,
            y: typeof y === 'number' && y >= 0 ? y : fallback.y,
          };
        }
        const fallback = defaultArmorPos();
        return {
          x: typeof flags.armorX === 'number' && flags.armorX >= 0 ? flags.armorX : fallback.x,
          y: typeof flags.armorY === 'number' && flags.armorY >= 0 ? flags.armorY : fallback.y,
        };
      }

      function writePos(kind, x, y) {
        const nx = Math.round(Math.max(8, Math.min(window.innerWidth - 80, x)));
        const ny = Math.round(Math.max(8, Math.min(window.innerHeight - 80, y)));
        if (kind === 'keystrokes') {
          flags.keystrokesX = nx;
          flags.keystrokesY = ny;
          placeKeystrokes();
        } else if (kind === 'fps') {
          flags.fpsX = nx;
          flags.fpsY = ny;
          placeFps();
        } else if (TIP_IDS.includes(kind)) {
          flags[kind + 'X'] = nx;
          flags[kind + 'Y'] = ny;
          placeTip(kind);
        } else {
          flags.armorX = nx;
          flags.armorY = ny;
          placeArmor();
        }
      }

      function persistPos(kind) {
        if (!api) return;
        if (kind === 'keystrokes') api.setKeystrokesPos(flags.keystrokesX, flags.keystrokesY);
        else if (kind === 'fps') api.setFpsPos(flags.fpsX, flags.fpsY);
        else if (TIP_IDS.includes(kind) && api.setTipPos) {
          api.setTipPos(kind, flags[kind + 'X'], flags[kind + 'Y']);
        } else api.setArmorPos(flags.armorX, flags.armorY);
      }

      function nudgeScale(delta) {
        if (!flags.adjusting) return;
        const t = currentTarget();
        if (!SCALE_IDS.has(t)) return;
        const next = Math.max(0.5, Math.min(2, Math.round((currentScale() + delta) * 20) / 20));
        if (t === 'keystrokes') flags.keystrokesScale = next;
        else if (t === 'fps') flags.fpsScale = next;
        else flags.armorScale = next;
        apply();
        if (api && api.setHudScale) api.setHudScale(t, next);
      }

      function nudgeOpacity(delta) {
        if (!flags.adjusting) return;
        const t = currentTarget();
        if (!SCALE_IDS.has(t)) return;
        const next = Math.max(0.2, Math.min(1, Math.round((currentOpacity() + delta) * 20) / 20));
        if (t === 'keystrokes') flags.keystrokesOpacity = next;
        else if (t === 'fps') flags.fpsOpacity = next;
        else flags.armorOpacity = next;
        apply();
        if (api && api.setHudOpacity) api.setHudOpacity(t, next);
      }

      function applyKeys() {
        const keys = flags.keys || {};
        ksEl.querySelectorAll('.ks-key').forEach((node) => {
          const k = node.getAttribute('data-key');
          node.classList.toggle('active', Boolean(keys[k]));
        });
        document.getElementById('lcps').textContent = String(flags.lcps || 0);
        document.getElementById('rcps').textContent = String(flags.rcps || 0);
      }

      function resolveCrosshairColor(prefs) {
        const c = String((prefs && prefs.color) || 'accent').toLowerCase();
        if (c === 'accent') {
          try {
            return (
              getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() ||
              '#a855f7'
            );
          } catch {
            return '#a855f7';
          }
        }
        return c;
      }

      function applyCrosshairMark() {
        if (!crosshairEl) return;
        const on = Boolean(flags.crosshair);
        crosshairEl.classList.toggle('hidden', !on);
        if (!on) return;
        const prefs = { ...DEFAULT_CROSSHAIR, ...(flags.crosshairPrefs || {}) };
        const style = prefs.style || 'cross';
        crosshairEl.classList.remove(
          'style-cross',
          'style-dot',
          'style-circle',
          'style-crossdot',
          'no-outline',
        );
        crosshairEl.classList.add('style-' + style);
        if (!prefs.outline) crosshairEl.classList.add('no-outline');
        crosshairEl.style.setProperty('--xh-color', resolveCrosshairColor(prefs));
        crosshairEl.style.setProperty('--xh-size', Math.max(6, Number(prefs.size) || 16) + 'px');
        crosshairEl.style.setProperty('--xh-gap', Math.max(0, Number(prefs.gap) || 0) + 'px');
        crosshairEl.style.setProperty('--xh-thick', Math.max(1, Number(prefs.thickness) || 2) + 'px');
        crosshairEl.style.setProperty('--xh-outline', prefs.outline ? '1px' : '0px');
      }

      function applyCrosshairToolsVisibility() {
        if (!crosshairTools) return;
        const show = Boolean(flags.adjusting && currentTarget() === 'crosshair');
        crosshairTools.classList.toggle('hidden', !show);
        if (show) syncCrosshairToolsFromFlags();
      }

      function syncCrosshairToolsFromFlags() {
        const prefs = { ...DEFAULT_CROSSHAIR, ...(flags.crosshairPrefs || {}) };
        const styleEl = document.getElementById('xhStyle');
        const accentEl = document.getElementById('xhAccent');
        const colorEl = document.getElementById('xhColor');
        const sizeEl = document.getElementById('xhSize');
        const gapEl = document.getElementById('xhGap');
        const thickEl = document.getElementById('xhThick');
        const outlineEl = document.getElementById('xhOutline');
        if (styleEl) styleEl.value = prefs.style || 'cross';
        const useAccent = String(prefs.color || 'accent').toLowerCase() === 'accent';
        if (accentEl) accentEl.checked = useAccent;
        if (colorEl) {
          colorEl.disabled = useAccent;
          colorEl.value = useAccent ? '#ffffff' : prefs.color;
        }
        if (sizeEl) sizeEl.value = String(prefs.size || 16);
        if (gapEl) gapEl.value = String(prefs.gap || 0);
        if (thickEl) thickEl.value = String(prefs.thickness || 2);
        if (outlineEl) outlineEl.checked = prefs.outline !== false;
      }

      function persistCrosshairPrefs() {
        if (!api || !api.setCrosshairPrefs) return;
        api.setCrosshairPrefs(flags.crosshairPrefs || DEFAULT_CROSSHAIR);
      }

      function readCrosshairToolsIntoFlags() {
        const styleEl = document.getElementById('xhStyle');
        const accentEl = document.getElementById('xhAccent');
        const colorEl = document.getElementById('xhColor');
        const sizeEl = document.getElementById('xhSize');
        const gapEl = document.getElementById('xhGap');
        const thickEl = document.getElementById('xhThick');
        const outlineEl = document.getElementById('xhOutline');
        const useAccent = Boolean(accentEl && accentEl.checked);
        flags.crosshairPrefs = {
          style: (styleEl && styleEl.value) || 'cross',
          color: useAccent ? 'accent' : (colorEl && colorEl.value) || '#ffffff',
          size: Number(sizeEl && sizeEl.value) || 16,
          gap: Number(gapEl && gapEl.value) || 0,
          thickness: Number(thickEl && thickEl.value) || 2,
          outline: !(outlineEl && !outlineEl.checked),
        };
        if (colorEl) colorEl.disabled = useAccent;
        applyCrosshairMark();
        persistCrosshairPrefs();
      }

      function bindCrosshairTools() {
        if (crosshairUiBound || !crosshairTools) return;
        crosshairUiBound = true;
        ['xhStyle', 'xhAccent', 'xhColor', 'xhSize', 'xhGap', 'xhThick', 'xhOutline'].forEach((id) => {
          const el = document.getElementById(id);
          if (!el) return;
          el.addEventListener('input', readCrosshairToolsIntoFlags);
          el.addEventListener('change', readCrosshairToolsIntoFlags);
        });
      }

      function updateLiveValues() {
        const clockEl = document.getElementById('clockVal');
        if (clockEl && flags.clock) {
          clockEl.textContent = new Date().toLocaleTimeString([], {
            hour12: flags.militaryTime !== true,
            hour: '2-digit',
            minute: '2-digit',
            second: '2-digit',
          });
        }
        const sessionEl = document.getElementById('sessionVal');
        if (sessionEl && flags.session) {
          sessionEl.textContent = formatSession(Date.now() - (flags.sessionStart || Date.now()));
        }
        const pingEl = document.getElementById('pingVal');
        if (pingEl) {
          const v = flags.pingValue;
          pingEl.textContent = v == null || v < 0 ? '-' : String(v);
        }
      }

      function syncTickTimer() {
        const need = Boolean(flags.clock || flags.session);
        if (need && !tickTimer) {
          tickTimer = setInterval(updateLiveValues, 1000);
          updateLiveValues();
        } else if (!need && tickTimer) {
          clearInterval(tickTimer);
          tickTimer = null;
        } else if (need) {
          updateLiveValues();
        }
      }

      function apply() {
        const fabric = flags.overlayMode === 'fabric';
        if (fabric) {
          fpsEl.classList.add('hidden');
          armorEl.classList.add('hidden');
          ksEl.classList.add('hidden');
          for (const id of TIP_IDS) {
            const el = tipEls[id];
            if (el) el.classList.add('hidden');
          }
          if (crosshairEl) crosshairEl.classList.add('hidden');
          if (crosshairTools) crosshairTools.classList.add('hidden');
          document.getElementById('adjustHint').classList.add('hidden');
          document.getElementById('adjustTools').classList.add('hidden');
          document.body.classList.remove('adjusting');
          syncTickTimer();
          return;
        }

        fpsEl.classList.toggle('hidden', !flags.fps);
        const fpsVal = document.getElementById('fpsVal');
        if (fpsVal) {
          fpsVal.textContent = flags.fpsValue == null ? '-' : String(flags.fpsValue);
        }
        armorEl.classList.toggle('hidden', !flags.armor);
        if (flags.armor) applyArmorEquipment();
        ksEl.classList.toggle('hidden', !flags.keystrokes);
        if (flags.keystrokes) applyKeys();
        for (const id of TIP_IDS) {
          const el = tipEls[id];
          if (el) el.classList.toggle('hidden', !flags[id]);
        }
        applyCrosshairMark();
        placeArmor();
        placeKeystrokes();
        placeFps();
        placeAllTips();
        applyTransform(fpsEl, flags.fpsScale, flags.fpsOpacity);
        applyTransform(armorEl, flags.armorScale, flags.armorOpacity);
        applyTransform(ksEl, flags.keystrokesScale, flags.keystrokesOpacity);
        document.body.classList.toggle('adjusting', Boolean(flags.adjusting));
        document.getElementById('adjustHint').classList.toggle('hidden', !flags.adjusting);
        document.getElementById('adjustTools').classList.toggle('hidden', !flags.adjusting);
        syncAdjustTargetClasses();
        updateAdjustLabels();
        applyCrosshairToolsVisibility();
        syncTickTimer();
      }

      function bindDrag(el, kind) {
        if (!el) return;
        el.addEventListener('pointerdown', (e) => {
          if (!flags.adjusting) return;
          if (e.button != null && e.button !== 0) return;
          if (e.target.closest && e.target.closest('.adjust-tools')) return;
          if (e.target.closest && e.target.closest('.crosshair-tools')) return;
          e.preventDefault();
          e.stopPropagation();
          selectTarget(kind);
          if (kind === 'crosshair') return;
          const pos = readPos(kind);
          drag = {
            id: e.pointerId,
            kind,
            startX: e.clientX,
            startY: e.clientY,
            origX: pos.x,
            origY: pos.y,
            moved: false,
          };
          el.classList.add('dragging');
          try {
            el.setPointerCapture(e.pointerId);
          } catch {
            /* ignore */
          }
        });
        el.addEventListener('pointermove', (e) => {
          if (!drag || drag.id !== e.pointerId || drag.kind !== kind) return;
          const dx = e.clientX - drag.startX;
          const dy = e.clientY - drag.startY;
          if (!drag.moved && Math.abs(dx) < 2 && Math.abs(dy) < 2) return;
          drag.moved = true;
          writePos(kind, drag.origX + dx, drag.origY + dy);
        });
        function endDrag(e) {
          if (!drag || drag.kind !== kind) return;
          if (e && e.pointerId != null && drag.id !== e.pointerId) return;
          const moved = drag.moved;
          drag = null;
          el.classList.remove('dragging');
          try {
            if (e) el.releasePointerCapture(e.pointerId);
          } catch {
            /* ignore */
          }
          if (moved) persistPos(kind);
        }
        el.addEventListener('pointerup', endDrag);
        el.addEventListener('pointercancel', endDrag);
        el.addEventListener('lostpointercapture', endDrag);
      }

      bindDrag(armorEl, 'armor');
      bindDrag(ksEl, 'keystrokes');
      bindDrag(fpsEl, 'fps');
      for (const id of TIP_IDS) bindDrag(tipEls[id], id);
      bindCrosshairTools();

      document.getElementById('scaleUp').onclick = () => nudgeScale(0.05);
      document.getElementById('scaleDown').onclick = () => nudgeScale(-0.05);
      document.getElementById('opacityUp').onclick = () => nudgeOpacity(0.05);
      document.getElementById('opacityDown').onclick = () => nudgeOpacity(-0.05);
      document.getElementById('doneAdjust').onclick = () => {
        if (!api) return;
        if (api.finishAdjust) api.finishAdjust();
        else if (api.finishArmorAdjust) api.finishArmorAdjust();
      };

      window.addEventListener(
        'wheel',
        (e) => {
          if (!flags.adjusting) return;
          if (!SCALE_IDS.has(currentTarget())) return;
          e.preventDefault();
          nudgeScale(e.deltaY < 0 ? 0.05 : -0.05);
        },
        { passive: false },
      );

      window.addEventListener('keydown', (e) => {
        if (!flags.adjusting) return;
        if (e.key === 'Escape') {
          e.preventDefault();
          if (api && api.finishAdjust) api.finishAdjust();
          return;
        }
        if (!SCALE_IDS.has(currentTarget())) return;
        if (e.key === '+' || e.key === '=') {
          e.preventDefault();
          nudgeScale(0.05);
        } else if (e.key === '-' || e.key === '_') {
          e.preventDefault();
          nudgeScale(-0.05);
        } else if (e.key === ']') {
          e.preventDefault();
          nudgeOpacity(0.05);
        } else if (e.key === '[') {
          e.preventDefault();
          nudgeOpacity(-0.05);
        }
      });

      window.addEventListener('resize', () => {
        placeArmor();
        placeKeystrokes();
        placeFps();
        placeAllTips();
      });

      if (api && api.onHud) {
        api.onHud((next) => {
          const merged = { ...flags, ...(next || {}) };
          if (next && next.crosshairPrefs) {
            merged.crosshairPrefs = { ...DEFAULT_CROSSHAIR, ...next.crosshairPrefs };
          }
          // Don't let live FPS/keystroke sync snap a widget back mid-drag.
          if (drag) {
            if (drag.kind === 'armor') {
              merged.armorX = flags.armorX;
              merged.armorY = flags.armorY;
            } else if (drag.kind === 'keystrokes') {
              merged.keystrokesX = flags.keystrokesX;
              merged.keystrokesY = flags.keystrokesY;
            } else if (drag.kind === 'fps') {
              merged.fpsX = flags.fpsX;
              merged.fpsY = flags.fpsY;
            } else if (TIP_IDS.includes(drag.kind)) {
              merged[drag.kind + 'X'] = flags[drag.kind + 'X'];
              merged[drag.kind + 'Y'] = flags[drag.kind + 'Y'];
            }
            merged.adjustTarget = flags.adjustTarget;
            merged.adjusting = true;
          }
          flags = merged;
          apply();
        });
      }
      if (api && api.requestHud) api.requestHud();
