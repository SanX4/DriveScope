/* Critically damped springs: retarget the current value and velocity, never restart a timeline. */
(() => {
  const motionPreference = matchMedia('(prefers-reduced-motion: reduce)');
  const springs = new Set();
  let frame = 0, previous = 0;
  class Spring {
    constructor(value, paint, response = .34) {
      this.value = [...value]; this.target = [...value]; this.velocity = value.map(() => 0);
      this.paint = paint; this.omega = 2 * Math.PI / response; this.active = false;
      springs.add(this); this.paint(this.value);
    }
    to(target, immediate = false) {
      this.target = [...target];
      if (immediate || motionPreference.matches) this.finish();
      else {this.active = true; if (!frame) {previous = performance.now(); frame = requestAnimationFrame(tick);}}
    }
    finish() {this.value = [...this.target]; this.velocity.fill(0); this.active = false; this.paint(this.value);}
    step(dt) {
      let settled = true;
      const decay = Math.exp(-this.omega * dt);
      for (let i = 0; i < this.value.length; i++) {
        const displacement = this.value[i] - this.target[i];
        const coefficient = this.velocity[i] + this.omega * displacement;
        this.value[i] = this.target[i] + (displacement + coefficient * dt) * decay;
        this.velocity[i] = (this.velocity[i] - this.omega * coefficient * dt) * decay;
        if (Math.abs(this.value[i] - this.target[i]) > .001 || Math.abs(this.velocity[i]) > .01) settled = false;
      }
      if (settled) this.finish(); else this.paint(this.value);
    }
  }
  function tick(now) {
    frame = 0;
    const dt = Math.min(.064, Math.max(.001, (now - previous) / 1000)); previous = now;
    for (const spring of springs) if (spring.active) spring.step(dt);
    if ([...springs].some(spring => spring.active)) frame = requestAnimationFrame(tick);
  }
  motionPreference.addEventListener('change', () => {if (motionPreference.matches) for (const spring of springs) spring.finish();});
  window.driveMotion = {
    Spring,
    finish: () => {for (const spring of springs) spring.finish();},
    active: () => [...springs].filter(spring => spring.active).length,
    // A highlight that flows between stacked cards: the leading edge runs ahead and the trailing edge follows, so it
    // stretches toward the next card and then settles. Size comes from top/height (never a scale), and positions are
    // snapped to whole device pixels, so borders and rounded corners stay crisp at every frame.
    stretch(element, group, selected) {
      let initialized = false, tv = 0, bv = 0, origin = 0;
      // Snap in page coordinates (the group itself may sit on a fractional pixel), then convert back.
      const snap = v => Math.round((v + origin) * devicePixelRatio) / devicePixelRatio - origin;
      const paint = () => {const t = snap(tv), b = snap(bv); element.style.transform = `translateY(${t}px)`; element.style.height = Math.max(0, b - t) + 'px';};
      const top = new Spring([0], ([v]) => {tv = v; paint();}), bottom = new Spring([0], ([v]) => {bv = v; paint();});
      const FAST = .2, SLOW = .36;
      const update = immediate => {
        const button = selected(); if (!button || !button.offsetHeight) return;
        const box = group.getBoundingClientRect(), target = button.getBoundingClientRect(); origin = box.top + group.clientTop;
        const t = target.top - origin, b = t + target.height, down = t >= top.target[0];
        element.style.top = '0'; element.style.bottom = 'auto';
        const snapNow = immediate || !initialized; initialized = true;
        top.omega = 2 * Math.PI / (down ? SLOW : FAST); bottom.omega = 2 * Math.PI / (down ? FAST : SLOW);
        top.to([t], snapNow); bottom.to([b], snapNow);
      };
      new ResizeObserver(() => update(true)).observe(group);
      return {update, springs: [top, bottom]};
    },
    indicator(element, group, selected) {
      let initialized = false;
      element.style.top='0';element.style.bottom='auto';
      const spring = new Spring([0,0,100], ([x,y,width]) => {element.style.transform = `translate(${x}px,${y}px) scaleX(${Math.max(1,width)/100})`;});
      const update = immediate => {
        const button = selected(); if (!button || !button.offsetWidth) return;
        const box = group.getBoundingClientRect(), target = button.getBoundingClientRect();
        element.style.height=target.height+'px';
        spring.to([target.left-box.left-group.clientLeft,target.top-box.top-group.clientTop,target.width], immediate || !initialized); initialized = true;
      };
      new ResizeObserver(() => update(false)).observe(group);
      return {update, spring};
    }
  };
})();
