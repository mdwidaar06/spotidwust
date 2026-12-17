// Motion toolkit: small Svelte actions for the app's interactions.
// Every effect is interruptible (it follows the pointer or a CSS transition,
// never a fixed keyframe), and switches itself off when the user turns
// animations off in Settings or asks the system for reduced motion.

export function motionOff(): boolean {
  return document.documentElement.dataset.animations === 'off' || matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/** Critically damped-ish spring stepping toward a target; returns a stop function. */
function spring(step: (v: number) => void, opts: { stiffness?: number; damping?: number } = {}) {
  const k = opts.stiffness ?? 260, c = opts.damping ?? 22;
  let x = 0, v = 0, target = 0, raf = 0, last = 0;
  const tick = (t: number) => {
    const dt = Math.min(0.032, (t - last) / 1000 || 0.016); last = t;
    const a = -k * (x - target) - c * v;
    v += a * dt; x += v * dt;
    step(x);
    if (Math.abs(v) > 0.01 || Math.abs(x - target) > 0.01) raf = requestAnimationFrame(tick);
    else { x = target; step(x); raf = 0; }
  };
  return {
    set(t: number) { target = t; if (!raf) { last = performance.now(); raf = requestAnimationFrame(tick); } },
    jump(t: number) { target = x = t; v = 0; step(x); },
    stop() { cancelAnimationFrame(raf); },
  };
}

/** Magnetic button: leans toward the pointer while it's nearby (Fitts's law: a bigger effective target). */
export function magnetic(node: HTMLElement, opts: { strength?: number; radius?: number } = {}) {
  const strength = opts.strength ?? 0.3, radius = opts.radius ?? 56;
  let tx = 0, ty = 0;
  const apply = () => (node.style.translate = `${tx}px ${ty}px`);
  const sx = spring((v) => { tx = v; apply(); }, { stiffness: 320, damping: 18 });
  const sy = spring((v) => { ty = v; apply(); }, { stiffness: 320, damping: 18 });
  const move = (e: PointerEvent) => {
    if (motionOff()) return;
    const r = node.getBoundingClientRect();
    const cx = r.left + r.width / 2, cy = r.top + r.height / 2;
    const dx = e.clientX - cx, dy = e.clientY - cy;
    const reach = Math.max(r.width, r.height) / 2 + radius;
    if (Math.hypot(dx, dy) < reach) { sx.set(dx * strength); sy.set(dy * strength); }
    else { sx.set(0); sy.set(0); }
  };
  const leave = () => { sx.set(0); sy.set(0); };
  window.addEventListener('pointermove', move, { passive: true });
  document.addEventListener('pointerleave', leave);
  return { destroy() { window.removeEventListener('pointermove', move); document.removeEventListener('pointerleave', leave); sx.stop(); sy.stop(); } };
}

/**
 * Tap pill glide: a highlight pill slides (with a little stretch) to whichever
 * child has the `on` class. Works on any row of buttons: segmented controls,
 * tabs, chips, the settings nav.
 */
export function glide(node: HTMLElement, opts: { selector?: string; vertical?: boolean } = {}) {
  const sel = opts.selector ?? '.on';
  const pill = document.createElement('span');
  pill.className = 'glide-pill';
  pill.setAttribute('aria-hidden', 'true');
  node.classList.add('glide');
  node.prepend(pill);
  let prev: DOMRect | null = null;
  let first = true;
  const place = () => {
    const on = node.querySelector<HTMLElement>(`:scope > ${sel}`);
    if (!on) { pill.style.opacity = '0'; return; }
    const r = { left: on.offsetLeft, top: on.offsetTop, width: on.offsetWidth, height: on.offsetHeight };
    const instant = first || motionOff();
    pill.style.transition = instant ? 'none' : '';
    // Stretch along the direction of travel, then settle (squash and stretch).
    if (!instant && prev && (prev.left !== r.left || prev.top !== r.top)) {
      pill.classList.remove('stretch'); void pill.offsetWidth; pill.classList.add('stretch');
    }
    pill.style.opacity = '1';
    pill.style.width = `${r.width}px`;
    pill.style.height = `${r.height}px`;
    pill.style.transform = `translate(${r.left}px, ${r.top}px)`;
    prev = new DOMRect(r.left, r.top, r.width, r.height);
    first = false;
  };
  const mo = new MutationObserver(() => requestAnimationFrame(place));
  mo.observe(node, { subtree: true, attributes: true, attributeFilter: ['class'], childList: true });
  const ro = new ResizeObserver(() => { first = true; place(); });
  ro.observe(node);
  requestAnimationFrame(place);
  return { destroy() { mo.disconnect(); ro.disconnect(); pill.remove(); } };
}

/** Velocity tilt: the element leans with how fast the pointer crosses it, then springs back upright. */
export function tilt(node: HTMLElement, opts: { max?: number } = {}) {
  const max = opts.max ?? 7;
  let lastX = 0, lastT = 0, rx = 0, ry = 0;
  const apply = () => (node.style.transform = `perspective(700px) rotateY(${ry}deg) rotateX(${rx}deg) rotateZ(${ry * 0.25}deg)`);
  const sY = spring((v) => { ry = v; apply(); }, { stiffness: 180, damping: 14 });
  const sX = spring((v) => { rx = v; apply(); }, { stiffness: 180, damping: 14 });
  const move = (e: PointerEvent) => {
    if (motionOff()) return;
    const now = performance.now();
    const vx = lastT ? (e.clientX - lastX) / Math.max(8, now - lastT) : 0;
    lastX = e.clientX; lastT = now;
    const r = node.getBoundingClientRect();
    const py = (e.clientY - r.top) / r.height - 0.5;
    sY.set(Math.max(-max, Math.min(max, vx * 9)));
    sX.set(-py * max * 0.6);
    clearTimeout(idle); idle = window.setTimeout(() => sY.set(0), 90);
  };
  let idle = 0;
  const leave = () => { lastT = 0; sY.set(0); sX.set(0); };
  node.addEventListener('pointermove', move, { passive: true });
  node.addEventListener('pointerleave', leave);
  return { destroy() { node.removeEventListener('pointermove', move); node.removeEventListener('pointerleave', leave); sX.stop(); sY.stop(); clearTimeout(idle); } };
}

/**
 * Origin-aware popover: grows out of the point (or the button) that opened it.
 * Pass the anchor rect or point; sets transform-origin and plays the entrance.
 */
export function popFrom(node: HTMLElement, origin?: { x: number; y: number } | null) {
  const run = (o?: { x: number; y: number } | null) => {
    requestAnimationFrame(() => {
      const r = node.getBoundingClientRect();
      const x = o ? Math.max(0, Math.min(r.width, o.x - r.left)) : r.width / 2;
      const y = o ? Math.max(0, Math.min(r.height, o.y - r.top)) : r.height;
      node.style.transformOrigin = `${x}px ${y}px`;
      if (motionOff()) return;
      node.classList.remove('pop-in'); void node.offsetWidth; node.classList.add('pop-in');
    });
  };
  run(origin);
  return { update: run };
}

/** Stagger children in (the handoff from a skeleton to the real content). */
export function stagger(node: HTMLElement, opts: { selector?: string; step?: number; max?: number } = {}) {
  const step = opts.step ?? 28, max = opts.max ?? 14;
  const run = () => {
    if (motionOff()) return;
    const kids = opts.selector ? node.querySelectorAll<HTMLElement>(opts.selector) : (node.children as unknown as HTMLElement[]);
    Array.from(kids).slice(0, max).forEach((el, i) => {
      if (el.dataset.staggered) return;
      el.dataset.staggered = '1';
      el.style.animationDelay = `${i * step}ms`;
      el.classList.add('stagger-in');
    });
  };
  requestAnimationFrame(run);
  return { update: () => requestAnimationFrame(run) };
}

/**
 * Moves an element to <body>. Popovers opened from inside a frosted panel need
 * this: a backdrop blur can't see through a parent that already blurs.
 */
export function portal(node: HTMLElement) {
  document.body.appendChild(node);
  return { destroy() { node.remove(); } };
}
